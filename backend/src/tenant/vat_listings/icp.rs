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

//! The Dutch opgaaf intracommunautaire prestaties (ICP): per customer
//! VAT number the goods, the services and the simplified ABC supplies of a
//! period, in whole euros, to type in Mijn Belastingdienst Zakelijk, and
//! checked against rubriek 3b of the VAT return of the same period. No
//! file. Rules: Wet OB 1968 art. 37a; the Belastingdienst's Toelichting
//! bij de opgaaf intracommunautaire prestaties (2024) and its Mapping ICP
//! Opgaaf 2026 (see docs/country-nl.md, ICP).

use crate::common::error::RepositoryResult;
use crate::common::i18n::Lang;
use crate::countries::eu;
use crate::tenant::sales::print::{format_date, format_number};
use crate::tenant::vat_listings::repository::intra_on;
use crate::tenant::vat_return::pack::Pack;
use crate::tenant::vat_return::period::{grid_sums, period_end};
use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

/// The report key of the ICP listing (routes and menu item).
pub const REPORT: &str = "icp";

pub const PERIOD_SHAPE: &str =
    "Az ICP-lista időszaka egy naptári hónap vagy negyedév (az első napjától az utolsó napjáig)";
pub const QUARTER_NOT_ALLOWED: &str = "Negyedéves ICP-lista nem adható be: az áruszállítások ebben vagy az előző négy negyedév egyikében meghaladták a negyedéves határt; havonta adja be";
pub const QUARTER_SPLIT: &str = "Az áruszállítások a negyedév második hónapjában lépték túl a negyedéves határt: adjon be egy listát az első két hónapról és egyet a harmadikról";
pub const TWO_MONTHS: &str = "Két hónapos ICP-lista csak akkor, ha az áruszállítások a negyedév második hónapjában lépték túl a negyedéves határt";
/// The ICP listing is refused under the Dutch KOR (art. 37a lid 1).
pub const NO_ICP: &str =
    "Kisvállalkozói mentesség (KOR) alatt nincs ICP-lista: kapcsolja ki a mentességet";
/// The company's country has no ICP listing in Obvia.
pub const NO_LISTING: &str = "A cég országára az Obviában nincs ICP-lista";
/// A row that cannot go on the form.
pub const NO_VAT_NUMBER: &str = "Nincs adószám: nem kerül a listára";
pub const NOT_EU_VAT_NUMBER: &str = "Nem másik uniós tagállam adószáma: nem kerül a listára";
/// The PDF has no rows.
pub const NO_ROWS: &str = "Ebben az időszakban nincs közösségi ügylet";

/// The period of a listing (art. 37a lid 1 and 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IcpPeriod {
    Month,
    /// The first two months of a quarter: the limit was crossed in the
    /// second month.
    TwoMonths,
    Quarter,
}

/// The period of `start`..`end`: a calendar month, a calendar quarter or
/// its first two months.
pub fn icp_period(start: NaiveDate, end: NaiveDate) -> Option<IcpPeriod> {
    if period_end(start, false) == Some(end) {
        Some(IcpPeriod::Month)
    } else if period_end(start, true) == Some(end) {
        Some(IcpPeriod::Quarter)
    } else if period_end(start, true).is_some()
        && start
            .checked_add_months(Months::new(2))
            .and_then(|d| d.pred_opt())
            == Some(end)
    {
        Some(IcpPeriod::TwoMonths)
    } else {
        None
    }
}

