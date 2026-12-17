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

//! The small business exemption (VAT directive 2006/112/EC art. 284; the
//! Dutch KOR, Wet OB art. 25a): a pack gives the yearly limit and the
//! mention on the invoice; the company switches it on from a date. While it
//! is on, a sales invoice or credit note carries no VAT (every line exempt,
//! category E) and the pack's mention, and an invoice that would bring the
//! year's domestic turnover over the limit is refused: the supply that
//! crosses it is taxed (Wet OB art. 25a lid 9).

use crate::common::error::RepositoryResult;
use crate::countries::dated::Dated;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::BTreeMap;
use std::str::FromStr;

/// The exemption of a pack (`countries/<cc>/small_business.json`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SmallBusinessExemption {
    /// The yearly domestic turnover limit, in the pack's currency.
    pub limit: String,
    /// The mention on the invoice per language (nl, fr, en, hu).
    pub mention: BTreeMap<String, String>,
}

impl SmallBusinessExemption {
    pub fn limit(&self) -> BigDecimal {
        BigDecimal::from_str(&self.limit).unwrap_or_default()
    }

    /// The mention in `language`, else in the first language there is.
    pub fn mention_in(&self, language: &str) -> String {
        self.mention
            .get(language)
            .or_else(|| self.mention.values().next())
            .cloned()
            .unwrap_or_default()
    }
}

/// A period the exemption applied, from its first day to its last
/// (`None`: it still applies).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Period {
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
}

impl Period {
    pub fn covers(&self, date: NaiveDate) -> bool {
        self.start_date <= date && self.end_date.is_none_or(|end| date <= end)
    }
}

/// The company's exemption: the periods it applied (history), and the last
/// one. Turning it off ends the open period; it does not change the past.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Setting {
    /// The last period is still open.
    pub enabled: bool,
    /// The first day of the last period.
    pub start_date: Option<NaiveDate>,
    /// The last day of the last period, once it ended.
    pub end_date: Option<NaiveDate>,
    /// All periods, oldest first.
    pub periods: Vec<Period>,
}

impl Setting {
    pub fn of(periods: Vec<Period>) -> Self {
        let last = periods.last();
        Setting {
            enabled: last.is_some_and(|p| p.end_date.is_none()),
            start_date: last.map(|p| p.start_date),
            end_date: last.and_then(|p| p.end_date),
            periods,
        }
    }

    /// Open from `start`.
    pub fn open_from(start: NaiveDate) -> Self {
        Self::of(vec![Period {
            start_date: start,
            end_date: None,
        }])
    }

    /// Whether the exemption applies to a document of `date`: a period
    /// covers it.
    pub fn applies_on(&self, date: NaiveDate) -> bool {
        self.periods.iter().any(|p| p.covers(date))
    }

    fn open(&self) -> Option<&Period> {
        self.periods.last().filter(|p| p.end_date.is_none())
    }
}

/// Turning the exemption on from `start_date`, or off with `end_date` as
/// its last day (default: yesterday, or the day of the last document under
/// the exemption when that is later).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, utoipa::ToSchema)]
pub struct Switch {
    pub enabled: bool,
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
}

/// What the books say when the exemption is switched.
#[derive(Clone, Debug, Default)]
pub struct SwitchFacts {
    pub today: NaiveDate,
    pub setting: Setting,
    /// The limit of the pack on the start day; `None`: no exemption.
    pub limit: Option<BigDecimal>,
    /// The domestic turnover of the start day's year.
    pub turnover: BigDecimal,
    /// The last day of the last closed VAT return.
    pub last_closed_return: Option<NaiveDate>,
    /// The date of the last final sales document with VAT.
    pub last_vat_document: Option<NaiveDate>,
    /// The first and the last final sales document under the exemption
    /// since the start of the open period.
    pub exempt_in_open: Option<(NaiveDate, NaiveDate)>,
}

