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
//! year's turnover over the limit is refused: the supply that crosses it is
//! taxed (Wet OB art. 25a lid 9). The turnover is every supply taxable in
//! the company's country, counted per line by its VAT category (art. 25
//! lid 1, see [`counts_towards_limit`]), not by the customer's country.

use crate::common::error::RepositoryResult;
use crate::countries::dated::Dated;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::BTreeMap;
use std::str::FromStr;

/// SQL for "the customer is domestic": its country `$column` (the address
/// of a draft, the copy on a final invoice) is the company's country
/// (parameter `$2`), ignoring case and spaces, or it has none. One rule
/// for [`turnover_on`] and [`check_document`].
macro_rules! domestic_sql {
    ($column:literal) => {
        concat!(
            "coalesce(upper(nullif(trim(",
            $column,
            "), '')), upper($2)) = upper($2)"
        )
    };
}

/// The exemption of a pack (`countries/<cc>/small_business.json`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SmallBusinessExemption {
    /// The yearly turnover limit, in the pack's currency.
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

    /// Whether one period covers every day from `start` to `end`.
    pub fn covers_whole(&self, start: NaiveDate, end: NaiveDate) -> bool {
        self.periods
            .iter()
            .any(|p| p.start_date <= start && p.end_date.is_none_or(|last| end <= last))
    }

    fn open(&self) -> Option<&Period> {
        self.periods.last().filter(|p| p.end_date.is_none())
    }
}

/// Turning the exemption on from `start_date` (the first day of a VAT
/// return period), or off with `end_date` as its last day (default: the
/// end of the current return period; with `limit_crossed`, yesterday or
/// the day of the last document under the exemption when that is later).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, utoipa::ToSchema)]
pub struct Switch {
    pub enabled: bool,
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    /// The turnover of the calendar year before the start, entered or
    /// confirmed by the owner when the books in Obvia do not cover that
    /// whole year (a decimal, e.g. "18250.00"). Stored with who entered it.
    #[serde(default)]
    pub previous_year_turnover: Option<String>,
    /// The turnover of the start's year from 1 January to the day before
    /// the books in Obvia start, when they start after 1 January of that
    /// year (a decimal). Stored with who entered it; added to the year's
    /// turnover.
    #[serde(default)]
    pub before_books_turnover: Option<String>,
    /// Off because the limit is crossed: the exemption ends at once (art.
    /// 25a lid 9). Without it, a voluntary end falls on the last day of a
    /// VAT return period.
    #[serde(default)]
    pub limit_crossed: bool,
}

