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
//! A board starts on `from` (the prorata date, or the day after the last
//! posted line) and ends on `end`; the amount to spread is the residual
//! value. Lines are dated on the last day of each period (month or fiscal
//! year), the last line takes what rounding left.

use crate::tenant::stock_valuation::engine::money;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, Months, NaiveDate};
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

/// Spreads `amount` over periods by weight, each rounded, the last one
/// taking the rest.
fn spread(amount: &BigDecimal, periods: &[(NaiveDate, NaiveDate)], params: &Params) -> Vec<Line> {
    let weights: Vec<BigDecimal> = periods.iter().map(|p| weight(*p, params)).collect();
    let total: BigDecimal = weights.iter().sum();
    let mut left = amount.clone();
    let mut out = Vec::new();
    for (i, (p, w)) in periods.iter().zip(&weights).enumerate() {
        let value = if i + 1 == periods.len() || total.is_zero() {
            left.clone()
        } else {
            money(&(amount * w / &total))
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

/// The board from `from` to `end` for a residual value of `residual`.
pub fn board(from: NaiveDate, end: NaiveDate, residual: &BigDecimal, params: &Params) -> Vec<Line> {
    if *residual <= BigDecimal::zero() || from > end {
        return Vec::new();
    }
    let all = periods(from, end, params);
    match params.method {
        Method::Linear => spread(residual, &all, params),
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
                let fraction = year_fraction(year, params);
                let degressive = &left * &params.factor * &fraction;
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
                    let candidate = money(&candidate);
                    if candidate > left {
                        left.clone()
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
        let laptop = board(start, end_date(d("2026-01-01"), 3, &p), &m("1500"), &p);
        assert_eq!(amounts(&laptop), [m("500.00"), m("500.00"), m("500.00")]);
        assert_eq!(laptop[0].date, d("2026-12-31"));
        let car = board(start, end_date(d("2026-01-01"), 5, &p), &m("10000"), &p);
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
        let lines = board(start, end_date(d("2026-07-07"), 5, &p), &m("1000"), &p);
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
        let lines = board(d("2019-07-07"), end, &m("3333"), &p);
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
        let lines = board(d("2026-04-01"), end, &m("10000"), &p);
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

    #[test]
    fn degressive_prorata_and_the_last_year_takes_the_rest() {
        let p = params(Method::Degressive, 12, Prorata::Daily, "0.40", "0");
        let end = end_date(d("2019-07-01"), 5, &p);
        let lines = board(d("2019-07-01"), end, &m("1000"), &p);
        // 184 of 365 days at 40 %.
        assert_eq!(lines[0].amount, m("201.64"));
        assert_eq!(lines[1].amount, m("319.34"));
        assert_eq!(amounts(&lines).iter().sum::<BigDecimal>(), m("1000.00"));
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