/// What a switch does to the periods.
#[derive(Clone, Debug, PartialEq)]
pub enum SwitchPlan {
    Unchanged,
    /// A new open period from this day.
    Open(NaiveDate),
    /// The open period starts on another day.
    MoveStart(NaiveDate),
    /// The open period ends on this day.
    Close(NaiveDate),
    /// The open period never applied to a document and starts after its
    /// end: it goes.
    Drop,
    Refused(&'static str),
}

/// The rules of turning the exemption on or off (Wet OB art. 25a). On: not
/// from a day a closed VAT return or a final document with VAT already
/// covers, not over an earlier period, and not when the year's turnover is
/// already at the limit. The request must reach the Belastingdienst four
/// weeks before the start of the return period (art. 25a lid 5); that is
/// the owner's to do, the screen says so. Off: not before the last
/// document issued under the exemption.
pub fn plan(switch: &Switch, facts: &SwitchFacts) -> SwitchPlan {
    let open = facts.setting.open();
    if !switch.enabled {
        let Some(open) = open else {
            return SwitchPlan::Unchanged;
        };
        let last_exempt = facts.exempt_in_open.map(|(_, last)| last);
        let yesterday = facts.today.pred_opt().unwrap_or(facts.today);
        let end = switch
            .end_date
            .unwrap_or_else(|| last_exempt.map_or(yesterday, |last| last.max(yesterday)));
        if last_exempt.is_some_and(|last| end < last) {
            return SwitchPlan::Refused(END_BEFORE_EXEMPT_DOCUMENT);
        }
        if end < open.start_date {
            return SwitchPlan::Drop;
        }
        return SwitchPlan::Close(end);
    }
    let Some(start) = switch.start_date else {
        return SwitchPlan::Refused(START_DATE_REQUIRED);
    };
    let Some(limit) = &facts.limit else {
        return SwitchPlan::Refused(NO_EXEMPTION_IN_PACK);
    };
    if open.is_some_and(|p| p.start_date == start) {
        return SwitchPlan::Unchanged;
    }
    if facts.last_closed_return.is_some_and(|end| start <= end) {
        return SwitchPlan::Refused(START_IN_CLOSED_RETURN);
    }
    if facts.last_vat_document.is_some_and(|date| start <= date) {
        return SwitchPlan::Refused(START_BEFORE_VAT_DOCUMENT);
    }
    let previous = facts
        .setting
        .periods
        .iter()
        .filter_map(|p| p.end_date)
        .max();
    if previous.is_some_and(|end| start <= end) {
        return SwitchPlan::Refused(START_IN_EARLIER_PERIOD);
    }
    if &facts.turnover >= limit {
        return SwitchPlan::Refused(LIMIT_ALREADY_REACHED);
    }
    match open {
        Some(_) if facts.exempt_in_open.is_some_and(|(first, _)| start > first) => {
            SwitchPlan::Refused(START_AFTER_EXEMPT_DOCUMENT)
        }
        Some(_) => SwitchPlan::MoveStart(start),
        None => SwitchPlan::Open(start),
    }
}

/// What finalizing a sales document under the exemption gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// The exemption does not apply (no scheme in the pack, off, or before
    /// its start).
    NotApplicable,
    /// It applies: print this mention.
    Exempt(String),
    /// A line is not exempt (category other than E) or there is VAT.
    VatOnDocument,
    /// The invoice brings the year's turnover over the limit.
    LimitCrossed,
}

/// The VAT categories a line may have under the exemption: exempt (E), and
/// the supplies whose place is abroad or whose VAT the customer owes:
/// reverse charge (AE), intra-community (K) and export (G). The KOR only
/// exempts domestic supplies; these stay as they are. To be checked with
/// the accountant (D10).
pub const CATEGORIES_UNDER_EXEMPTION: [&str; 4] = ["E", "AE", "K", "G"];

/// The facts of a sales document for [`check`].
pub struct DocumentFacts<'a> {
    pub date: NaiveDate,
    pub language: &'a str,
    pub credit_note: bool,
    /// The VAT categories of its lines.
    pub categories: &'a [String],
    pub total_vat: &'a BigDecimal,
    pub net: &'a BigDecimal,
    /// The customer is in the company's country (or has none): only then
    /// does the net count towards the limit, as in [`turnover_on`].
    pub domestic: bool,
    /// The domestic turnover of the year before this document.
    pub turnover_before: &'a BigDecimal,
}