/// What the books say when the exemption is switched.
#[derive(Clone, Debug, Default)]
pub struct SwitchFacts {
    pub today: NaiveDate,
    pub setting: Setting,
    /// The limit of the pack on the start day; `None`: no exemption.
    pub limit: Option<BigDecimal>,
    /// The turnover of the start day's year: the books, plus the owner's
    /// figure for the part before the books when they start after 1 January.
    pub turnover: BigDecimal,
    /// The books start after 1 January of the start's year and the owner
    /// gave no figure for the part before them: never taken as 0.
    pub before_books_missing: bool,
    /// The switch carries a figure of the owner that would be stored: it
    /// is checked against the limit even when nothing else changes.
    pub figures_entered: bool,
    /// The turnover of the calendar year before the start day's year: from
    /// the books when they cover that whole year, else the owner's last
    /// figure. `None`: neither; it is never taken as 0.
    pub previous_turnover: Option<BigDecimal>,
    /// VAT returns per quarter (else per month): a voluntary end falls on
    /// the last day of such a period.
    pub quarterly: bool,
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
    /// Refused: the exemption can start again from this day at the
    /// earliest (the message has a `{0}` for it).
    RefusedUntil(&'static str, NaiveDate),
}

/// The rules of turning the exemption on or off (Wet OB art. 25a).
///
/// On: from the first day of a VAT return period (art. 25a lid 5), not
/// from a day a closed VAT return or a final document with VAT already
/// covers, not over an earlier period, not before 1 January of the
/// second year after the last period ended (re-entry, art. 25a lid 7 and
/// 9), and only when the turnover of the previous calendar year and of the
/// start day's year up to it is not more than the limit (art. 25a lid 1:
/// "niet meer dan"). The request must reach the Belastingdienst four weeks
/// before the start of the return period (art. 25a lid 5); that is the
/// owner's to do, the screen says so.
///
/// Off: not before the last document issued under the exemption. A
/// voluntary end falls on the last day of a VAT return period (it takes
/// effect on the first day of the next); when the limit is crossed it ends
/// at once.
pub fn plan(switch: &Switch, facts: &SwitchFacts) -> SwitchPlan {
    let open = facts.setting.open();
    if !switch.enabled {
        let Some(open) = open else {
            return SwitchPlan::Unchanged;
        };
        let last_exempt = facts.exempt_in_open.map(|(_, last)| last);
        let yesterday = facts.today.pred_opt().unwrap_or(facts.today);
        // Crossing the limit: at once. Else the end of the current return
        // period (today's, never one already over).
        let end = switch.end_date.unwrap_or(if switch.limit_crossed {
            last_exempt.map_or(yesterday, |last| last.max(yesterday))
        } else {
            return_period_end(
                last_exempt.map_or(facts.today, |last| last.max(facts.today)),
                facts.quarterly,
            )
        });
        if last_exempt.is_some_and(|last| end < last) {
            return SwitchPlan::Refused(END_BEFORE_EXEMPT_DOCUMENT);
        }
        if end < open.start_date {
            return SwitchPlan::Drop;
        }
        if !switch.limit_crossed && return_period_end(end, facts.quarterly) != end {
            return SwitchPlan::Refused(END_NOT_AT_PERIOD_END);
        }
        return SwitchPlan::Close(end);
    }
    let Some(start) = switch.start_date else {
        return SwitchPlan::Refused(START_DATE_REQUIRED);
    };
    let Some(limit) = &facts.limit else {
        return SwitchPlan::Refused(NO_EXEMPTION_IN_PACK);
    };
    // The owner's figures: never one that would be refused, in any path.
    let over_limit = || {
        if facts.previous_turnover.as_ref().is_some_and(|t| t > limit) {
            Some(SwitchPlan::Refused(PREVIOUS_YEAR_OVER_LIMIT))
        } else if &facts.turnover > limit {
            Some(SwitchPlan::Refused(LIMIT_ALREADY_REACHED))
        } else {
            None
        }
    };
    if open.is_some_and(|p| p.start_date == start) {
        if facts.figures_entered
            && let Some(refused) = over_limit()
        {
            return refused;
        }
        return SwitchPlan::Unchanged;
    }
    // Art. 25a lid 5: from the start of a return period.
    if return_period_start(start, facts.quarterly) != start {
        let next = return_period_end(start, facts.quarterly)
            .succ_opt()
            .unwrap_or(start);
        return SwitchPlan::RefusedUntil(START_NOT_AT_PERIOD_START, next);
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
    if let Some(again) = previous.and_then(reentry_from)
        && start < again
    {
        return SwitchPlan::RefusedUntil(START_BEFORE_REENTRY, again);
    }
    if facts.previous_turnover.is_none() {
        return SwitchPlan::Refused(PREVIOUS_YEAR_TURNOVER_REQUIRED);
    }
    if facts.before_books_missing {
        return SwitchPlan::Refused(BEFORE_BOOKS_TURNOVER_REQUIRED);
    }
    if let Some(refused) = over_limit() {
        return refused;
    }
    match open {
        Some(_) if facts.exempt_in_open.is_some_and(|(first, _)| start > first) => {
            SwitchPlan::Refused(START_AFTER_EXEMPT_DOCUMENT)
        }
        Some(_) => SwitchPlan::MoveStart(start),
        None => SwitchPlan::Open(start),
    }
}

/// The first day the exemption may start again after a period that ended
/// on `end`: 1 January of the second year after (art. 25a lid 7 and 9).
/// Which year counts when the end is 31 December (the stop takes effect on
/// 1 January) is to be checked with the accountant (D10); here the year of
/// the last day under the exemption counts.
pub fn reentry_from(end: NaiveDate) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(end.year() + 2, 1, 1)
}

/// The first day of the VAT return period (month or quarter) that
/// contains `date`.
pub fn return_period_start(date: NaiveDate, quarterly: bool) -> NaiveDate {
    crate::tenant::vat_return::period::period_start_of(date, quarterly)
}

/// The last day of the VAT return period (month or quarter) that contains
/// `date`. The period type is the company's current one: Obvia keeps no
/// history of it (D10).
pub fn return_period_end(date: NaiveDate, quarterly: bool) -> NaiveDate {
    use crate::tenant::vat_return::period::{period_end, period_start_of};
    period_end(period_start_of(date, quarterly), quarterly).unwrap_or(date)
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
    /// Refused for another reason, with its message: an intra-community
    /// line (K), or the year's turnover before the books is not known.
    Refused(&'static str),
}

/// The VAT categories a line may have under the exemption: exempt (E), and
/// the supplies that keep their own treatment: reverse charge (AE) and
/// export (G). Not intra-community (K): a supplier under the exemption has
/// no intra-community exemption (directive 2006/112 art. 139(1), second
/// subparagraph); the supply falls under the KOR exemption (E). Domestic
/// AE under the KOR is to be confirmed by the accountant (D10).
pub const CATEGORIES_UNDER_EXEMPTION: [&str; 3] = ["E", "AE", "G"];

/// Whether a sales line counts towards the limit, by its VAT category
/// (Wet OB art. 25 lid 1): every supply taxable in the company's country
/// counts, also at 0 % (intra-community K, export G) and exempt (E: the
/// exempt property, financial and insurance supplies count too). Left out:
/// supplies outside the scope of VAT (O), and reverse charge (AE) to a
/// customer abroad, whose place of supply is there. AE to a domestic
/// customer (e.g. subcontracted construction) is taxed at home and counts.
/// The sale of business assets and the exemptions that do not count
/// cannot be told apart from the category yet (D10). [`turnover_on`] and
/// [`counted_net`] apply the same rule in SQL.
pub fn counts_towards_limit(category: &str, domestic_customer: bool) -> bool {
    match category {
        "O" => false,
        "AE" => domestic_customer,
        _ => true,
    }
}

/// The facts of a sales document for [`check`].
pub struct DocumentFacts<'a> {
    pub date: NaiveDate,
    pub language: &'a str,
    pub credit_note: bool,
    /// The VAT categories of its lines.
    pub categories: &'a [String],
    pub total_vat: &'a BigDecimal,
    /// The net of its lines that count towards the limit
    /// ([`counts_towards_limit`]).
    pub counted: &'a BigDecimal,
    /// The year's turnover before this document.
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
    if facts.categories.iter().any(|c| c == "K") {
        return Check::Refused(INTRA_COMMUNITY_UNDER_EXEMPTION);
    }
    if !facts.total_vat.is_zero()
        || facts
            .categories
            .iter()
            .any(|c| !CATEGORIES_UNDER_EXEMPTION.contains(&c.as_str()))
    {
        return Check::VatOnDocument;
    }
    if !facts.credit_note && facts.turnover_before + facts.counted > scheme.value.limit() {
        return Check::LimitCrossed;
    }
    Check::Exempt(scheme.value.mention_in(facts.language))
}

/// Whether the company is under the exemption on `on`: its pack has the
/// scheme and the setting applies.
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

/// Whether the exemption covers the whole period from `start` to `end`:
/// then the company files no VAT return and no ICP listing for it (art.
/// 25a lid 1, art. 37a lid 1). A period in which the exemption starts or
/// ends is filed: the supplies after the end carry VAT. Incidental returns
/// under the KOR are to be checked with the accountant (D10).
pub async fn covers_period(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<bool> {
    if pack.small_business_exemption(start).is_none() {
        return Ok(false);
    }
    Ok(setting_on(conn).await?.covers_whole(start, end))
}

/// A VAT return is refused under the exemption.
pub const NO_VAT_RETURN: &str =
    "Kisvállalkozói mentesség (KOR) alatt nincs áfabevallás: kapcsolja ki a mentességet";

/// The draft sales document `id` at finalize, for the company's `pack`:
/// its lines' VAT categories, the net of the lines that count, the setting
/// and the year's turnover before it, then [`check`]. A credit note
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
    // The customer's country as the final invoice will copy it: the same
    // rule as `turnover_on` reads from that copy (DOMESTIC).
    let (domestic, credited): (bool, Option<(NaiveDate, bool)>) = {
        let row: (bool, Option<NaiveDate>, Option<bool>) = sqlx::query_as(concat!(
            "SELECT ",
            domestic_sql!("a.country_code"),
            ", o.invoice_date, o.seller ? 'small_business_exemption'
             FROM invoices i
             JOIN customers c ON c.id = i.customer_id
             LEFT JOIN address a ON a.id = c.billing_address
             LEFT JOIN invoices o ON o.id = i.credited_invoice_id
             WHERE i.id = $1"
        ))
        .bind(id)
        .bind(pack.country())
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
    let year = year_of(totals.date);
    let mut turnover_before = turnover_on(&mut *conn, year, pack.country(), Some(id)).await?;
    let books = books_on(&mut *conn).await?;
    if !books.cover(year) {
        match books.entered(year, BEFORE_BOOKS) {
            Some(before) => turnover_before += before,
            None => return Ok(Check::Refused(BEFORE_BOOKS_TURNOVER_REQUIRED)),
        }
    }
    let counted = counted_net(&mut *conn, id, domestic).await?;
    Ok(check(
        Some(scheme),
        &setting,
        &DocumentFacts {
            date: totals.date,
            language: totals.language,
            credit_note: totals.credit_note,
            categories: &categories,
            total_vat: totals.total_vat,
            counted: &counted,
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
    "Az év forgalma már meghaladja a kisvállalkozói mentesség határát";
pub const PREVIOUS_YEAR_TURNOVER_REQUIRED: &str =
    "Az Obviában nincs meg az előző naptári év teljes könyvelése: adja meg az előző év forgalmát";
pub const PREVIOUS_YEAR_TURNOVER_INVALID: &str =
    "Az előző év forgalma egy nem negatív összeg legyen, legfeljebb két tizedessel, pl. 18250.00";
pub const PREVIOUS_YEAR_OVER_LIMIT: &str =
    "Az előző naptári év forgalma meghaladja a kisvállalkozói mentesség határát";
pub const INTRA_COMMUNITY_UNDER_EXEMPTION: &str = "Kisvállalkozói mentesség (KOR) alatt nincs Közösségen belüli mentes értékesítés (K): az értékesítés a KOR mentessége alá esik, a sor E kategóriával készüljön (2006/112/EK irányelv 139. cikk (1) bek.)";
pub const BEFORE_BOOKS_TURNOVER_REQUIRED: &str = "Az Obvia könyvelése január 1. után kezdődik: adja meg az év forgalmát a könyvelés kezdete előttről a mentesség beállításainál";
pub const BEFORE_BOOKS_TURNOVER_INVALID: &str =
    "A könyvelés előtti forgalom egy nem negatív összeg legyen, legfeljebb két tizedessel";
pub const START_NOT_AT_PERIOD_START: &str =
    "A mentesség csak egy áfabevallási időszak első napján kezdődhet; a következő: {0}";
pub const START_BEFORE_REENTRY: &str =
    "A mentesség a legutóbbi vége után legkorábban ekkor kezdődhet újra: {0}";
pub const END_NOT_AT_PERIOD_END: &str = "Önkéntes kilépés csak egy áfabevallási időszak utolsó napjával lehetséges (a következő időszak első napjától hatályos); ha a határ átlépése miatt lép ki, jelölje be";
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

/// Gathers the [`SwitchFacts`], applies the [`plan`] and saves it, with
/// the owner's figure for the previous year when it was needed (`sub`
/// entered it). `pack` gives the limit; the periods are locked while
/// deciding.
pub async fn switch(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    switch: &Switch,
    today: NaiveDate,
    sub: uuid::Uuid,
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
    let quarterly: bool = sqlx::query_scalar(
        "SELECT coalesce((SELECT vat_period = 'quarter' FROM invoicing_settings ORDER BY id LIMIT 1), true)",
    )
    .fetch_one(&mut *conn)
    .await?;
    let year = year_of(start);
    let previous_year = year - 1;
    let books = books_on(&mut *conn).await?;
    // The owner's figures count only where the books do not.
    let figure = |text: &Option<String>| {
        text.as_deref()
            .and_then(|text| BigDecimal::from_str(text.trim()).ok())
            .map(|amount| amount.with_scale(2))
    };
    let entered_previous = figure(&switch.previous_year_turnover)
        .filter(|_| switch.enabled && !books.cover(previous_year));
    let entered_before =
        figure(&switch.before_books_turnover).filter(|_| switch.enabled && !books.cover(year));
    let previous_turnover = if books.cover(previous_year) {
        Some(turnover_on(&mut *conn, previous_year, pack.country(), None).await?)
    } else {
        entered_previous
            .clone()
            .or_else(|| books.entered(previous_year, WHOLE_YEAR))
    };
    let mut turnover = turnover_on(&mut *conn, year, pack.country(), None).await?;
    let mut before_books_missing = false;
    if !books.cover(year) {
        match entered_before
            .clone()
            .or_else(|| books.entered(year, BEFORE_BOOKS))
        {
            Some(before) => turnover += before,
            None => before_books_missing = true,
        }
    }
    let facts = SwitchFacts {
        today,
        limit: pack
            .small_business_exemption(start.max(today))
            .map(|s| s.value.limit()),
        turnover,
        before_books_missing,
        figures_entered: entered_previous.is_some() || entered_before.is_some(),
        previous_turnover,
        quarterly,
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
        SwitchPlan::Unchanged | SwitchPlan::Refused(_) | SwitchPlan::RefusedUntil(..) => None,
    };
    if let Some(statement) = statement {
        statement.execute(&mut *conn).await?;
    }
    // The owner's figures where the books do not hold the turnover, once
    // the plan took them: kept with who entered them (append-only). A
    // refused plan stores nothing.
    if !matches!(plan, SwitchPlan::Refused(_) | SwitchPlan::RefusedUntil(..)) {
        for (figure_year, part, amount) in [
            (previous_year, WHOLE_YEAR, entered_previous),
            (year, BEFORE_BOOKS, entered_before),
        ] {
            let Some(amount) = amount else { continue };
            if books.entered(figure_year, part) == Some(amount.clone()) {
                continue;
            }
            sqlx::query(
                "INSERT INTO small_business_prior_turnover (year, part, amount, entered_by_id)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(figure_year)
            .bind(part)
            .bind(amount)
            .bind(sub)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(plan)
}

/// What the books in Obvia cover, for the turnover of a past year.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Books {
    /// The first day the books in Obvia are complete: the start of the
    /// first fiscal year, or the opening balance from earlier software
    /// when that is later. `None`: no fiscal year yet.
    pub from: Option<NaiveDate>,
    /// The owner's last figure per year and part the books do not cover,
    /// oldest year first.
    pub entered: Vec<EnteredTurnover>,
}

/// The part of a year an owner's figure is for: the whole calendar year.
pub const WHOLE_YEAR: &str = "year";
/// The part of a year before the books start (1 January to the day before).
pub const BEFORE_BOOKS: &str = "before_books";

/// A turnover the owner entered for a calendar year, or for its part
/// before the books.
#[derive(Clone, Debug, PartialEq, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EnteredTurnover {
    pub year: i32,
    /// "year" (the whole year) or "before_books".
    pub part: String,
    /// A decimal with two places, e.g. "18250.00".
    pub amount: String,
    pub entered_at: chrono::DateTime<chrono::Utc>,
}

impl Books {
    /// Whether the books cover the whole calendar year `year`.
    pub fn cover(&self, year: i32) -> bool {
        self.from
            .zip(NaiveDate::from_ymd_opt(year, 1, 1))
            .is_some_and(|(from, first)| from <= first)
    }

    /// The owner's last figure for `part` of `year`.
    pub fn entered(&self, year: i32, part: &str) -> Option<BigDecimal> {
        self.entered
            .iter()
            .find(|e| e.year == year && e.part == part)
            .and_then(|e| BigDecimal::from_str(&e.amount).ok())
    }
}

/// The [`Books`] of the company.
pub async fn books_on(conn: &mut PgConnection) -> RepositoryResult<Books> {
    let from: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT CASE WHEN min(f.start_date) IS NULL THEN NULL ELSE greatest(min(f.start_date),
                (SELECT max(e.entry_date) FROM accounting_entries e
                 WHERE e.status = 'posted' AND e.kind = 'opening_balance')) END
         FROM accounting_fiscal_years f",
    )
    .fetch_one(&mut *conn)
    .await?;
    let entered = sqlx::query_as::<_, EnteredTurnover>(
        "SELECT DISTINCT ON (year, part) year, part, amount::text AS amount, entered_at
         FROM small_business_prior_turnover
         ORDER BY year, part, entered_at DESC, id DESC",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(Books { from, entered })
}

/// The turnover of a calendar year in the books: the net of the lines of
/// the final invoices minus those of the final credit notes that count
/// towards the limit ([`counts_towards_limit`]; domestic by
/// [`domestic_sql!`] on the customer copied onto the invoice), leaving out
/// the document `except`. Sales booked as plain journal entries, without
/// an invoice, are not counted (D10). The category is the line's tax as it
/// is now: lines keep no copy of it (D10).
pub async fn turnover_on(
    conn: &mut PgConnection,
    year: i32,
    country: &str,
    except: Option<uuid::Uuid>,
) -> RepositoryResult<BigDecimal> {
    let sum: Option<BigDecimal> = sqlx::query_scalar(concat!(
        "SELECT sum(CASE WHEN i.kind = 'credit_note' THEN -l.net ELSE l.net END)
         FROM invoices i
         JOIN invoice_lines l ON l.invoice_id = i.id
         JOIN taxes t ON t.id = l.tax_id
         WHERE i.status = 'final' AND extract(year FROM i.invoice_date) = $1
           AND ($3::uuid IS NULL OR i.id <> $3)
           AND t.tax_category <> 'O'
           AND (t.tax_category <> 'AE' OR ",
        domestic_sql!("i.customer #>> '{address_parts,country_code}'"),
        ")"
    ))
    .bind(year)
    .bind(country)
    .bind(except)
    .fetch_one(&mut *conn)
    .await?;
    Ok(sum.unwrap_or_default().with_scale(2))
}

/// The net of the lines of the document `id` that count towards the limit
/// ([`counts_towards_limit`]).
pub async fn counted_net(
    conn: &mut PgConnection,
    id: uuid::Uuid,
    domestic_customer: bool,
) -> RepositoryResult<BigDecimal> {
    let sum: Option<BigDecimal> = sqlx::query_scalar(
        "SELECT sum(l.net) FROM invoice_lines l JOIN taxes t ON t.id = l.tax_id
         WHERE l.invoice_id = $1 AND t.tax_category <> 'O'
           AND (t.tax_category <> 'AE' OR $2)",
    )
    .bind(id)
    .bind(domestic_customer)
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
    /// The turnover reached the limit: nothing more fits under it.
    pub limit_reached: bool,
    /// What the books cover, and the owner's figures for the years they
    /// do not: the screen asks for the previous year's turnover when the
    /// books do not cover it.
    pub books: Books,
}

pub fn status(
    scheme: Option<&Dated<SmallBusinessExemption>>,
    setting: Setting,
    year: i32,
    turnover: BigDecimal,
    books: Books,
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
        books,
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

    fn start_on(start: &str) -> Switch {
        Switch {
            enabled: true,
            start_date: Some(date(start)),
            ..Switch::default()
        }
    }

    #[test]
    fn the_exemption_follows_the_setting_and_the_rules() {
        let exempt = vec!["E".to_string()];
        let taxed = vec!["S".to_string()];
        let zero = d("0");
        let facts = |categories, vat, counted, before, credit_note, when| DocumentFacts {
            date: date(when),
            language: "nl",
            credit_note,
            categories,
            total_vat: vat,
            counted,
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
        // No intra-community exemption under the KOR (art. 139(1)).
        let intra = vec!["E".to_string(), "K".to_string()];
        let f = facts(&intra, &zero, &hundred, &zero, false, "2027-03-01");
        assert_eq!(
            check_with(&on(), &f),
            Check::Refused(INTRA_COMMUNITY_UNDER_EXEMPTION)
        );
        let kept = vec!["E".to_string(), "AE".to_string(), "G".to_string()];
        let f = facts(&kept, &zero, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::Exempt("KOR".into()));
        // The invoice that crosses the limit is refused; a credit note is not.
        let f = facts(&exempt, &zero, &hundred, &more, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::LimitCrossed);
        let f = facts(&exempt, &zero, &hundred, &more, true, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::Exempt("KOR".into()));
    }

    #[test]
    fn the_limit_counts_every_supply_taxed_at_home() {
        // Art. 25 lid 1: per line by category, not by the customer's
        // country. 0 % intra-community (K), export (G) and exempt (E)
        // count, domestic reverse charge counts; reverse charge abroad
        // and outside the scope (O) do not.
        for category in ["S", "Z", "E", "K", "G"] {
            assert!(counts_towards_limit(category, false), "{category}");
            assert!(counts_towards_limit(category, true), "{category}");
        }
        assert!(counts_towards_limit("AE", true));
        assert!(!counts_towards_limit("AE", false));
        assert!(!counts_towards_limit("O", true));
        assert!(!counts_towards_limit("O", false));
    }

    #[test]
    fn the_limit_is_not_more_than() {
        // "Niet meer dan" the limit: 20,000.00 fits, a cent more does not.
        let s = scheme();
        let zero = d("0");
        let categories = vec!["E".to_string()];
        let at = |total: &str| {
            let counted = d(total);
            check(
                Some(&s),
                &on(),
                &DocumentFacts {
                    date: date("2027-03-01"),
                    language: "nl",
                    credit_note: false,
                    categories: &categories,
                    total_vat: &zero,
                    counted: &counted,
                    turnover_before: &zero,
                },
            )
        };
        assert_eq!(at("19999.99"), Check::Exempt("KOR".into()));
        assert_eq!(at("20000.00"), Check::Exempt("KOR".into()));
        assert_eq!(at("20000.01"), Check::LimitCrossed);
        let switch = Switch {
            enabled: true,
            start_date: Some(date("2027-07-01")),
            ..Switch::default()
        };
        let facts = |turnover: &str, previous: &str| SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            turnover: d(turnover),
            previous_turnover: Some(d(previous)),
            ..SwitchFacts::default()
        };
        let open = SwitchPlan::Open(date("2027-07-01"));
        assert_eq!(plan(&switch, &facts("19999.99", "0")), open);
        assert_eq!(plan(&switch, &facts("20000.00", "0")), open);
        assert_eq!(
            plan(&switch, &facts("20000.01", "0")),
            SwitchPlan::Refused(LIMIT_ALREADY_REACHED)
        );
        assert_eq!(plan(&switch, &facts("0", "19999.99")), open);
        assert_eq!(plan(&switch, &facts("0", "20000.00")), open);
        assert_eq!(
            plan(&switch, &facts("0", "20000.01")),
            SwitchPlan::Refused(PREVIOUS_YEAR_OVER_LIMIT)
        );
    }

    #[test]
    fn the_previous_year_comes_from_the_books_or_the_owner() {
        let switch = Switch {
            enabled: true,
            start_date: Some(date("2027-07-01")),
            ..Switch::default()
        };
        // Never taken as 0: without books or a figure, the switch asks.
        let unknown = SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            ..SwitchFacts::default()
        };
        assert_eq!(
            plan(&switch, &unknown),
            SwitchPlan::Refused(PREVIOUS_YEAR_TURNOVER_REQUIRED)
        );
        // The books cover a year only from its first day.
        let at = |from: &str| Books {
            from: Some(date(from)),
            entered: vec![EnteredTurnover {
                year: 2026,
                part: WHOLE_YEAR.into(),
                amount: "1500.00".into(),
                entered_at: chrono::Utc::now(),
            }],
        };
        assert!(at("2026-01-01").cover(2026));
        assert!(at("2025-07-01").cover(2026));
        assert!(!at("2026-01-02").cover(2026));
        assert!(!Books::default().cover(2026));
        assert_eq!(
            at("2026-12-01").entered(2026, WHOLE_YEAR),
            Some(d("1500.00"))
        );
        assert_eq!(at("2026-12-01").entered(2026, BEFORE_BOOKS), None);
        assert_eq!(at("2026-12-01").entered(2025, WHOLE_YEAR), None);
    }

    #[test]
    fn the_scheme_starts_again_in_the_second_year() {
        let ended = |end: &str| SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            previous_turnover: Some(d("0")),
            setting: Setting::of(vec![Period {
                start_date: date("2025-01-01"),
                end_date: Some(date(end)),
            }]),
            ..SwitchFacts::default()
        };
        let on_from = |start: &str| Switch {
            enabled: true,
            start_date: Some(date(start)),
            ..Switch::default()
        };
        let facts = ended("2027-03-31");
        assert_eq!(
            plan(&on_from("2028-10-01"), &facts),
            SwitchPlan::RefusedUntil(START_BEFORE_REENTRY, date("2029-01-01"))
        );
        assert_eq!(
            plan(&on_from("2029-01-01"), &facts),
            SwitchPlan::Open(date("2029-01-01"))
        );
        // An end on 31 December: the year of that day counts (D10).
        assert_eq!(reentry_from(date("2026-12-31")), Some(date("2028-01-01")));
    }

    #[test]
    fn a_voluntary_end_falls_on_the_end_of_a_return_period() {
        let off = |end: Option<&str>, limit_crossed| Switch {
            enabled: false,
            end_date: end.map(date),
            limit_crossed,
            ..Switch::default()
        };
        let facts = |quarterly| SwitchFacts {
            today: date("2027-05-10"),
            setting: Setting::open_from(date("2027-01-01")),
            quarterly,
            ..SwitchFacts::default()
        };
        // Default: the end of the period of today (or of yesterday).
        assert_eq!(
            plan(&off(None, false), &facts(true)),
            SwitchPlan::Close(date("2027-06-30"))
        );
        assert_eq!(
            plan(&off(None, false), &facts(false)),
            SwitchPlan::Close(date("2027-05-31"))
        );
        // Never backdated: on the first day of a period, its end.
        let july = SwitchFacts {
            today: date("2027-07-01"),
            ..facts(true)
        };
        assert_eq!(
            plan(&off(None, false), &july),
            SwitchPlan::Close(date("2027-09-30"))
        );
        // Not in the middle of a period, unless the limit is crossed.
        assert_eq!(
            plan(&off(Some("2027-09-15"), false), &facts(true)),
            SwitchPlan::Refused(END_NOT_AT_PERIOD_END)
        );
        assert_eq!(
            plan(&off(Some("2027-05-31"), false), &facts(true)),
            SwitchPlan::Refused(END_NOT_AT_PERIOD_END)
        );
        assert_eq!(
            plan(&off(Some("2027-05-31"), false), &facts(false)),
            SwitchPlan::Close(date("2027-05-31"))
        );
        assert_eq!(
            plan(&off(Some("2027-05-20"), true), &facts(true)),
            SwitchPlan::Close(date("2027-05-20"))
        );
        assert_eq!(
            plan(&off(None, true), &facts(true)),
            SwitchPlan::Close(date("2027-05-09"))
        );
    }

    #[test]
    fn only_a_period_the_scheme_covers_whole_is_not_filed() {
        let setting = Setting::of(vec![Period {
            start_date: date("2027-01-01"),
            end_date: Some(date("2027-05-20")),
        }]);
        assert!(setting.covers_whole(date("2027-01-01"), date("2027-03-31")));
        assert!(!setting.covers_whole(date("2027-04-01"), date("2027-06-30")));
        assert!(!setting.covers_whole(date("2026-10-01"), date("2026-12-31")));
        let open = Setting::open_from(date("2027-02-15"));
        assert!(!open.covers_whole(date("2027-01-01"), date("2027-03-31")));
        assert!(open.covers_whole(date("2027-04-01"), date("2027-06-30")));
    }

    #[test]
    fn the_scheme_starts_on_the_first_day_of_a_return_period() {
        let facts = |quarterly| SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            previous_turnover: Some(d("0")),
            quarterly,
            ..SwitchFacts::default()
        };
        let on_from = |start: &str| Switch {
            enabled: true,
            start_date: Some(date(start)),
            ..Switch::default()
        };
        assert_eq!(
            plan(&on_from("2027-08-01"), &facts(true)),
            SwitchPlan::RefusedUntil(START_NOT_AT_PERIOD_START, date("2027-10-01"))
        );
        assert_eq!(
            plan(&on_from("2027-07-01"), &facts(true)),
            SwitchPlan::Open(date("2027-07-01"))
        );
        assert_eq!(
            plan(&on_from("2027-08-15"), &facts(false)),
            SwitchPlan::RefusedUntil(START_NOT_AT_PERIOD_START, date("2027-09-01"))
        );
        assert_eq!(
            plan(&on_from("2027-08-01"), &facts(false)),
            SwitchPlan::Open(date("2027-08-01"))
        );
    }

    #[test]
    fn the_start_year_before_the_books_is_asked_and_counted() {
        let on_from = Switch {
            enabled: true,
            start_date: Some(date("2027-07-01")),
            ..Switch::default()
        };
        let facts = SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            previous_turnover: Some(d("0")),
            before_books_missing: true,
            ..SwitchFacts::default()
        };
        assert_eq!(
            plan(&on_from, &facts),
            SwitchPlan::Refused(BEFORE_BOOKS_TURNOVER_REQUIRED)
        );
        // The figure is in `turnover`: over the limit, refused.
        let over = SwitchFacts {
            before_books_missing: false,
            turnover: d("20000.01"),
            ..facts.clone()
        };
        assert_eq!(
            plan(&on_from, &over),
            SwitchPlan::Refused(LIMIT_ALREADY_REACHED)
        );
    }

    #[test]
    fn a_figure_is_checked_even_when_nothing_else_changes() {
        let same = Switch {
            enabled: true,
            start_date: Some(date("2027-01-01")),
            previous_year_turnover: Some("25000".into()),
            ..Switch::default()
        };
        let facts = SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            setting: Setting::open_from(date("2027-01-01")),
            previous_turnover: Some(d("25000")),
            figures_entered: true,
            ..SwitchFacts::default()
        };
        assert_eq!(
            plan(&same, &facts),
            SwitchPlan::Refused(PREVIOUS_YEAR_OVER_LIMIT)
        );
        let fine = SwitchFacts {
            previous_turnover: Some(d("15000")),
            ..facts.clone()
        };
        assert_eq!(plan(&same, &fine), SwitchPlan::Unchanged);
        // Without a figure, the same start changes nothing.
        let none = SwitchFacts {
            figures_entered: false,
            ..facts
        };
        assert_eq!(plan(&same, &none), SwitchPlan::Unchanged);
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
            ..Switch::default()
        };
        let off = |end: Option<&str>| Switch {
            enabled: false,
            end_date: end.map(date),
            // These cases end at once; the period end has its own test.
            limit_crossed: true,
            ..Switch::default()
        };
        let facts = SwitchFacts {
            today: date("2027-05-10"),
            limit: Some(d("20000")),
            turnover: d("5000"),
            previous_turnover: Some(d("3000")),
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
        // Not when the year's turnover is over the limit.
        let full = SwitchFacts {
            turnover: d("20000.01"),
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
        let below = status(Some(&s), on(), 2027, d("19999.99"), Books::default());
        assert!(!below.limit_reached);
        assert_eq!(below.remaining.as_deref(), Some("0.01"));
        assert_eq!(below.limit.as_deref(), Some("20000.00"));
        let at = status(Some(&s), on(), 2027, d("20000"), Books::default());
        assert!(at.limit_reached);
        let none = status(None, Setting::default(), 2027, d("5"), Books::default());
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

        let nl = &crate::countries::nl::Netherlands;
        let today = date("2026-12-01");
        let user = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap();
        let (tax_k, tax_ae) = (
            "00000000-0000-0000-0000-0000000000c1",
            "00000000-0000-0000-0000-0000000000ae",
        );
        sqlx::raw_sql(
            "INSERT INTO taxes (id, rate, description, country_code, tax_category, supply_kind, created_by_id) VALUES
              ('00000000-0000-0000-0000-0000000000c1', 0, 'ICL', 'NL', 'K', 'goods', '00000000-0000-0000-0000-000000000001'),
              ('00000000-0000-0000-0000-0000000000ae', 0, 'Verlegd', 'NL', 'AE', 'services', '00000000-0000-0000-0000-000000000001');
             INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id)
             VALUES ('00000000-0000-0000-0000-0000000ad002', 'FR', '75001', 'Paris', 'Rue de Rivoli', '1', '00000000-0000-0000-0000-000000000001');
             UPDATE customers SET billing_address = '00000000-0000-0000-0000-0000000ad002'
             WHERE id = '00000000-0000-0000-0000-0000000c0002';",
        )
        .execute(&pool)
        .await
        .unwrap();

        // Books that start after 1 January (here 1 March 2027, nothing
        // booked yet): the owner gives the turnover before them, stored and
        // added; never one over the limit (rolled back).
        let before = sales_draft(&pool, 950, 1, "2027-05-01", tax_e, "1000.00").await;
        let over = sales_draft(&pool, 951, 1, "2027-05-01", tax_e, "1000.01").await;
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(
            "DELETE FROM accounting_fiscal_years WHERE name = '2026';
             UPDATE accounting_fiscal_years SET start_date = '2027-03-01' WHERE name = '2027';",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        let in_2027 = |before: Option<&str>| Switch {
            enabled: true,
            start_date: Some(date("2027-04-01")),
            previous_year_turnover: Some("0".into()),
            before_books_turnover: before.map(str::to_string),
            ..Switch::default()
        };
        assert_eq!(
            switch(&mut tx, nl, &in_2027(None), today, user)
                .await
                .unwrap(),
            SwitchPlan::Refused(BEFORE_BOOKS_TURNOVER_REQUIRED)
        );
        assert_eq!(
            switch(&mut tx, nl, &in_2027(Some("20000.01")), today, user)
                .await
                .unwrap(),
            SwitchPlan::Refused(LIMIT_ALREADY_REACHED)
        );
        assert!(books_on(&mut tx).await.unwrap().entered.is_empty());
        assert_eq!(
            switch(&mut tx, nl, &in_2027(Some("19000")), today, user)
                .await
                .unwrap(),
            SwitchPlan::Open(date("2027-04-01"))
        );
        let books = books_on(&mut tx).await.unwrap();
        assert_eq!(books.from, Some(date("2027-03-01")));
        assert_eq!(books.entered(2027, BEFORE_BOOKS), Some(d("19000.00")));
        assert_eq!(books.entered(2026, WHOLE_YEAR), Some(d("0.00")));
        let at_may = |vat| DocumentTotals {
            date: date("2027-05-01"),
            language: "nl",
            credit_note: false,
            total_vat: vat,
        };
        let zero = d("0");
        assert!(matches!(
            check_document(&mut tx, nl, before, at_may(&zero))
                .await
                .unwrap(),
            Check::Exempt(_)
        ));
        assert_eq!(
            check_document(&mut tx, nl, over, at_may(&zero))
                .await
                .unwrap(),
            Check::LimitCrossed
        );
        // The same start with a figure over the limit: refused, not stored.
        let same = in_2027(Some("21000"));
        assert_eq!(
            switch(&mut tx, nl, &same, today, user).await.unwrap(),
            SwitchPlan::Refused(LIMIT_ALREADY_REACHED)
        );
        assert_eq!(
            books_on(&mut tx).await.unwrap().entered(2027, BEFORE_BOOKS),
            Some(d("19000.00"))
        );
        tx.rollback().await.unwrap();

        // An intra-community supply of November 2026 (before the KOR): K
        // counts towards the limit, also at 0 %.
        let goods_2026 = sales_draft(&pool, 908, 2, "2026-11-20", tax_k, "50.00").await;
        assert_eq!(
            finalize_sale(&pool, goods_2026).await.unwrap(),
            FinalizeOutcome::Finalized
        );
        assert_eq!(
            turnover_on(&mut conn, 2026, "NL", None).await.unwrap(),
            d("50.00")
        );

        // Off until switched on; on needs a start date.
        assert_eq!(setting_on(&mut conn).await.unwrap(), Setting::default());
        let mut tx = pool.begin().await.unwrap();
        let no_start = Switch {
            enabled: true,
            ..Switch::default()
        };
        assert_eq!(
            switch(&mut tx, nl, &no_start, today, user).await.unwrap(),
            SwitchPlan::Refused(START_DATE_REQUIRED)
        );
        // The books start on 1 January 2026: for a start in 2026 the owner
        // gives the turnover of 2025; it is never taken as 0.
        let in_2026 = |figure: Option<&str>| Switch {
            enabled: true,
            start_date: Some(date("2026-10-01")),
            previous_year_turnover: figure.map(str::to_string),
            ..Switch::default()
        };
        assert_eq!(
            switch(&mut tx, nl, &in_2026(None), today, user)
                .await
                .unwrap(),
            SwitchPlan::Refused(PREVIOUS_YEAR_TURNOVER_REQUIRED)
        );
        assert_eq!(
            switch(&mut tx, nl, &in_2026(Some("20000.01")), today, user)
                .await
                .unwrap(),
            SwitchPlan::Refused(PREVIOUS_YEAR_OVER_LIMIT)
        );
        assert!(books_on(&mut tx).await.unwrap().entered.is_empty());
        assert_eq!(
            switch(&mut tx, nl, &in_2026(Some("1000")), today, user)
                .await
                .unwrap(),
            SwitchPlan::Open(date("2026-10-01"))
        );
        let books = books_on(&mut tx).await.unwrap();
        assert_eq!(books.from, Some(date("2026-01-01")));
        assert_eq!(books.entered.len(), 1);
        assert_eq!(
            (
                books.entered[0].year,
                books.entered[0].part.as_str(),
                books.entered[0].amount.as_str()
            ),
            (2025, WHOLE_YEAR, "1000.00")
        );
        // 2026 is in the books: a start in 2027 takes their turnover.
        assert_eq!(
            switch(&mut tx, nl, &start_on("2027-01-01"), today, user)
                .await
                .unwrap(),
            SwitchPlan::MoveStart(date("2027-01-01"))
        );
        tx.commit().await.unwrap();
        assert_eq!(setting_on(&mut conn).await.unwrap(), on());
        // The entered figure is kept as entered.
        assert!(
            sqlx::query("UPDATE small_business_prior_turnover SET amount = 0")
                .execute(&pool)
                .await
                .is_err()
        );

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

        // Under the KOR no intra-community supply (directive art. 139(1)):
        // refused, though its net would count. Reverse charge to a
        // customer abroad
        // does not count (the same rule for the draft and the invoice copy).
        let goods = sales_draft(&pool, 904, 2, "2027-02-10", tax_k, "50.00").await;
        // (The seed company is Belgian: finalize takes its pack, so the
        // Dutch check is called directly, as in the checks below.)
        let february = DocumentTotals {
            date: date("2027-02-10"),
            language: "nl",
            credit_note: false,
            total_vat: &d("0"),
        };
        assert_eq!(
            check_document(&mut conn, nl, goods, february)
                .await
                .unwrap(),
            Check::Refused(INTRA_COMMUNITY_UNDER_EXEMPTION)
        );
        assert_eq!(
            counted_net(&mut conn, goods, false).await.unwrap(),
            d("50.00")
        );
        let service = sales_draft(&pool, 905, 2, "2027-02-11", tax_ae, "500.00").await;
        assert_eq!(
            finalize_sale(&pool, service).await.unwrap(),
            FinalizeOutcome::Finalized
        );
        assert_eq!(
            turnover_on(&mut conn, 2027, "NL", None).await.unwrap(),
            d("19900.00")
        );
        // Domestic reverse charge counts.
        let domestic = sales_draft(&pool, 906, 1, "2027-02-12", tax_ae, "1.00").await;
        assert_eq!(
            counted_net(&mut conn, domestic, true).await.unwrap(),
            d("1.00")
        );
        assert_eq!(
            counted_net(&mut conn, domestic, false).await.unwrap(),
            d("0.00")
        );

        let totals = |vat| DocumentTotals {
            date: date("2027-03-01"),
            language: "nl",
            credit_note: false,
            total_vat: vat,
        };
        let zero = d("0");
        // Up to the limit itself: "niet meer dan".
        let exempt = sales_draft(&pool, 902, 1, "2027-03-01", tax_e, "100.00").await;
        let check = check_document(&mut conn, nl, exempt, totals(&zero))
            .await
            .unwrap();
        assert!(matches!(check, Check::Exempt(m) if m.contains("kleineondernemersregeling")));
        let over = sales_draft(&pool, 907, 1, "2027-03-01", tax_e, "100.01").await;
        let check = check_document(&mut conn, nl, over, totals(&zero))
            .await
            .unwrap();
        assert_eq!(check, Check::LimitCrossed);
        let taxed = sales_draft(&pool, 903, 1, "2027-03-01", TAX_21, "100.00").await;
        let check = check_document(&mut conn, nl, taxed, totals(&zero))
            .await
            .unwrap();
        assert_eq!(check, Check::VatOnDocument);
        // The Belgian pack has no exemption.
        let be = crate::countries::pack("BE");
        let check = check_document(&mut conn, be, taxed, totals(&zero))
            .await
            .unwrap();
        assert_eq!(check, Check::NotApplicable);

        // Off in the middle of a quarter: only when the limit is crossed.
        let mut tx = pool.begin().await.unwrap();
        let off = |end: &str, limit_crossed| Switch {
            enabled: false,
            end_date: Some(date(end)),
            limit_crossed,
            ..Switch::default()
        };
        let march = date("2027-03-10");
        assert_eq!(
            switch(&mut tx, nl, &off("2027-03-15", false), march, user)
                .await
                .unwrap(),
            SwitchPlan::Refused(END_NOT_AT_PERIOD_END)
        );
        assert_eq!(
            switch(&mut tx, nl, &off("2027-03-15", true), march, user)
                .await
                .unwrap(),
            SwitchPlan::Close(date("2027-03-15"))
        );
        // Not again before 1 January 2029.
        assert_eq!(
            switch(&mut tx, nl, &start_on("2028-01-01"), march, user)
                .await
                .unwrap(),
            SwitchPlan::RefusedUntil(START_BEFORE_REENTRY, date("2029-01-01"))
        );
        tx.rollback().await.unwrap();
    }
}
