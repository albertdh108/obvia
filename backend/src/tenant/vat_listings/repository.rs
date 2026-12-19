/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

use crate::common::error::RepositoryResult;
use crate::common::i18n::tr_format;
use crate::countries::{be::kbo, eu};
use crate::tenant::vat_listings::icp::{IcpOutcome, NO_ICP, NO_LISTING, icp_on};
use crate::tenant::vat_listings::model::{ClientListingRow, IntraListingRow};
use crate::tenant::vat_return::pack::{Filing, Pack};
use crate::tenant::vat_return::period::{declarant_on, file_period};
use crate::tenant::vat_return::record::pack_on;
use crate::tenant::vat_return::xml::{self, IntraClient, ListedClient, XmlError, amount};
use crate::tenant::vat_returns::model::XmlFile;
use crate::tenant::vat_returns::repository::XmlOutcome;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
#[cfg(test)]
use mockall::automock;
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

#[cfg_attr(test, automock)]
#[async_trait]
pub trait VatListingsRepository: Send + Sync {
    /// None: the company's country has no listings here.
    async fn clients(&self, year: i32) -> RepositoryResult<Option<Vec<ClientListingRow>>>;
    async fn clients_xml(&self, year: i32) -> RepositoryResult<XmlOutcome>;
    async fn intra(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> RepositoryResult<Option<Vec<IntraListingRow>>>;
    async fn intra_xml(&self, start: NaiveDate, end: NaiveDate) -> RepositoryResult<XmlOutcome>;
    /// The Dutch ICP listing of a period; refused under the KOR.
    async fn icp(&self, start: NaiveDate, end: NaiveDate) -> RepositoryResult<IcpOutcome>;
}

/// Sum per document party and stored grid of the sales documents posted in
/// the period. The party is as copied onto the document when it became
/// final (name, VAT number, country), not as the contact reads today.
#[derive(Clone, Debug, sqlx::FromRow)]
struct PartyGrid {
    customer_id: Uuid,
    name: String,
    vat_number: Option<String>,
    country: Option<String>,
    grid: String,
    amount: BigDecimal,
    /// A credit note of an invoice dated before the period.
    credits_earlier: bool,
}

async fn sales_grids(
    conn: &mut PgConnection,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<Vec<PartyGrid>> {
    Ok(sqlx::query_as::<_, PartyGrid>(
        "SELECT i.customer_id,
             coalesce(i.customer ->> 'name', '') as name,
             i.customer ->> 'vat_number' as vat_number,
             i.customer #>> '{address_parts,country_code}' as country,
             g.grid, sum(g.amount) as amount,
             coalesce(ci.invoice_date < $1, false) as credits_earlier
         FROM accounting_line_vat_grids g
         JOIN accounting_entry_lines l ON l.id = g.line_id
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN invoices i ON i.journal_entry_id = e.id
         LEFT JOIN invoices ci ON ci.id = i.credited_invoice_id
         WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
         GROUP BY i.id, ci.invoice_date, g.grid
         ORDER BY max(e.entry_date) DESC, i.id",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *conn)
    .await?)
}

pub const BE_VAT_INVALID: &str = "Az ügyfél adószáma nem érvényes belga adószám (ellenőrző szám); javítsa, mielőtt a listát beadja: {0}";
pub const EU_VAT_INVALID: &str = "Az ügyfél adószáma nem érvényes közösségi adószám (egy másik tagállam előtagja és formátuma); javítsa, mielőtt a listát beadja: {0}";
pub const VAT_MISSING: &str = "Az ügyfélnek nincs adószáma; adja meg, mielőtt a listát beadja: {0}";
pub const XI_SERVICES: &str = "Az ügyfél északír (XI) adószáma csak árukra érvényes, szolgáltatásokra (S kód) nem; javítsa, mielőtt a listát beadja: {0}";

/// Why a customer that is not definitely Belgian is shown on the client
/// listing anyway (apart, not in the XML, the XML not refused).
#[derive(Debug, PartialEq)]
enum Doubt {
    /// No country prefix, no address country, and the number does not
    /// look Belgian.
    CountryUnknown,
    /// No country prefix, the number looks Belgian, but the address is of
    /// another country.
    ForeignAddress,
}

impl Doubt {
    fn code(&self) -> &'static str {
        match self {
            Doubt::CountryUnknown => "country_unknown",
            Doubt::ForeignAddress => "foreign_address",
        }
    }
}

/// A VAT number on a sales document, for the client listing.
#[derive(Debug, PartialEq)]
enum BelgianNumber {
    /// A valid Belgian number: its 10 digits (an old 9-digit number gets
    /// its leading 0).
    Valid(String),
    /// Belgian but not valid (check digits): shown, the XML refused.
    Invalid,
    /// Not known to be Belgian: shown as a warning, not listed.
    Doubt(Doubt),
    /// None, or of another country: not on the listing.
    Other,
}

/// Whether a number without country letters looks like a Belgian one: 10
/// digits, or 9 (an old number without its leading 0).
fn looks_belgian(compact: &str) -> bool {
    matches!(compact.len(), 9 | 10) && compact.bytes().all(|b| b.is_ascii_digit())
}

/// Which customers count as Belgian for the client listing:
///
/// - with country letters: Belgian only with BE; any other prefix is of
///   another country and not listed;
/// - without country letters, the address country decides:
///   - BE: Belgian;
///   - none: Belgian only if the number looks Belgian (10 digits, or 9 of
///     an old number); otherwise a warning "country unknown", not listed
///     and the XML not refused;
///   - another country: not Belgian; but a number that looks Belgian gives
///     a warning "looks Belgian, foreign address" (not listed, the XML not
///     refused) rather than being left out silently.
///
/// A Belgian number is then checked (mod 97); one that fails is shown and
/// refuses the XML until it is corrected.
fn belgian_number(vat_number: Option<&str>, country: Option<&str>) -> BelgianNumber {
    let compact: String = vat_number
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_uppercase();
    if compact.is_empty() {
        return BelgianNumber::Other;
    }
    let letters = compact
        .get(..2)
        .filter(|p| p.chars().all(|c| c.is_ascii_alphabetic()));
    let country = country.map(str::trim).filter(|c| !c.is_empty());
    let belgian = match (letters, country) {
        (Some(prefix), _) => prefix == "BE",
        (None, Some(c)) if c.eq_ignore_ascii_case("BE") => true,
        (None, None) if looks_belgian(&compact) => true,
        (None, None) => return BelgianNumber::Doubt(Doubt::CountryUnknown),
        (None, Some(_)) if looks_belgian(&compact) => {
            return BelgianNumber::Doubt(Doubt::ForeignAddress);
        }
        (None, Some(_)) => false,
    };
    if !belgian {
        return BelgianNumber::Other;
    }
    match kbo::from_vat_number(Some(&compact)) {
        Some(digits) if kbo::valid(&digits) => BelgianNumber::Valid(digits),
        _ => BelgianNumber::Invalid,
    }
}

/// The client listing of a calendar year: customers with a Belgian VAT
/// number and a turnover of more than the threshold (250 euro), and every
/// customer with a credit note of an invoice of an earlier year, whatever
/// the amount (form 725 instructions, footnote 11). One row per VAT number.
/// A Belgian number that is not valid is not left out: the customer is
/// listed with `invalid` (one row per customer), so the XML can be refused.
/// A number of doubtful country (see `belgian_number`) is returned with a
/// `warning`, one row per customer, and is not in the XML.
pub async fn clients_on(
    conn: &mut PgConnection,
    pack: &Pack,
    year: i32,
) -> RepositoryResult<Vec<ClientListingRow>> {
    let (Some(start), Some(end)) = (
        NaiveDate::from_ymd_opt(year, 1, 1),
        NaiveDate::from_ymd_opt(year, 12, 31),
    ) else {
        return Ok(Vec::new());
    };
    let form = &pack.form;
    let in_list = |list: &[String], grid: &str| list.iter().any(|g| g == pack.form_grid(grid));
    struct Client {
        customer_id: Uuid,
        name: String,
        turnover: BigDecimal,
        vat: BigDecimal,
        always: bool,
        /// The number as typed, when not valid or in doubt.
        typed: Option<String>,
        invalid: bool,
        warning: Option<&'static str>,
    }
    // Latest document first: its name is the one listed.
    let mut per: BTreeMap<String, Client> = BTreeMap::new();
    for row in sales_grids(conn, start, end).await? {
        let typed = || {
            row.vat_number
                .clone()
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let (key, typed, invalid, warning) =
            match belgian_number(row.vat_number.as_deref(), row.country.as_deref()) {
                BelgianNumber::Valid(digits) => (format!("BE{digits}"), None, false, None),
                BelgianNumber::Invalid => {
                    (format!("#{}", row.customer_id), Some(typed()), true, None)
                }
                BelgianNumber::Doubt(doubt) => (
                    format!("?{}", row.customer_id),
                    Some(typed()),
                    false,
                    Some(doubt.code()),
                ),
                BelgianNumber::Other => continue,
            };
        let client = per.entry(key).or_insert_with(|| Client {
            customer_id: row.customer_id,
            name: row.name.clone(),
            turnover: BigDecimal::zero(),
            vat: BigDecimal::zero(),
            always: false,
            typed,
            invalid,
            warning,
        });
        if in_list(&form.client_listing_base, &row.grid) {
            client.turnover += &row.amount;
        } else if in_list(&form.client_listing_credit, &row.grid) {
            client.turnover -= &row.amount;
            client.always |= row.credits_earlier;
        } else if in_list(&form.client_listing_vat, &row.grid) {
            client.vat += &row.amount;
        } else if in_list(&form.client_listing_credit_vat, &row.grid) {
            client.vat -= &row.amount;
            client.always |= row.credits_earlier;
        }
    }
    let threshold = BigDecimal::from_str(&form.client_listing_threshold).unwrap_or_default();
    Ok(per
        .into_iter()
        .filter(|(_, c)| c.always || c.turnover > threshold)
        .map(|(vat_number, c)| ClientListingRow {
            customer_id: c.customer_id,
            name: c.name,
            invalid: c.invalid,
            warning: c.warning.map(str::to_string),
            vat_number: c.typed.unwrap_or(vat_number),
            turnover: amount(&c.turnover),
            vat: amount(&c.vat),
        })
        .collect())
}

/// The intra-Community listing of a period: per VAT number and code, the
/// supplies minus the credit notes of the period; zero sums are left out.
pub async fn intra_on(
    conn: &mut PgConnection,
    pack: &Pack,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<Vec<IntraListingRow>> {
    let form = &pack.form;
    let mut per: BTreeMap<(String, String), (Uuid, String, String, BigDecimal)> = BTreeMap::new();
    for row in sales_grids(conn, start, end).await? {
        let Some(code) = form.intra_listing.get(&row.grid) else {
            continue;
        };
        let signed = if form.intra_listing_credit.contains(&row.grid) {
            -row.amount
        } else {
            row.amount
        };
        let display = intra_vat_number(row.vat_number.as_deref(), row.country.as_deref());
        // Parties without a VAT number stay apart, per customer.
        let key = if display.is_empty() {
            format!("#{}", row.customer_id)
        } else {
            display.clone()
        };
        let entry = per
            .entry((key, code.clone()))
            .or_insert_with(|| (row.customer_id, row.name, display, BigDecimal::zero()));
        entry.3 += &signed;
    }
    let mut rows: Vec<IntraListingRow> = per
        .into_iter()
        .filter(|(_, (_, _, _, sum))| !sum.is_zero())
        .map(|((_, code), (customer_id, name, vat_number, sum))| {
            let problem = intra_number(&vat_number, &code, start)
                .err()
                .map(|p| p.code().to_string());
            IntraListingRow {
                customer_id,
                name,
                vat_number,
                code,
                amount: amount(&sum),
                problem,
            }
        })
        .collect();
    rows.sort_by(|a, b| (&a.vat_number, &a.code).cmp(&(&b.vat_number, &b.code)));
    Ok(rows)
}

/// A VAT number as on the intra-Community listing: country letters (EL for
/// Greece, also when written GR) followed by the number without them. The
/// letters come from the number itself, else from the address.
pub fn intra_vat_number(vat_number: Option<&str>, address_country: Option<&str>) -> String {
    let text: String = vat_number
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    if text.is_empty() {
        return text;
    }
    let letters: String = text.chars().take(2).collect();
    let (prefix, rest) = if letters.len() == 2 && letters.chars().all(|c| c.is_ascii_alphabetic()) {
        (Some(letters), text[2..].to_string())
    } else {
        (None, text)
    };
    let prefix = prefix
        .or_else(|| address_country.map(|c| c.trim().to_uppercase()))
        .map(|p| if p == "GR" { "EL".to_string() } else { p })
        .unwrap_or_default();
    format!("{prefix}{rest}")
}

/// Why a row of the intra-Community listing cannot be filed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IntraProblem {
    /// The customer has no VAT number.
    Missing,
    /// Not a number of another member state (prefix, format, length).
    Invalid,
    /// A Northern Ireland number (XI) for services: EU VAT rules apply
    /// there to goods only.
    XiServices,
}

impl IntraProblem {
    /// For the screen (`IntraListingRow::problem`).
    pub fn code(self) -> &'static str {
        match self {
            IntraProblem::Missing => "vat_missing",
            IntraProblem::Invalid => "vat_invalid",
            IntraProblem::XiServices => "xi_services",
        }
    }

    /// For the refusal of the XML, with `{0}` for the customer.
    pub fn message(self) -> &'static str {
        match self {
            IntraProblem::Missing => VAT_MISSING,
            IntraProblem::Invalid => EU_VAT_INVALID,
            IntraProblem::XiServices => XI_SERVICES,
        }
    }
}

/// A number of the intra-Community listing (as `intra_vat_number` gives
/// it) split into its country letters and the rest, unchanged: a member
/// state other than Belgium on `on` (EL for Greece, XI for Northern
/// Ireland; XSD `MSCountryCodeExclBE`), the format of that state, at most
/// 12 characters after the letters. Never cut or changed (issue #6). An
/// area with EU VAT rules for goods only (XI) is refused for services
/// (code S).
pub fn intra_number(
    vat_number: &str,
    code: &str,
    on: NaiveDate,
) -> Result<(String, String), IntraProblem> {
    if vat_number.is_empty() {
        return Err(IntraProblem::Missing);
    }
    let (Some(prefix), Some(rest)) = (vat_number.get(..2), vat_number.get(2..)) else {
        return Err(IntraProblem::Invalid);
    };
    let ok = prefix != "BE"
        && eu::is_eu_vat_prefix(prefix, on)
        && eu::vat_number_format_ok(vat_number, on)
        && !rest.is_empty()
        && rest.chars().count() <= 12;
    if !ok {
        return Err(IntraProblem::Invalid);
    }
    if code == "S" && eu::is_goods_only_vat_prefix(prefix, on) {
        return Err(IntraProblem::XiServices);
    }
    Ok((prefix.to_string(), rest.to_string()))
}

/// The first day of a year: the grids of the year's listing.
pub fn year_start(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or_default()
}

fn decimal(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap_or_default()
}

#[async_trait]
impl VatListingsRepository for PgPool {
    async fn clients(&self, year: i32) -> RepositoryResult<Option<Vec<ClientListingRow>>> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn, year_start(year)).await? else {
            return Ok(None);
        };
        Ok(Some(clients_on(&mut conn, pack, year).await?))
    }

    async fn clients_xml(&self, year: i32) -> RepositoryResult<XmlOutcome> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn, year_start(year)).await? else {
            return Ok(XmlOutcome::NoPack);
        };
        // The listings are Belgian files (Intervat).
        if pack.filing != Filing::Intervat {
            return Ok(XmlOutcome::NoPack);
        }
        // Rows in doubt (`warning`) are shown, not filed.
        let rows: Vec<ClientListingRow> = clients_on(&mut conn, pack, year)
            .await?
            .into_iter()
            .filter(|r| r.warning.is_none())
            .collect();
        let problems: Vec<String> = rows
            .iter()
            .filter(|r| r.invalid)
            .map(|r| tr_format(BE_VAT_INVALID, format!("{} ({})", r.name, r.vat_number)))
            .collect();
        if !problems.is_empty() {
            return Ok(XmlOutcome::Invalid(problems));
        }
        let clients: Vec<ListedClient> = rows
            .iter()
            .map(|r| ListedClient {
                vat_number: r.vat_number.trim_start_matches("BE").to_string(),
                turnover: decimal(&r.turnover),
                vat: decimal(&r.vat),
            })
            .collect();
        let declarant = declarant_on(&mut conn).await?;
        Ok(match xml::client_listing(&declarant, year, &clients) {
            Ok(content) => XmlOutcome::File(XmlFile {
                file_name: format!("klantenlisting-{year}.xml"),
                content,
            }),
            Err(e) => XmlOutcome::Xml(e),
        })
    }

    async fn intra(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> RepositoryResult<Option<Vec<IntraListingRow>>> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn, start).await? else {
            return Ok(None);
        };
        Ok(Some(intra_on(&mut conn, pack, start, end).await?))
    }

    async fn intra_xml(&self, start: NaiveDate, end: NaiveDate) -> RepositoryResult<XmlOutcome> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn, start).await? else {
            return Ok(XmlOutcome::NoPack);
        };
        // The listings are Belgian files (Intervat).
        if pack.filing != Filing::Intervat {
            return Ok(XmlOutcome::NoPack);
        }
        let Some(period) = file_period(start, end) else {
            return Ok(XmlOutcome::Xml(XmlError::Period));
        };
        let rows = intra_on(&mut conn, pack, start, end).await?;
        let mut clients = Vec::with_capacity(rows.len());
        let mut problems = Vec::new();
        for r in &rows {
            match intra_number(&r.vat_number, &r.code, start) {
                Ok((country, vat_number)) => clients.push(IntraClient {
                    country,
                    vat_number,
                    code: r.code.clone(),
                    amount: decimal(&r.amount),
                }),
                Err(problem) => problems.push(tr_format(
                    problem.message(),
                    format!("{} ({})", r.name, r.vat_number),
                )),
            }
        }
        if !problems.is_empty() {
            problems.dedup();
            return Ok(XmlOutcome::Invalid(problems));
        }
        let declarant = declarant_on(&mut conn).await?;
        let name = match period {
            xml::Period::Quarter(q, y) => format!("intracommunautaire-opgave-{y}-Q{q}.xml"),
            xml::Period::Month(m, y) => format!("intracommunautaire-opgave-{y}-{m:02}.xml"),
        };
        Ok(match xml::intra_listing(&declarant, period, &clients) {
            Ok(content) => XmlOutcome::File(XmlFile {
                file_name: name,
                content,
            }),
            Err(e) => XmlOutcome::Xml(e),
        })
    }

    async fn icp(&self, start: NaiveDate, end: NaiveDate) -> RepositoryResult<IcpOutcome> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn, start).await? else {
            return Ok(IcpOutcome::Refused(NO_LISTING));
        };
        // Art. 37a lid 1: not for a business under the KOR (art. 25a lid 1)
        // for the whole period; a period in which it starts or ends is filed.
        let company = crate::countries::pack_for(&mut conn).await?;
        if crate::countries::small_business::covers_period(&mut conn, company, start, end).await? {
            return Ok(IcpOutcome::Refused(NO_ICP));
        }
        icp_on(&mut conn, pack, start, end).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
    }

    /// Issue #6: two numbers that differ only after the 12th character were
    /// cut to the same one; now both are refused, and a valid number is
    /// kept as it is.
    #[test]
    fn intra_numbers_are_checked_not_cut() {
        for wrong in ["NL123456789B019", "NL123456789B018"] {
            assert_eq!(
                intra_number(wrong, "L", day()),
                Err(IntraProblem::Invalid),
                "{wrong}"
            );
        }
        assert_eq!(
            intra_number("NL123456789B01", "L", day()),
            Ok(("NL".into(), "123456789B01".into()))
        );
        assert_eq!(
            intra_number("FR12345678901", "S", day()),
            Ok(("FR".into(), "12345678901".into()))
        );
        assert_eq!(
            intra_number(&intra_vat_number(Some("GR 123456789"), None), "T", day()),
            Ok(("EL".into(), "123456789".into()))
        );
        // Not another member state: Belgium, the ISO code of Greece, the
        // United Kingdom, an unknown prefix.
        for wrong in [
            "BE0123456749",
            "GR123456789",
            "GB123456789",
            "QQ123456789",
            "NL",
            "N",
        ] {
            assert_eq!(
                intra_number(wrong, "L", day()),
                Err(IntraProblem::Invalid),
                "{wrong}"
            );
        }
        // The format of the state: too short, letters where digits go.
        for wrong in ["DE12345678", "FR1234567890", "ATU1234567"] {
            assert_eq!(
                intra_number(wrong, "L", day()),
                Err(IntraProblem::Invalid),
                "{wrong}"
            );
        }
        assert_eq!(intra_number("", "L", day()), Err(IntraProblem::Missing));
    }

    /// Northern Ireland (XI) has EU VAT rules for goods only: an XI number
    /// is listed for goods (L, T), refused for services (S).
    #[test]
    fn xi_numbers_only_for_goods() {
        for code in ["L", "T"] {
            assert_eq!(
                intra_number("XI123456789", code, day()),
                Ok(("XI".into(), "123456789".into())),
                "{code}"
            );
        }
        assert_eq!(
            intra_number("XI123456789", "S", day()),
            Err(IntraProblem::XiServices)
        );
        assert_eq!(IntraProblem::XiServices.message(), XI_SERVICES);
        assert_eq!(IntraProblem::XiServices.code(), "xi_services");
        // A member state's number for services stays fine.
        assert!(intra_number("IE1234567FA", "S", day()).is_ok());
    }

    #[test]
    fn belgian_numbers_of_the_client_listing() {
        use BelgianNumber::*;
        assert_eq!(
            belgian_number(Some("BE 0123.456.749"), None),
            Valid("0123456749".into())
        );
        // An old 9-digit number gets its leading 0.
        assert_eq!(
            belgian_number(Some("BE123456749"), Some("BE")),
            Valid("0123456749".into())
        );
        assert_eq!(
            belgian_number(Some("1123456770"), Some("BE")),
            Valid("1123456770".into())
        );
        assert_eq!(belgian_number(Some("BE0123456748"), None), Invalid);
        assert_eq!(belgian_number(Some("1123456749"), None), Invalid);
        assert_eq!(belgian_number(Some("BE 12345"), None), Invalid);
        assert_eq!(belgian_number(Some("12345"), Some("BE")), Invalid);
        assert_eq!(belgian_number(Some("NL123456789B01"), Some("BE")), Other);
        assert_eq!(belgian_number(Some("NL123456789B01"), None), Other);
        // No prefix, no address country: Belgian only when it looks so
        // (10 digits, or 9 of an old number).
        assert_eq!(
            belgian_number(Some("0123.456.749"), Some(" ")),
            Valid("0123456749".into())
        );
        assert_eq!(
            belgian_number(Some("123456749"), None),
            Valid("0123456749".into())
        );
        for unknown in ["12345", "12345678901", "123456789B01"] {
            assert_eq!(
                belgian_number(Some(unknown), None),
                Doubt(super::Doubt::CountryUnknown),
                "{unknown}"
            );
        }
        // No prefix, a foreign address: a number that looks Belgian is a
        // warning, not left out silently; another one is of that country.
        for foreign in ["123456789", "0123456749"] {
            assert_eq!(
                belgian_number(Some(foreign), Some("NL")),
                Doubt(super::Doubt::ForeignAddress),
                "{foreign}"
            );
        }
        assert_eq!(belgian_number(Some("123456789B01"), Some("NL")), Other);
        assert_eq!(belgian_number(Some(""), Some("BE")), Other);
        assert_eq!(belgian_number(None, Some("BE")), Other);
    }

    #[test]
    fn test_intra_vat_number() {
        assert_eq!(intra_vat_number(Some("GR 123456789"), None), "EL123456789");
        assert_eq!(intra_vat_number(Some("el123456789"), None), "EL123456789");
        assert_eq!(
            intra_vat_number(Some("123456789"), Some("GR")),
            "EL123456789"
        );
        assert_eq!(
            intra_vat_number(Some("FR 12.345.678.901"), Some("BE")),
            "FR12345678901"
        );
        assert_eq!(
            intra_vat_number(Some("12345678901"), Some("fr")),
            "FR12345678901"
        );
        assert_eq!(intra_vat_number(Some(""), Some("FR")), "");
        assert_eq!(intra_vat_number(None, None), "");
    }
}