/// Whether a document may be finalized under the exemption, and its mention.
pub fn check(
    scheme: Option<&Dated<SmallBusinessExemption>>,
    setting: &Setting,
    facts: &DocumentFacts,
) -> Check {
    let Some(scheme) = scheme else {
        return Check::NotApplicable;
    };
    if !setting.applies_on(facts.date) {
        return Check::NotApplicable;
    }
    if !facts.total_vat.is_zero()
        || facts
            .categories
            .iter()
            .any(|c| !CATEGORIES_UNDER_EXEMPTION.contains(&c.as_str()))
    {
        return Check::VatOnDocument;
    }
    if !facts.credit_note
        && facts.domestic
        && facts.turnover_before + facts.net > scheme.value.limit()
    {
        return Check::LimitCrossed;
    }
    Check::Exempt(scheme.value.mention_in(facts.language))
}

/// Whether the company is under the exemption on `on`: its pack has the
/// scheme and the setting applies. A company under the Dutch KOR files no
/// VAT return.
pub async fn applies(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    on: NaiveDate,
) -> RepositoryResult<bool> {
    if pack.small_business_exemption(on).is_none() {
        return Ok(false);
    }
    Ok(setting_on(conn).await?.applies_on(on))
}

/// A VAT return is refused under the exemption.
pub const NO_VAT_RETURN: &str =
    "Kisvállalkozói mentesség (KOR) alatt nincs áfabevallás: kapcsolja ki a mentességet";

/// The draft sales document `id` at finalize, for the company's `pack`:
/// its lines' VAT categories, its customer's country, the setting and the
/// year's domestic turnover before it, then [`check`]. A credit note
/// follows the invoice it credits: one issued with VAT (before the
/// exemption, or without its mention) is corrected with VAT. Called with
/// the document counter locked, so two documents cannot both pass the
/// limit.
pub async fn check_document(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    id: uuid::Uuid,
    totals: DocumentTotals<'_>,
) -> RepositoryResult<Check> {
    let Some(scheme) = pack.small_business_exemption(totals.date) else {
        return Ok(Check::NotApplicable);
    };
    let setting = setting_on(&mut *conn).await?;
    if !setting.applies_on(totals.date) {
        return Ok(Check::NotApplicable);
    }
    let (country, credited): (Option<String>, Option<(NaiveDate, bool)>) = {
        let row: (Option<String>, Option<NaiveDate>, Option<bool>) = sqlx::query_as(
            "SELECT a.country_code, o.invoice_date, o.seller ? 'small_business_exemption'
             FROM invoices i
             JOIN customers c ON c.id = i.customer_id
             LEFT JOIN address a ON a.id = c.billing_address
             LEFT JOIN invoices o ON o.id = i.credited_invoice_id
             WHERE i.id = $1",
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        (row.0, row.1.map(|date| (date, row.2.unwrap_or(false))))
    };
    if let Some((date, mention)) = credited
        && !(mention && setting.applies_on(date))
    {
        return Ok(Check::NotApplicable);
    }
    let categories: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT t.tax_category FROM invoice_lines l JOIN taxes t ON t.id = l.tax_id
         WHERE l.invoice_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let turnover_before =
        turnover_on(&mut *conn, year_of(totals.date), pack.country(), Some(id)).await?;
    let domestic = country
        .as_deref()
        .map(str::trim)
        .is_none_or(|c| c.is_empty() || c.eq_ignore_ascii_case(pack.country()));
    Ok(check(
        Some(scheme),
        &setting,
        &DocumentFacts {
            date: totals.date,
            language: totals.language,
            credit_note: totals.credit_note,
            categories: &categories,
            total_vat: totals.total_vat,
            net: totals.net,
            domestic,
            turnover_before: &turnover_before,
        },
    ))
}

/// What [`check_document`] needs of the document itself.
pub struct DocumentTotals<'a> {
    pub date: NaiveDate,
    pub language: &'a str,
    pub credit_note: bool,
    pub total_vat: &'a BigDecimal,
    pub net: &'a BigDecimal,
}