/// Whether the period may be filed, by the goods (L and T) per month
/// (first day of the month): a month always; a quarter only when neither
/// it nor one of the four quarters before it went over `limit`, where a
/// quarter crossed in its third month is still filed whole, one crossed in
/// its second month in two lists (two months and the third), one crossed
/// in its first month per month (art. 37a lid 3; Toelichting ICP 2024,
/// "Overschrijding van het drempelbedrag in een kwartaal").
pub fn check_period(
    period: IcpPeriod,
    start: NaiveDate,
    goods: &BTreeMap<NaiveDate, BigDecimal>,
    limit: &BigDecimal,
) -> Result<(), &'static str> {
    if period == IcpPeriod::Month {
        return Ok(());
    }
    let month = |n: u32| {
        start
            .checked_add_months(Months::new(n))
            .and_then(|m| goods.get(&m))
            .cloned()
            .unwrap_or_default()
    };
    for back in 1..=4u32 {
        let Some(q) = start.checked_sub_months(Months::new(3 * back)) else {
            continue;
        };
        let sum: BigDecimal = (0..3)
            .filter_map(|n| q.checked_add_months(Months::new(n)))
            .filter_map(|m| goods.get(&m))
            .sum();
        if &sum > limit {
            return Err(QUARTER_NOT_ALLOWED);
        }
    }
    let first = month(0);
    let two = &first + month(1);
    if &first > limit {
        return Err(QUARTER_NOT_ALLOWED);
    }
    match (period, &two > limit) {
        (IcpPeriod::Quarter, true) => Err(QUARTER_SPLIT),
        (IcpPeriod::TwoMonths, false) => Err(TWO_MONTHS),
        _ => Ok(()),
    }
}

/// The last day to file: the last day of the month after the period
/// (art. 37a lid 1).
pub fn deadline(end: NaiveDate) -> NaiveDate {
    end.with_day(1)
        .and_then(|d| d.checked_add_months(Months::new(2)))
        .and_then(|d| d.pred_opt())
        .unwrap_or(end)
}

/// An amount in whole euros, to the nearest euro (the form takes whole
/// euros and no zero: Mapping ICP Opgaaf 2026,
/// monetaryNoDecimalsNoZero10VItemType).
pub fn whole(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(0, RoundingMode::HalfUp)
}

fn text(value: &BigDecimal) -> String {
    if value.is_zero() {
        String::new()
    } else {
        value.to_plain_string()
    }
}

/// A customer VAT number on the listing, per kind in whole euros ("" for
/// none).
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct IcpRow {
    pub customer_id: Uuid,
    pub name: String,
    /// The country letters of the VAT number (EL for Greece); "" if none.
    pub country: String,
    /// The number without its country letters, as the form asks it.
    pub vat_number: String,
    /// Goods (SuppliesAmount).
    pub goods: String,
    /// Services (ServicesAmount).
    pub services: String,
    /// Simplified ABC supplies (ABCSuppliesAmount).
    pub triangular: String,
    /// Why the row cannot go on the form: `no_vat_number`, or `not_eu`
    /// (not a VAT number of another member state); it then counts in the
    /// difference. None: on the form.
    pub problem: Option<String>,
}

