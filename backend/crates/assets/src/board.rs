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

//! The depreciation board, without a database: the periods from a day to
//! the end of the depreciation, and the amount of each, for the linear,
//! degressive and degressive-then-linear methods, with the whole first
//! period or prorata temporis per day. The logic follows OCA
//! `account_asset_management` (AGPL-3.0: `_compute_depreciation_table`,
//! `_compute_year_amount`, `days_calc`), rebuilt here; the tests port
//! its board cases. The names are Odoo's (`linear`, `degressive`,
//! `degressive_then_linear`).
//!
//! A board starts on `from` (the prorata date, the day after the last
//! posted line or after the depreciation taken over) and ends on `end`;
//! the amount to spread is the residual value. Lines are dated on the last
//! day of each period (month or fiscal year).
//!
//! Linear follows Odoo's "constant periods": the residual over the
//! remaining duration (`units`, in whole periods) is the amount of a whole
//! period; the first period gets its part per day, the last line takes
//! what is left. So every whole year is exactly the base over the number
//! of years, also in a leap year.

use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, Months, NaiveDate};
use obvia_stock_valuation::engine::money;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Linear,
    Degressive,
    DegressiveThenLinear,
}

impl Method {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "linear" => Some(Self::Linear),
            "degressive" => Some(Self::Degressive),
            "degressive_then_linear" => Some(Self::DegressiveThenLinear),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prorata {
    /// The first period counts whole (from its first day).
    None,
    /// Prorata temporis per day.
    Daily,
}

impl Prorata {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "daily" => Some(Self::Daily),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Params {
    pub method: Method,
    /// 1 (monthly) or 12 (yearly lines).
    pub period_months: u32,
    /// The degressive rate per year (e.g. 0.40).
    pub factor: BigDecimal,
    pub prorata: Prorata,
    /// Month and day of the end of the fiscal year (12, 31).
    pub year_end: (u32, u32),
    /// The linear amount of a whole year, for the switch of
    /// degressive-then-linear (OCA: the base over the number of years).
    pub linear_annual: BigDecimal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The first and last day of the period.
    pub start: NaiveDate,
    pub date: NaiveDate,
    pub amount: BigDecimal,
}

fn days(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days() + 1
}

fn last_of_month(d: NaiveDate) -> NaiveDate {
    let next = d.with_day(1).unwrap() + Months::new(1);
    next.pred_opt().unwrap()
}

/// The last day of the fiscal year holding `d`.
pub fn fiscal_year_end(d: NaiveDate, year_end: (u32, u32)) -> NaiveDate {
    let (month, day) = year_end;
    let candidate = |year: i32| {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap_or_else(|| last_of_month(NaiveDate::from_ymd_opt(year, month, 1).unwrap()))
    };
    let this = candidate(d.year());
    if this >= d {
        this
    } else {
        candidate(d.year() + 1)
    }
}

/// The first day of the fiscal year holding `d`.
pub fn fiscal_year_start(d: NaiveDate, year_end: (u32, u32)) -> NaiveDate {
    let end = fiscal_year_end(d, year_end);
    (end - Months::new(12)).succ_opt().unwrap()
}

fn period_end(d: NaiveDate, period_months: u32, year_end: (u32, u32)) -> NaiveDate {
    if period_months == 1 {
        last_of_month(d)
    } else {
        fiscal_year_end(d, year_end)
    }
}

fn period_start(d: NaiveDate, period_months: u32, year_end: (u32, u32)) -> NaiveDate {
    if period_months == 1 {
        d.with_day(1).unwrap()
    } else {
        fiscal_year_start(d, year_end)
    }
}

/// The first day of depreciation: the prorata date itself, or the first
/// day of its period when the first period counts whole.
pub fn first_day(prorata_date: NaiveDate, params: &Params) -> NaiveDate {
    match params.prorata {
        Prorata::Daily => prorata_date,
        Prorata::None => period_start(prorata_date, params.period_months, params.year_end),
    }
}

/// The last day of depreciation of a duration of `number` periods.
pub fn end_date(prorata_date: NaiveDate, number: u32, params: &Params) -> NaiveDate {
    let first = first_day(prorata_date, params);
    (first + Months::new(number * params.period_months))
        .pred_opt()
        .unwrap()
}

/// The periods from `from` to `end`, cut at the period ends.
pub fn periods(from: NaiveDate, end: NaiveDate, params: &Params) -> Vec<(NaiveDate, NaiveDate)> {
    let mut out = Vec::new();
    let mut cursor = from;
    while cursor <= end {
        let stop = period_end(cursor, params.period_months, params.year_end).min(end);
        out.push((cursor, stop));
        cursor = stop.succ_opt().unwrap();
    }
    out
}

/// The weight of a period: the part of a whole period it covers (Odoo's
/// "constant periods"): a whole period weighs 1, the first and the last
/// period by their days. With prorata per day the first period starts on
/// the prorata date; without, on the first day of its period. So a whole
/// year always carries the same amount (Belgian practice: the first year
/// prorata temporis, then whole annuities, the rest in the last year).
fn weight(period: (NaiveDate, NaiveDate), params: &Params) -> BigDecimal {
    let full = days(
        period_start(period.0, params.period_months, params.year_end),
        period_end(period.0, params.period_months, params.year_end),
    );
    BigDecimal::from(days(period.0, period.1)) / BigDecimal::from(full)
}

/// The duration from `from` to `to` in whole periods (a partial period
/// by its days, see [`weight`]).
pub fn units(from: NaiveDate, to: NaiveDate, params: &Params) -> BigDecimal {
    if from > to {
        return BigDecimal::zero();
    }
    periods(from, to, params)
        .into_iter()
        .map(|p| weight(p, params))
        .sum()
}

/// The part of a fiscal year the periods cover (1: the whole year).
fn year_fraction(periods: &[(NaiveDate, NaiveDate)], params: &Params) -> BigDecimal {
    match params.prorata {
        Prorata::Daily => {
            let start = fiscal_year_start(periods[0].0, params.year_end);
            let end = fiscal_year_end(periods[0].0, params.year_end);
            let covered: i64 = periods.iter().map(|p| days(p.0, p.1)).sum();
            BigDecimal::from(covered) / BigDecimal::from(days(start, end))
        }
        Prorata::None => {
            let per_year = BigDecimal::from(12 / params.period_months as i64);
            periods
                .iter()
                .map(|p| weight(*p, params))
                .sum::<BigDecimal>()
                / per_year
        }
    }
}

/// Spreads `amount` (a year's depreciation) over its periods by weight,
/// in whole cents by the largest remainder: every line is zero or more
/// and the year keeps its amount (issue #9: 0.42 over twelve months is six
/// lines of 0.04 and six of 0.03, not eleven of 0.04 and -0.02).
fn spread(amount: &BigDecimal, periods: &[(NaiveDate, NaiveDate)], params: &Params) -> Vec<Line> {
    let weights: Vec<BigDecimal> = periods.iter().map(|p| weight(*p, params)).collect();
    let shares = obvia::common::utils::allocate_cents(amount, &weights);
    periods
        .iter()
        .zip(shares)
        .map(|(p, value)| Line {
            start: p.0,
            date: p.1,
            amount: value,
        })
        .collect()
}

/// Linear: a whole period carries `amount / units`, a partial one its part
/// of it; the last period takes the rest (never more than what is left).
fn spread_linear(
    amount: &BigDecimal,
    periods: &[(NaiveDate, NaiveDate)],
    units: &BigDecimal,
    params: &Params,
) -> Vec<Line> {
    let weights: Vec<BigDecimal> = periods.iter().map(|p| weight(*p, params)).collect();
    let units = if *units > BigDecimal::zero() {
        units.clone()
    } else {
        weights.iter().sum()
    };
    let mut left = amount.clone();
    let mut out = Vec::new();
    for (i, (p, w)) in periods.iter().zip(&weights).enumerate() {
        let value = if i + 1 == periods.len() || units.is_zero() {
            left.clone()
        } else {
            let v = money(&(amount * w / &units));
            if v > left { left.clone() } else { v }
        };
        left -= &value;
        out.push(Line {
            start: p.0,
            date: p.1,
            amount: value,
        });
    }
    out
}

/// Where the board starts within its first fiscal year, for degressive
/// depreciation: the year's amount is computed on the residual at the
/// start of that year (or of the depreciation, when it began in it), not
/// on what is left at `from`.
#[derive(Clone, Debug)]
pub struct YearStart {
    /// The residual value at the start of the year (or of depreciation).
    pub residual: BigDecimal,
    /// The depreciation of this year already posted before `from`.
    pub done: BigDecimal,
    /// The first day of depreciation in this year.
    pub first: NaiveDate,
}

impl YearStart {
    /// A board that starts on `from` with nothing posted in the year.
    pub fn fresh(from: NaiveDate, residual: &BigDecimal) -> Self {
        YearStart {
            residual: residual.clone(),
            done: BigDecimal::zero(),
            first: from,
        }
    }
}

/// The board from `from` to `end` for a residual value of `residual`;
/// `units` is the remaining duration in whole periods (linear), `year` the
/// state of the first fiscal year (degressive).
pub fn board(
    from: NaiveDate,
    end: NaiveDate,
    residual: &BigDecimal,
    units: &BigDecimal,
    year_start: &YearStart,
    params: &Params,
) -> Vec<Line> {
    if *residual <= BigDecimal::zero() || from > end {
        return Vec::new();
    }
    let all = periods(from, end, params);
    match params.method {
        Method::Linear => spread_linear(residual, &all, units, params),
        Method::Degressive | Method::DegressiveThenLinear => {
            // Per fiscal year: the year's amount on the residual at its
            // start, spread over its periods.
            let mut years: Vec<Vec<(NaiveDate, NaiveDate)>> = Vec::new();
            for p in all {
                let year = fiscal_year_end(p.0, params.year_end);
                match years.last_mut() {
                    Some(last) if fiscal_year_end(last[0].0, params.year_end) == year => {
                        last.push(p)
                    }
                    _ => years.push(vec![p]),
                }
            }
            let mut left = residual.clone();
            let mut out = Vec::new();
            let count = years.len();
            for (i, year) in years.iter().enumerate() {
                if left <= BigDecimal::zero() {
                    break;
                }
                // The first year: on its residual at the start, for the
                // whole part of the year depreciated, minus what is
                // posted already.
                let (base, fraction, done) = if i == 0 {
                    let first = year_start
                        .first
                        .max(fiscal_year_start(year[0].0, params.year_end))
                        .min(year[0].0);
                    let covered = periods(first, year[year.len() - 1].1, params);
                    (
                        year_start.residual.clone(),
                        year_fraction(&covered, params),
                        year_start.done.clone(),
                    )
                } else {
                    (
                        left.clone(),
                        year_fraction(year, params),
                        BigDecimal::zero(),
                    )
                };
                let degressive = &base * &params.factor * &fraction;
                let amount = if i + 1 == count {
                    left.clone()
                } else {
                    let candidate = match params.method {
                        Method::DegressiveThenLinear => {
                            let linear = &params.linear_annual * &fraction;
                            if linear > degressive {
                                linear
                            } else {
                                degressive
                            }
                        }
                        _ => degressive,
                    };
                    let candidate = money(&(candidate - done));
                    if candidate > left {
                        left.clone()
                    } else if candidate < BigDecimal::zero() {
                        BigDecimal::zero()
                    } else {
                        candidate
                    }
                };
                left -= &amount;
                out.extend(spread(&amount, year, params));
            }
            out
        }
    }
}

/// The part of a line's amount up to `until` (inclusive), per day.
pub fn partial(line: &Line, until: NaiveDate) -> BigDecimal {
    if until >= line.date {
        return line.amount.clone();
    }
    if until < line.start {
        return BigDecimal::zero();
    }
    money(
        &(&line.amount * BigDecimal::from(days(line.start, until))
            / BigDecimal::from(days(line.start, line.date))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn m(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    fn params(
        method: Method,
        period_months: u32,
        prorata: Prorata,
        factor: &str,
        annual: &str,
    ) -> Params {
        Params {
            method,
            period_months,
            factor: m(factor),
            prorata,
            year_end: (12, 31),
            linear_annual: m(annual),
        }
    }

    /// A new board of `n` periods.
    fn new_board(from: NaiveDate, end: NaiveDate, residual: &str, n: u32, p: &Params) -> Vec<Line> {
        let residual = m(residual);
        board(
            from,
            end,
            &residual,
            &BigDecimal::from(n),
            &YearStart::fresh(from, &residual),
            p,
        )
    }

    fn amounts(lines: &[Line]) -> Vec<BigDecimal> {
        lines.iter().map(|l| l.amount.clone()).collect()
    }

    /// OCA `test_01_nonprorata_basic`: a laptop of 1500 over 3 years,
    /// 500 a year; a car of 12000 with 2000 salvage over 5 years, 2000 a
    /// year.
    #[test]
    fn oca_nonprorata_basic() {
        let p = params(Method::Linear, 12, Prorata::None, "0", "0");
        let start = first_day(d("2026-01-01"), &p);
        let laptop = new_board(start, end_date(d("2026-01-01"), 3, &p), "1500", 3, &p);
        assert_eq!(amounts(&laptop), [m("500.00"), m("500.00"), m("500.00")]);
        assert_eq!(laptop[0].date, d("2026-12-31"));
        let car = new_board(start, end_date(d("2026-01-01"), 5, &p), "10000", 5, &p);
        assert_eq!(car.len(), 5);
        assert!(car.iter().all(|l| l.amount == m("2000.00")));
    }

    /// OCA `test_05_degressive_linear` (annual): 1000 at 40 %, 5 years, no
    /// prorata: 400, 240, then linear 200, and the rest 160.
    #[test]
    fn oca_degressive_then_linear() {
        let p = params(
            Method::DegressiveThenLinear,
            12,
            Prorata::None,
            "0.40",
            "200",
        );
        let start = first_day(d("2026-07-07"), &p);
        assert_eq!(start, d("2026-01-01"));
        let lines = new_board(start, end_date(d("2026-07-07"), 5, &p), "1000", 5, &p);
        assert_eq!(
            amounts(&lines),
            [m("400.00"), m("240.00"), m("200.00"), m("160.00")]
        );
    }

    /// Monthly, prorata per day (Odoo: constant periods): 3333 over 60
    /// months from 7 July 2019 is 55.55 a month; July 2019 has 25 of its
    /// 31 days, July 2024 the rest (6 days).
    #[test]
    fn monthly_prorata_in_constant_periods() {
        let p = params(Method::Linear, 1, Prorata::Daily, "0", "0");
        let end = end_date(d("2019-07-07"), 60, &p);
        assert_eq!(end, d("2024-07-06"));
        let lines = new_board(d("2019-07-07"), end, "3333", 60, &p);
        assert_eq!(lines.len(), 61);
        assert_eq!(lines[0].amount, m("44.80"));
        assert!(lines[1..60].iter().all(|l| l.amount == m("55.55")));
        assert_eq!(lines[60].amount, m("10.75"));
        assert_eq!(amounts(&lines).iter().sum::<BigDecimal>(), m("3333.00"));
    }

    /// Bought on 1 April, 10000 over 5 years linear, prorata per day,
    /// yearly lines: the first year 275 of its 365 days of 2000, then
    /// whole years of 2000 (also the leap year 2028), the rest (90 days)
    /// in 2031.
    #[test]
    fn a_purchase_in_the_middle_of_the_year() {
        let p = params(Method::Linear, 12, Prorata::Daily, "0", "0");
        let end = end_date(d("2026-04-01"), 5, &p);
        assert_eq!(end, d("2031-03-31"));
        let lines = new_board(d("2026-04-01"), end, "10000", 5, &p);
        assert_eq!(
            amounts(&lines),
            [
                m("1506.85"),
                m("2000.00"),
                m("2000.00"),
                m("2000.00"),
                m("2000.00"),
                m("493.15")
            ]
        );
        assert_eq!(lines[0].date, d("2026-12-31"));
        assert_eq!(lines[5].date, d("2031-03-31"));
    }

    /// Bought on 1 April 2027: the first year is not a leap year, the last
    /// (2032) is. Every whole year is still exactly 10000 / 5 = 2000; the
    /// last line takes the rest.
    #[test]
    fn whole_years_are_exact_also_with_a_leap_year_at_the_end() {
        let p = params(Method::Linear, 12, Prorata::Daily, "0", "0");
        let end = end_date(d("2027-04-01"), 5, &p);
        assert_eq!(end, d("2032-03-31"));
        let lines = new_board(d("2027-04-01"), end, "10000", 5, &p);
        assert_eq!(
            amounts(&lines),
            [
                m("1506.85"),
                m("2000.00"),
                m("2000.00"),
                m("2000.00"),
                m("2000.00"),
                m("493.15")
            ]
        );
        // Without the fixed duration the weights add up to more than 5
        // (91 of 366 days in 2032): a whole year would be 1999.18.
        assert!(units(d("2027-04-01"), end, &p) > 5);
    }

    /// An asset taken over: 10000 over 5 years from 1 January 2022, 8000
    /// depreciated up to 31 December 2025 in the earlier software. The
    /// board starts the day after, on the residual 2000 over the remaining
    /// year: one line of 2000 in 2026.
    #[test]
    fn taken_over_with_depreciation_up_to_a_date() {
        let p = params(Method::Linear, 12, Prorata::Daily, "0", "0");
        let first = first_day(d("2022-01-01"), &p);
        let end = end_date(d("2022-01-01"), 5, &p);
        let done = units(first, d("2025-12-31"), &p);
        assert_eq!(done, BigDecimal::from(4));
        let remaining = BigDecimal::from(5) - done;
        let residual = m("2000");
        let lines = board(
            d("2026-01-01"),
            end,
            &residual,
            &remaining,
            &YearStart::fresh(d("2026-01-01"), &residual),
            &p,
        );
        assert_eq!(amounts(&lines), [m("2000.00")]);
        assert_eq!(lines[0].start, d("2026-01-01"));
        assert_eq!(lines[0].date, d("2026-12-31"));
    }

    /// Degressive, computed again in the middle of a year (after a pause
    /// or a modification): the year's amount is on the residual at the
    /// start of the year (1000 at 40 % = 400), minus the 200 posted in the
    /// first half, not 40 % of what is left at the day.
    #[test]
    fn degressive_again_in_the_middle_of_the_year() {
        let p = params(Method::Degressive, 12, Prorata::None, "0.40", "200");
        let end = end_date(d("2026-01-01"), 5, &p);
        let residual = m("800");
        let lines = board(
            d("2026-07-01"),
            end,
            &residual,
            &BigDecimal::zero(),
            &YearStart {
                residual: m("1000"),
                done: m("200"),
                first: d("2026-01-01"),
            },
            &p,
        );
        assert_eq!(lines[0].amount, m("200.00"));
        assert_eq!(lines[0].date, d("2026-12-31"));
        // 2027: 40 % of 600.
        assert_eq!(lines[1].amount, m("240.00"));
    }

    #[test]
    fn degressive_prorata_and_the_last_year_takes_the_rest() {
        let p = params(Method::Degressive, 12, Prorata::Daily, "0.40", "0");
        let end = end_date(d("2019-07-01"), 5, &p);
        let lines = new_board(d("2019-07-01"), end, "1000", 5, &p);
        // 184 of 365 days at 40 %.
        assert_eq!(lines[0].amount, m("201.64"));
        assert_eq!(lines[1].amount, m("319.34"));
        assert_eq!(amounts(&lines).iter().sum::<BigDecimal>(), m("1000.00"));
    }

    /// Issue #9: 1000 at 65 % degressive over 120 months from 1 January,
    /// fiscal year ending in December. Year eight carries 0.42: twelve
    /// lines of 0.035 are six of 0.04 and six of 0.03 (not eleven of 0.04
    /// and -0.02). Every line is zero or more, each year keeps its amount,
    /// the lines sum to the base and the cumulative never passes it.
    #[test]
    fn monthly_degressive_lines_are_never_negative() {
        let p = params(Method::Degressive, 1, Prorata::None, "0.65", "0");
        let end = end_date(d("2026-01-01"), 120, &p);
        let lines = new_board(d("2026-01-01"), end, "1000", 120, &p);
        assert_eq!(lines.len(), 120);
        let year = |y: i32| -> Vec<BigDecimal> {
            lines
                .iter()
                .filter(|l| l.date.year() == y)
                .map(|l| l.amount.clone())
                .collect()
        };
        let year8 = year(2033);
        assert_eq!(year8.iter().sum::<BigDecimal>(), m("0.42"));
        assert_eq!(
            year8,
            [vec![m("0.04"); 6], vec![m("0.03"); 6]].concat(),
            "{year8:?}"
        );
        for (y, total) in [
            (2026, "650.00"),
            (2027, "227.50"),
            (2034, "0.14"),
            (2035, "0.08"),
        ] {
            assert_eq!(year(y).iter().sum::<BigDecimal>(), m(total), "{y}");
        }
        let mut cumulative = BigDecimal::zero();
        for line in &lines {
            assert!(line.amount >= BigDecimal::zero(), "{line:?}");
            cumulative += &line.amount;
            assert!(cumulative <= m("1000"), "{line:?}");
        }
        assert_eq!(cumulative, m("1000"));
    }

    #[test]
    fn a_partial_line_per_day() {
        let line = Line {
            start: d("2026-01-01"),
            date: d("2026-12-31"),
            amount: m("365"),
        };
        assert_eq!(partial(&line, d("2026-01-31")), m("31.00"));
        assert_eq!(partial(&line, d("2027-01-01")), m("365"));
        assert_eq!(partial(&line, d("2025-12-31")), m("0"));
    }

    #[test]
    fn fiscal_years_that_end_in_june() {
        assert_eq!(fiscal_year_end(d("2026-07-01"), (6, 30)), d("2027-06-30"));
        assert_eq!(fiscal_year_start(d("2026-07-01"), (6, 30)), d("2026-07-01"));
        assert_eq!(fiscal_year_end(d("2026-06-30"), (6, 30)), d("2026-06-30"));
    }
}