pub const VAT_UNDER_EXEMPTION: &str =
    "Kisvállalkozói mentesség (KOR): a számla minden sora áfamentes (E kategória) kell legyen";
pub const LIMIT_CROSSED: &str = "Ez a számla átlépi a kisvállalkozói mentesség (KOR) éves határát: kapcsolja ki a mentességet, és állítsa ki a számlát áfával";
pub const START_DATE_REQUIRED: &str = "Adja meg a mentesség kezdőnapját";
pub const NO_EXEMPTION_IN_PACK: &str = "A cég országában nincs kisvállalkozói mentesség";

pub const START_IN_CLOSED_RETURN: &str =
    "A kezdőnapra már lezárt áfabevallás vonatkozik: a mentesség egy későbbi napon kezdődhet";
pub const START_BEFORE_VAT_DOCUMENT: &str =
    "A kezdőnap után már van áfás végleges számla: a mentesség csak utána kezdődhet";
pub const START_IN_EARLIER_PERIOD: &str = "A kezdőnap egy korábbi mentességi időszakba esik";
pub const LIMIT_ALREADY_REACHED: &str =
    "Az év belföldi forgalma már elérte a kisvállalkozói mentesség határát";
pub const START_AFTER_EXEMPT_DOCUMENT: &str =
    "Már van számla a mentesség alatt a régi kezdőnap után: a kezdőnap nem kerülhet utána";
pub const END_BEFORE_EXEMPT_DOCUMENT: &str =
    "A mentesség utolsó napja nem lehet az utolsó mentes számla előtt";

/// The company's periods (off when never set).
pub async fn setting_on(conn: &mut PgConnection) -> RepositoryResult<Setting> {
    Ok(Setting::of(
        sqlx::query_as::<_, Period>(
            "SELECT start_date, end_date FROM small_business_periods ORDER BY start_date",
        )
        .fetch_all(&mut *conn)
        .await?,
    ))
}

/// Gathers the [`SwitchFacts`], applies the [`plan`] and saves it.
/// `pack` gives the limit; the periods are locked while deciding.
pub async fn switch(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    switch: &Switch,
    today: NaiveDate,
) -> RepositoryResult<SwitchPlan> {
    sqlx::query("LOCK TABLE small_business_periods IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *conn)
        .await?;
    let setting = setting_on(&mut *conn).await?;
    let start = switch.start_date.unwrap_or(today);
    let open_start = setting.open().map(|p| p.start_date);
    let last_closed_return: Option<NaiveDate> =
        sqlx::query_scalar("SELECT max(period_end) FROM vat_returns WHERE status = 'closed'")
            .fetch_one(&mut *conn)
            .await?;
    let last_vat_document: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT max(invoice_date) FROM invoices WHERE status = 'final' AND total_vat <> 0",
    )
    .fetch_one(&mut *conn)
    .await?;
    let exempt_in_open: Option<(Option<NaiveDate>, Option<NaiveDate>)> = match open_start {
        Some(open) => Some(
            sqlx::query_as(
                "SELECT min(invoice_date), max(invoice_date) FROM invoices
                 WHERE status = 'final' AND seller ? 'small_business_exemption'
                   AND invoice_date >= $1",
            )
            .bind(open)
            .fetch_one(&mut *conn)
            .await?,
        ),
        None => None,
    };
    let facts = SwitchFacts {
        today,
        limit: pack
            .small_business_exemption(start.max(today))
            .map(|s| s.value.limit()),
        turnover: turnover_on(&mut *conn, year_of(start), pack.country(), None).await?,
        last_closed_return,
        last_vat_document,
        exempt_in_open: exempt_in_open.and_then(|(first, last)| first.zip(last)),
        setting,
    };
    let plan = plan(switch, &facts);
    let statement = match &plan {
        SwitchPlan::Open(start) => Some(
            sqlx::query("INSERT INTO small_business_periods (start_date) VALUES ($1)").bind(*start),
        ),
        SwitchPlan::MoveStart(start) => Some(
            sqlx::query(
                "UPDATE small_business_periods SET start_date = $1, updated_at = now()
                 WHERE end_date IS NULL",
            )
            .bind(*start),
        ),
        SwitchPlan::Close(end) => Some(
            sqlx::query(
                "UPDATE small_business_periods SET end_date = $1, updated_at = now()
                 WHERE end_date IS NULL",
            )
            .bind(*end),
        ),
        SwitchPlan::Drop => Some(sqlx::query(
            "DELETE FROM small_business_periods WHERE end_date IS NULL",
        )),
        SwitchPlan::Unchanged | SwitchPlan::Refused(_) => None,
    };
    if let Some(statement) = statement {
        statement.execute(&mut *conn).await?;
    }
    Ok(plan)
}