/// The listing of a period and its check against rubriek 3b.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct IcpView {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub period: IcpPeriod,
    /// The last day to file.
    pub deadline: NaiveDate,
    pub rows: Vec<IcpRow>,
    /// The whole-euro amounts of the rows on the form.
    pub total: String,
    /// Rubriek 3b of the same period in whole euros, as on the VAT return.
    pub return_3b: String,
    /// `total` minus `return_3b`: rounding, rows off the form, or 3b
    /// amounts booked without a sales document.
    pub difference: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IcpOutcome {
    View(IcpView),
    Refused(&'static str),
}

/// Goods (codes L and T) per month of the posted entries from `from` to
/// `to`, keyed by the first day of the month.
async fn goods_by_month(
    conn: &mut PgConnection,
    codes: &[String],
    from: NaiveDate,
    to: NaiveDate,
) -> RepositoryResult<BTreeMap<NaiveDate, BigDecimal>> {
    let rows: Vec<(NaiveDate, BigDecimal)> = sqlx::query_as(
        "SELECT date_trunc('month', e.entry_date)::date, sum(g.amount)
         FROM accounting_line_vat_grids g
         JOIN accounting_entry_lines l ON l.id = g.line_id
         JOIN accounting_entries e ON e.id = l.entry_id
         WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
           AND g.grid = ANY($3)
         GROUP BY 1",
    )
    .bind(from)
    .bind(to)
    .bind(codes)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The ICP listing of `start`..`end` for the company's `pack`. The caller
/// has checked the KOR.
pub async fn icp_on(
    conn: &mut PgConnection,
    pack: &Pack,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<IcpOutcome> {
    let form = &pack.form;
    if form.intra_listing.is_empty() {
        return Ok(IcpOutcome::Refused(NO_LISTING));
    }
    let Some(period) = icp_period(start, end) else {
        return Ok(IcpOutcome::Refused(PERIOD_SHAPE));
    };
    if let Some(limit) = form.intra_quarter_limit.as_deref() {
        let limit = BigDecimal::from_str(limit).unwrap_or_default();
        let codes: Vec<String> = form
            .intra_listing
            .iter()
            .filter(|(_, letter)| *letter == "L" || *letter == "T")
            .map(|(code, _)| code.clone())
            .collect();
        let from = start.checked_sub_months(Months::new(12)).unwrap_or(start);
        let to = start
            .checked_add_months(Months::new(2))
            .and_then(|d| d.pred_opt())
            .unwrap_or(end);
        let goods = goods_by_month(conn, &codes, from, to).await?;
        if let Err(message) = check_period(period, start, &goods, &limit) {
            return Ok(IcpOutcome::Refused(message));
        }
    }

    // One row per VAT number (customers without one apart), in the order
    // of the listing: by VAT number.
    let mut rows: Vec<IcpRow> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = BigDecimal::zero();
    for r in intra_on(conn, pack, start, end).await? {
        let key = if r.vat_number.is_empty() {
            format!("#{}", r.customer_id)
        } else {
            r.vat_number.clone()
        };
        let at = *index.entry(key).or_insert_with(|| {
            let letters: String = r.vat_number.chars().take(2).collect();
            let problem = if r.vat_number.len() < 3 {
                Some("no_vat_number")
            } else if letters == pack.country || !eu::is_eu_vat_prefix(&letters, end) {
                Some("not_eu")
            } else {
                None
            };
            let (country, number) = if r.vat_number.len() < 3 {
                (String::new(), r.vat_number.clone())
            } else {
                (letters, r.vat_number[2..].to_string())
            };
            rows.push(IcpRow {
                customer_id: r.customer_id,
                name: r.name.clone(),
                country,
                vat_number: number,
                goods: String::new(),
                services: String::new(),
                triangular: String::new(),
                problem: problem.map(str::to_string),
            });
            rows.len() - 1
        });
        let amount = whole(&BigDecimal::from_str(&r.amount).unwrap_or_default());
        let row = &mut rows[at];
        let cell = match r.code.as_str() {
            "L" => &mut row.goods,
            "T" => &mut row.triangular,
            _ => &mut row.services,
        };
        *cell = text(&amount);
        if row.problem.is_none() {
            total += &amount;
        }
    }

    let sums = grid_sums(conn, start, end).await?;
    let return_3b: BigDecimal = sums
        .iter()
        .filter(|(code, _)| form.intra_listing.contains_key(*code))
        .map(|(_, amount)| amount)
        .sum();
    let return_3b = whole(&return_3b);
    Ok(IcpOutcome::View(IcpView {
        period_start: start,
        period_end: end,
        period,
        deadline: deadline(end),
        rows,
        difference: (&total - &return_3b).to_plain_string(),
        total: total.to_plain_string(),
        return_3b: return_3b.to_plain_string(),
    }))
}

/// A line of the PDF.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintIcpRow {
    pub country: String,
    pub vat_number: String,
    pub name: String,
    pub goods: String,
    pub services: String,
    pub triangular: String,
    /// The problem as a catalog key (the template translates it), "" for
    /// none.
    pub problem: String,
}

/// What the PDF shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintIcp {
    pub company: String,
    pub vat_number: String,
    pub period: String,
    pub deadline: String,
    pub rows: Vec<PrintIcpRow>,
    pub total: String,
    pub return_3b: String,
    pub difference: String,
}

fn number(text: &str, lang: Lang) -> String {
    if text.is_empty() {
        return String::new();
    }
    format_number(&BigDecimal::from_str(text).unwrap_or_default(), 0, lang)
}

/// The PDF of a listing, amounts in whole euros in the language's format.
pub fn print_icp(view: &IcpView, company: &str, vat_number: &str, lang: Lang) -> PrintIcp {
    PrintIcp {
        company: company.to_string(),
        vat_number: vat_number.to_string(),
        period: format!(
            "{} - {}",
            format_date(view.period_start, lang),
            format_date(view.period_end, lang)
        ),
        deadline: format_date(view.deadline, lang),
        rows: view
            .rows
            .iter()
            .map(|r| PrintIcpRow {
                country: r.country.clone(),
                vat_number: r.vat_number.clone(),
                name: r.name.clone(),
                goods: number(&r.goods, lang),
                services: number(&r.services, lang),
                triangular: number(&r.triangular, lang),
                problem: match r.problem.as_deref() {
                    Some("no_vat_number") => NO_VAT_NUMBER.to_string(),
                    Some(_) => NOT_EU_VAT_NUMBER.to_string(),
                    None => String::new(),
                },
            })
            .collect(),
        total: number(&view.total, lang),
        return_3b: number(&view.return_3b, lang),
        difference: format_number(
            &BigDecimal::from_str(&view.difference).unwrap_or_default(),
            0,
            lang,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn goods(pairs: &[(&str, i64)]) -> BTreeMap<NaiveDate, BigDecimal> {
        pairs
            .iter()
            .map(|(m, v)| (d(m), BigDecimal::from(*v)))
            .collect()
    }

    #[test]
    fn periods() {
        assert_eq!(
            icp_period(d("2027-02-01"), d("2027-02-28")),
            Some(IcpPeriod::Month)
        );
        assert_eq!(
            icp_period(d("2027-04-01"), d("2027-06-30")),
            Some(IcpPeriod::Quarter)
        );
        assert_eq!(
            icp_period(d("2027-04-01"), d("2027-05-31")),
            Some(IcpPeriod::TwoMonths)
        );
        assert_eq!(icp_period(d("2027-05-01"), d("2027-06-30")), None);
        assert_eq!(icp_period(d("2027-01-01"), d("2027-12-31")), None);
        assert_eq!(icp_period(d("2027-01-02"), d("2027-01-31")), None);
    }

    #[test]
    fn quarter_by_the_limit() {
        let limit = BigDecimal::from(50_000);
        let q2 = d("2027-04-01");
        let check = |p, g: &[(&str, i64)]| check_period(p, q2, &goods(g), &limit);
        // Under the limit, also exactly on it.
        assert_eq!(check(IcpPeriod::Quarter, &[("2027-04-01", 50_000)]), Ok(()));
        // Crossed in the third month: the whole quarter, still.
        assert_eq!(
            check(
                IcpPeriod::Quarter,
                &[("2027-04-01", 20_000), ("2027-06-01", 40_000)]
            ),
            Ok(())
        );
        // Crossed in the second month: two lists.
        let second = [("2027-04-01", 30_000), ("2027-05-01", 30_000)];
        assert_eq!(check(IcpPeriod::Quarter, &second), Err(QUARTER_SPLIT));
        assert_eq!(check(IcpPeriod::TwoMonths, &second), Ok(()));
        assert_eq!(
            check(IcpPeriod::TwoMonths, &[("2027-04-01", 1)]),
            Err(TWO_MONTHS)
        );
        // Crossed in the first month: per month.
        assert_eq!(
            check(IcpPeriod::Quarter, &[("2027-04-01", 50_001)]),
            Err(QUARTER_NOT_ALLOWED)
        );
        // One of the four quarters before: per month; the fifth back does
        // not count.
        assert_eq!(
            check(
                IcpPeriod::Quarter,
                &[("2026-04-01", 30_000), ("2026-06-01", 30_000)]
            ),
            Err(QUARTER_NOT_ALLOWED)
        );
        assert_eq!(
            check(
                IcpPeriod::Quarter,
                &[("2026-01-01", 30_000), ("2026-03-01", 30_000)]
            ),
            Ok(())
        );
        // A month is always allowed.
        assert_eq!(
            check_period(
                IcpPeriod::Month,
                d("2027-05-01"),
                &goods(&[("2027-04-01", 99_999)]),
                &limit
            ),
            Ok(())
        );
    }

    #[test]
    fn deadline_and_whole_euros() {
        assert_eq!(deadline(d("2027-03-31")), d("2027-04-30"));
        assert_eq!(deadline(d("2027-01-31")), d("2027-02-28"));
        assert_eq!(deadline(d("2027-12-31")), d("2028-01-31"));
        assert_eq!(
            whole(&BigDecimal::from_str("10.50").unwrap()).to_string(),
            "11"
        );
        assert_eq!(
            whole(&BigDecimal::from_str("-10.49").unwrap()).to_string(),
            "-10"
        );
        assert_eq!(text(&whole(&BigDecimal::from_str("0.40").unwrap())), "");
    }
}
