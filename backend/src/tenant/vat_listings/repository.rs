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

/// A VAT number on a sales document, for the client listing.
#[derive(Debug, PartialEq)]
enum BelgianNumber {
    /// A valid Belgian number: its 10 digits (an old 9-digit number gets
    /// its leading 0).
    Valid(String),
    /// Belgian (BE prefix, or no prefix with a Belgian or no address) but
    /// not valid: shown, not left out.
    Invalid,
    /// None, or of another country: not on the listing.
    Other,
}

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
    let belgian = match letters {
        Some(prefix) => prefix == "BE",
        None => country.is_none_or(|c| c.trim().eq_ignore_ascii_case("BE")),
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
        /// The number as typed, when not valid.
        invalid: Option<String>,
    }
    // Latest document first: its name is the one listed.
    let mut per: BTreeMap<String, Client> = BTreeMap::new();
    for row in sales_grids(conn, start, end).await? {
        let (key, invalid) = match belgian_number(row.vat_number.as_deref(), row.country.as_deref())
        {
            BelgianNumber::Valid(digits) => (format!("BE{digits}"), None),
            BelgianNumber::Invalid => (
                format!("#{}", row.customer_id),
                Some(
                    row.vat_number
                        .clone()
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                ),
            ),
            BelgianNumber::Other => continue,
        };
        let client = per.entry(key).or_insert_with(|| Client {
            customer_id: row.customer_id,
            name: row.name.clone(),
            turnover: BigDecimal::zero(),
            vat: BigDecimal::zero(),
            always: false,
            invalid,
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
            invalid: c.invalid.is_some(),
            vat_number: c.invalid.unwrap_or(vat_number),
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
        .map(
            |((_, code), (customer_id, name, vat_number, sum))| IntraListingRow {
                customer_id,
                name,
                vat_number,
                code,
                amount: amount(&sum),
            },
        )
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

/// A number of the intra-Community listing (as `intra_vat_number` gives
/// it) split into its country letters and the rest, unchanged: a member
/// state other than Belgium on `on` (EL for Greece, XI for Northern
/// Ireland; XSD `MSCountryCodeExclBE`), the format of that state, at most
/// 12 characters after the letters. Never cut or changed (issue #6).
pub fn intra_number(vat_number: &str, on: NaiveDate) -> Result<(String, String), &'static str> {
    if vat_number.is_empty() {
        return Err(VAT_MISSING);
    }
    let (Some(prefix), Some(rest)) = (vat_number.get(..2), vat_number.get(2..)) else {
        return Err(EU_VAT_INVALID);
    };
    let ok = prefix != "BE"
        && eu::is_eu_vat_prefix(prefix, on)
        && eu::vat_number_format_ok(vat_number, on)
        && !rest.is_empty()
        && rest.chars().count() <= 12;
    if ok {
        Ok((prefix.to_string(), rest.to_string()))
    } else {
        Err(EU_VAT_INVALID)
    }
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
        let rows = clients_on(&mut conn, pack, year).await?;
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
            match intra_number(&r.vat_number, start) {
                Ok((country, vat_number)) => clients.push(IntraClient {
                    country,
                    vat_number,
                    code: r.code.clone(),
                    amount: decimal(&r.amount),
                }),
                Err(message) => {
                    problems.push(tr_format(message, format!("{} ({})", r.name, r.vat_number)))
                }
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
            assert_eq!(intra_number(wrong, day()), Err(EU_VAT_INVALID), "{wrong}");
        }
        assert_eq!(
            intra_number("NL123456789B01", day()),
            Ok(("NL".into(), "123456789B01".into()))
        );
        assert_eq!(
            intra_number("FR12345678901", day()),
            Ok(("FR".into(), "12345678901".into()))
        );
        assert_eq!(
            intra_number(&intra_vat_number(Some("GR 123456789"), None), day()),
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
            assert_eq!(intra_number(wrong, day()), Err(EU_VAT_INVALID), "{wrong}");
        }
        // The format of the state: too short, letters where digits go.
        for wrong in ["DE12345678", "FR1234567890", "ATU1234567"] {
            assert_eq!(intra_number(wrong, day()), Err(EU_VAT_INVALID), "{wrong}");
        }
        assert_eq!(intra_number("", day()), Err(VAT_MISSING));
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
        assert_eq!(belgian_number(Some("NL123456789B01"), Some("BE")), Other);
        assert_eq!(belgian_number(Some("123456789"), Some("NL")), Other);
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