/// The domestic turnover of a calendar year: the net of the final invoices
/// minus the final credit notes whose customer is in `country` (or has no
/// country), leaving out the document `except`.
pub async fn turnover_on(
    conn: &mut PgConnection,
    year: i32,
    country: &str,
    except: Option<uuid::Uuid>,
) -> RepositoryResult<BigDecimal> {
    let sum: Option<BigDecimal> = sqlx::query_scalar(
        "SELECT sum(CASE WHEN kind = 'credit_note' THEN -total_net ELSE total_net END)
         FROM invoices
         WHERE status = 'final' AND extract(year FROM invoice_date) = $1
           AND coalesce(nullif(customer #>> '{address_parts,country_code}', ''), $2) = $2
           AND ($3::uuid IS NULL OR id <> $3)",
    )
    .bind(year)
    .bind(country)
    .bind(except)
    .fetch_one(&mut *conn)
    .await?;
    Ok(sum.unwrap_or_default().with_scale(2))
}

/// What the screen shows: the setting, the limit and the year's turnover.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Status {
    /// Whether the company's pack has the exemption.
    pub available: bool,
    #[serde(flatten)]
    pub setting: Setting,
    pub year: i32,
    /// The limit; `null` without exemption.
    pub limit: Option<String>,
    pub turnover: String,
    /// The limit minus the turnover (negative: crossed).
    pub remaining: Option<String>,
    /// The turnover reached the limit.
    pub limit_reached: bool,
}

pub fn status(
    scheme: Option<&Dated<SmallBusinessExemption>>,
    setting: Setting,
    year: i32,
    turnover: BigDecimal,
) -> Status {
    let limit = scheme.map(|s| s.value.limit().with_scale(2));
    let remaining = limit.as_ref().map(|l| (l - &turnover).with_scale(2));
    Status {
        available: scheme.is_some(),
        setting,
        year,
        limit_reached: limit.as_ref().is_some_and(|l| &turnover >= l),
        limit: limit.map(|l| l.to_plain_string()),
        remaining: remaining.map(|r| r.to_plain_string()),
        turnover: turnover.with_scale(2).to_plain_string(),
    }
}

/// The year of a document date.
pub fn year_of(date: NaiveDate) -> i32 {
    date.year()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::dated::Source;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn scheme() -> Dated<SmallBusinessExemption> {
        Dated {
            key: "kor".into(),
            valid_from: date("2020-01-01"),
            valid_to: None,
            source: Source {
                law: "test".into(),
                url: None,
                note: None,
            },
            value: SmallBusinessExemption {
                limit: "20000".into(),
                mention: [("nl".to_string(), "KOR".to_string())].into(),
            },
        }
    }

    fn on() -> Setting {
        Setting::open_from(date("2027-01-01"))
    }

    #[test]
    fn the_exemption_follows_the_setting_and_the_rules() {
        let exempt = vec!["E".to_string()];
        let taxed = vec!["S".to_string()];
        let zero = d("0");
        let facts = |categories, vat, net, before, credit_note, when| DocumentFacts {
            date: date(when),
            language: "nl",
            credit_note,
            categories,
            total_vat: vat,
            net,
            domestic: true,
            turnover_before: before,
        };
        let s = scheme();
        let hundred = d("100");
        let before = d("19900");
        let more = d("19900.01");
        let vat = d("21");
        let one = d("1");
        let check_with = |setting: &Setting, f: &DocumentFacts| check(Some(&s), setting, f);
        // Off, before the start, or no scheme: not applicable.
        let f = facts(&taxed, &vat, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&Setting::default(), &f), Check::NotApplicable);
        let f = facts(&taxed, &vat, &hundred, &zero, false, "2026-12-31");
        assert_eq!(check_with(&on(), &f), Check::NotApplicable);
        assert_eq!(check(None, &on(), &f), Check::NotApplicable);
        // On: no VAT, every line exempt.
        let f = facts(&taxed, &zero, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::VatOnDocument);
        let f = facts(&exempt, &one, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::VatOnDocument);
        let f = facts(&exempt, &zero, &hundred, &before, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::Exempt("KOR".into()));
        // The invoice that crosses the limit is refused; a credit note is not.
        let f = facts(&exempt, &zero, &hundred, &more, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::LimitCrossed);
        let f = facts(&exempt, &zero, &hundred, &more, true, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::Exempt("KOR".into()));
    }

    #[test]
    fn supplies_abroad_stay_out_of_the_limit() {
        let zero = d("0");
        let hundred = d("100");
        let more = d("19900.01");
        let s = scheme();
        for category in ["AE", "K", "G"] {
            let categories = vec!["E".to_string(), category.to_string()];
            let mut facts = DocumentFacts {
                date: date("2027-03-01"),
                language: "nl",
                credit_note: false,
                categories: &categories,
                total_vat: &zero,
                net: &hundred,
                domestic: false,
                turnover_before: &more,
            };
            // A customer abroad: its net does not count.
            assert_eq!(check(Some(&s), &on(), &facts), Check::Exempt("KOR".into()));
            // A domestic one: it does.
            facts.domestic = true;
            assert_eq!(check(Some(&s), &on(), &facts), Check::LimitCrossed);
        }
        let reduced = vec!["S".to_string()];
        let facts = DocumentFacts {
            date: date("2027-03-01"),
            language: "nl",
            credit_note: false,
            categories: &reduced,
            total_vat: &zero,
            net: &hundred,
            domestic: false,
            turnover_before: &zero,
        };
        assert_eq!(check(Some(&s), &on(), &facts), Check::VatOnDocument);
    }

    #[test]
    fn periods_keep_the_history() {
        let setting = Setting::of(vec![
            Period {
                start_date: date("2027-01-01"),
                end_date: Some(date("2027-06-30")),
            },
            Period {
                start_date: date("2028-01-01"),
                end_date: None,
            },
        ]);
        assert!(setting.enabled);
        assert_eq!(setting.start_date, Some(date("2028-01-01")));
        assert!(!setting.applies_on(date("2026-12-31")));
        assert!(setting.applies_on(date("2027-06-30")));
        assert!(!setting.applies_on(date("2027-07-01")));
        assert!(setting.applies_on(date("2030-01-01")));
        let ended = Setting::of(setting.periods[..1].to_vec());
        assert!(!ended.enabled);
        assert_eq!(ended.end_date, Some(date("2027-06-30")));
        // An invoice of May 2027 stays under the exemption after it ended.
        assert!(ended.applies_on(date("2027-05-01")));
    }

    #[test]
    fn the_switch_follows_the_rules() {
        let on_from = |start: &str| Switch {
            enabled: true,
            start_date: Some(date(start)),
            end_date: None,
        };
        let off = |end: Option<&str>| Switch {
            enabled: false,
            start_date: None,
            end_date: end.map(date),
        };
        let facts = SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            turnover: d("5000"),
            ..SwitchFacts::default()
        };
        assert_eq!(
            plan(&on_from("2027-07-01"), &facts),
            SwitchPlan::Open(date("2027-07-01"))
        );
        let no_start = Switch {
            enabled: true,
            ..Switch::default()
        };
        assert_eq!(
            plan(&no_start, &facts),
            SwitchPlan::Refused(START_DATE_REQUIRED)
        );
        let no_scheme = SwitchFacts {
            limit: None,
            ..facts.clone()
        };
        assert_eq!(
            plan(&on_from("2027-07-01"), &no_scheme),
            SwitchPlan::Refused(NO_EXEMPTION_IN_PACK)
        );
        // Not in a closed return, not before a document with VAT.
        let closed = SwitchFacts {
            last_closed_return: Some(date("2027-06-30")),
            ..facts.clone()
        };
        assert_eq!(
            plan(&on_from("2027-06-01"), &closed),
            SwitchPlan::Refused(START_IN_CLOSED_RETURN)
        );
        let vat = SwitchFacts {
            last_vat_document: Some(date("2027-07-01")),
            ..facts.clone()
        };
        assert_eq!(
            plan(&on_from("2027-07-01"), &vat),
            SwitchPlan::Refused(START_BEFORE_VAT_DOCUMENT)
        );
        // Not when the year's turnover is at the limit.
        let full = SwitchFacts {
            turnover: d("20000"),
            ..facts.clone()
        };
        assert_eq!(
            plan(&on_from("2027-07-01"), &full),
            SwitchPlan::Refused(LIMIT_ALREADY_REACHED)
        );
        // Not over an earlier period.
        let earlier = SwitchFacts {
            setting: Setting::of(vec![Period {
                start_date: date("2027-01-01"),
                end_date: Some(date("2027-03-31")),
            }]),
            ..facts.clone()
        };
        assert_eq!(
            plan(&on_from("2027-03-01"), &earlier),
            SwitchPlan::Refused(START_IN_EARLIER_PERIOD)
        );
        // Off: nothing open, nothing to do.
        assert_eq!(plan(&off(None), &facts), SwitchPlan::Unchanged);
        // Off: yesterday by default, or the last exempt document.
        let open = SwitchFacts {
            setting: Setting::open_from(date("2027-01-01")),
            ..facts.clone()
        };
        assert_eq!(
            plan(&off(None), &open),
            SwitchPlan::Close(date("2027-05-09"))
        );
        let issued = SwitchFacts {
            exempt_in_open: Some((date("2027-02-01"), date("2027-05-10"))),
            ..open.clone()
        };
        assert_eq!(
            plan(&off(None), &issued),
            SwitchPlan::Close(date("2027-05-10"))
        );
        assert_eq!(
            plan(&off(Some("2027-04-30")), &issued),
            SwitchPlan::Refused(END_BEFORE_EXEMPT_DOCUMENT)
        );
        // A period that never applied goes.
        let future = SwitchFacts {
            setting: Setting::open_from(date("2027-07-01")),
            ..facts.clone()
        };
        assert_eq!(plan(&off(None), &future), SwitchPlan::Drop);
        // The start of the open period moves, not past an exempt document.
        assert_eq!(plan(&on_from("2027-01-01"), &issued), SwitchPlan::Unchanged);
        assert_eq!(
            plan(&on_from("2027-03-01"), &issued),
            SwitchPlan::Refused(START_AFTER_EXEMPT_DOCUMENT)
        );
        assert_eq!(
            plan(&on_from("2026-12-01"), &issued),
            SwitchPlan::MoveStart(date("2026-12-01"))
        );
    }

    #[test]
    fn the_status_warns_at_the_limit() {
        let s = scheme();
        let below = status(Some(&s), on(), 2027, d("19999.99"));
        assert!(!below.limit_reached);
        assert_eq!(below.remaining.as_deref(), Some("0.01"));
        assert_eq!(below.limit.as_deref(), Some("20000.00"));
        let at = status(Some(&s), on(), 2027, d("20000"));
        assert!(at.limit_reached);
        let none = status(None, Setting::default(), 2027, d("5"));
        assert!(!none.available && !none.limit_reached);
        assert_eq!(none.limit, None);
        assert_eq!(none.turnover, "5.00");
    }

    #[test]
    fn the_mention_falls_back_to_a_language_there_is() {
        let s = scheme();
        assert_eq!(s.value.mention_in("nl"), "KOR");
        assert_eq!(s.value.mention_in("fr"), "KOR");
    }

    /// The setting, the turnover and the check at finalize, with the Dutch
    /// pack, on a scratch database with all tenant migrations (it commits;
    /// recreate the database before running it again):
    ///
    ///   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
    ///     cargo test small_business_on_a_database -- --ignored
    #[tokio::test]
    #[ignore]
    async fn small_business_on_a_database() {
        use crate::tenant::invoices::repository::FinalizeOutcome;
        use crate::tenant::vat_returns::tests::{SEED, TAX_21, finalize_sale, sales_draft};
        let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
        let tax_e = "00000000-0000-0000-0000-0000000000e0";
        sqlx::query(
            "INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id)
             VALUES ($1::uuid, 0, 'Vrijgesteld', 'NL', 'E', '00000000-0000-0000-0000-000000000001')",
        )
        .bind(tax_e)
        .execute(&pool)
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();

        // Off until switched on; on needs a start date.
        assert_eq!(setting_on(&mut conn).await.unwrap(), Setting::default());
        let nl = &crate::countries::nl::Netherlands;
        let today = date("2026-12-01");
        let mut tx = pool.begin().await.unwrap();
        let no_start = Switch {
            enabled: true,
            ..Switch::default()
        };
        assert_eq!(
            switch(&mut tx, nl, &no_start, today).await.unwrap(),
            SwitchPlan::Refused(START_DATE_REQUIRED)
        );
        let start = Switch {
            enabled: true,
            start_date: Some(date("2027-01-01")),
            end_date: None,
        };
        assert_eq!(
            switch(&mut tx, nl, &start, today).await.unwrap(),
            SwitchPlan::Open(date("2027-01-01"))
        );
        tx.commit().await.unwrap();
        assert_eq!(setting_on(&mut conn).await.unwrap(), on());

        // A final invoice of 19,900 (its customer has no address: domestic).
        let first = sales_draft(&pool, 901, 1, "2027-02-01", tax_e, "19900.00").await;
        assert_eq!(
            finalize_sale(&pool, first).await.unwrap(),
            FinalizeOutcome::Finalized
        );
        assert_eq!(
            turnover_on(&mut conn, 2027, "NL", None).await.unwrap(),
            d("19900.00")
        );
        assert_eq!(
            turnover_on(&mut conn, 2027, "NL", Some(first))
                .await
                .unwrap(),
            d("0.00")
        );
        assert_eq!(
            turnover_on(&mut conn, 2026, "NL", None).await.unwrap(),
            d("0.00")
        );

        let totals = |vat, net| DocumentTotals {
            date: date("2027-03-01"),
            language: "nl",
            credit_note: false,
            total_vat: vat,
            net,
        };
        let zero = d("0");
        let hundred = d("100");
        let more = d("100.01");
        let exempt = sales_draft(&pool, 902, 1, "2027-03-01", tax_e, "100.00").await;
        let check = check_document(&mut conn, nl, exempt, totals(&zero, &hundred))
            .await
            .unwrap();
        assert!(matches!(check, Check::Exempt(m) if m.contains("kleineondernemersregeling")));
        let check = check_document(&mut conn, nl, exempt, totals(&zero, &more))
            .await
            .unwrap();
        assert_eq!(check, Check::LimitCrossed);
        let taxed = sales_draft(&pool, 903, 1, "2027-03-01", TAX_21, "100.00").await;
        let check = check_document(&mut conn, nl, taxed, totals(&zero, &hundred))
            .await
            .unwrap();
        assert_eq!(check, Check::VatOnDocument);
        // The Belgian pack has no exemption.
        let be = crate::countries::pack("BE");
        let check = check_document(&mut conn, be, taxed, totals(&zero, &hundred))
            .await
            .unwrap();
        assert_eq!(check, Check::NotApplicable);
    }
}
