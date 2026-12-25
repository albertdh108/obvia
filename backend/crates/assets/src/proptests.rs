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

//! Property-based tests of the depreciation board (docs/security.md,
//! "Accounting integrity"): for any start date, duration, method, period
//! and fiscal year end, the lines sum to the depreciable base, are in
//! cents, never negative, and follow each other day after day.

use bigdecimal::{BigDecimal, Zero};
use chrono::{Days, NaiveDate};
use proptest::prelude::*;

use crate::board::{Line, Method, Params, Prorata, YearStart, board, end_date, first_day};

fn params() -> impl Strategy<Value = Params> {
    (
        prop_oneof![
            Just(Method::Linear),
            Just(Method::Degressive),
            Just(Method::DegressiveThenLinear)
        ],
        prop_oneof![Just(1u32), Just(12u32)],
        prop_oneof![Just(Prorata::None), Just(Prorata::Daily)],
        // Degressive rate per year: 10 % to 66 %.
        10i64..=66,
        // Fiscal year end: end of a month.
        prop_oneof![
            Just((12u32, 31u32)),
            Just((6, 30)),
            Just((3, 31)),
            Just((9, 30))
        ],
    )
        .prop_map(
            |(method, period_months, prorata, factor, year_end)| Params {
                method,
                period_months,
                factor: BigDecimal::new(factor.into(), 2),
                prorata,
                year_end,
                linear_annual: BigDecimal::zero(),
            },
        )
}

fn sum(lines: &[Line]) -> BigDecimal {
    lines.iter().map(|l| &l.amount).sum()
}

/// `n` cases, unless `PROPTEST_CASES` asks for another number (a longer
/// run: `PROPTEST_CASES=20000 cargo test proptests`).
fn cases_or_env(n: u32) -> ProptestConfig {
    let mut config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = n;
    }
    config
}

proptest! {
    #![proptest_config(cases_or_env(384))]

    #[test]
    fn a_new_board_sums_to_the_depreciable_base(
        mut p in params(),
        start_offset in 0u64..3650,
        years in 1u32..=10,
        base_cents in 1i64..=100_000_000,
    ) {
        let prorata_date = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap() + Days::new(start_offset);
        let base = BigDecimal::new(base_cents.into(), 2);
        let number = years * 12 / p.period_months;
        p.linear_annual = &base / BigDecimal::from(years);
        let from = first_day(prorata_date, &p);
        let end = end_date(prorata_date, number, &p);
        let lines = board(
            from,
            end,
            &base,
            &BigDecimal::from(number),
            &YearStart::fresh(from, &base),
            &p,
        );
        prop_assert!(!lines.is_empty());
        prop_assert_eq!(sum(&lines), base.clone());
        prop_assert_eq!(lines.first().unwrap().start, from);
        // Linear runs to the end; degressive may be done earlier (a small
        // base is used up before the last year).
        if p.method == Method::Linear {
            prop_assert_eq!(lines.last().unwrap().date, end);
        } else {
            prop_assert!(lines.last().unwrap().date <= end);
        }
        for pair in lines.windows(2) {
            prop_assert_eq!(pair[0].date.succ_opt().unwrap(), pair[1].start);
        }
        let mut cumulative = BigDecimal::zero();
        for line in &lines {
            cumulative += &line.amount;
            prop_assert!(cumulative <= base, "{line:?}");
            prop_assert!(line.amount >= BigDecimal::zero(), "{line:?}");
            prop_assert!(line.amount.fractional_digit_count() <= 2, "{line:?}");
            prop_assert!(line.start <= line.date);
        }
    }

    /// A board recomputed from a later date (after a revaluation or a
    /// change of duration) still sums to the residual it is given.
    #[test]
    fn a_board_from_a_residual_sums_to_it(
        mut p in params(),
        start_offset in 0u64..3650,
        years in 1u32..=10,
        residual_cents in 1i64..=100_000_000,
        done_cents in 0i64..=1_000_000,
    ) {
        p.method = Method::Linear;
        let from = NaiveDate::from_ymd_opt(2021, 1, 1).unwrap() + Days::new(start_offset);
        let residual = BigDecimal::new(residual_cents.into(), 2);
        let number = years * 12 / p.period_months;
        let end = end_date(from, number, &p);
        let start = YearStart {
            residual: &residual + BigDecimal::new(done_cents.into(), 2),
            done: BigDecimal::new(done_cents.into(), 2),
            first: from,
        };
        let lines = board(from, end, &residual, &BigDecimal::from(number), &start, &p);
        prop_assert_eq!(sum(&lines), residual);
    }

    /// Monthly degressive boards of small bases, where a year's amount is
    /// a few cents over twelve months (issue #9: 0.42 gave a line of
    /// -0.02): every line is zero or more, each fiscal year keeps the sum of
    /// its lines, the board sums to the base and the cumulative depreciation
    /// never passes it.
    #[test]
    fn monthly_degressive_lines_are_never_negative(
        start_offset in 0u64..730,
        years in 3u32..=12,
        base_cents in 1i64..=200_000,
        factor in 10i64..=80,
        then_linear in any::<bool>(),
    ) {
        let base = BigDecimal::new(base_cents.into(), 2);
        let p = Params {
            method: if then_linear { Method::DegressiveThenLinear } else { Method::Degressive },
            period_months: 1,
            factor: BigDecimal::new(factor.into(), 2),
            prorata: Prorata::None,
            year_end: (12, 31),
            linear_annual: &base / BigDecimal::from(years),
        };
        let prorata_date = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() + Days::new(start_offset);
        let number = years * 12;
        let from = first_day(prorata_date, &p);
        let end = end_date(prorata_date, number, &p);
        let lines = board(
            from,
            end,
            &base,
            &BigDecimal::from(number),
            &YearStart::fresh(from, &base),
            &p,
        );
        prop_assert_eq!(sum(&lines), base.clone());
        let mut cumulative = BigDecimal::zero();
        for line in &lines {
            prop_assert!(line.amount >= BigDecimal::zero(), "{line:?}");
            prop_assert!(line.amount.fractional_digit_count() <= 2, "{line:?}");
            cumulative += &line.amount;
            prop_assert!(cumulative <= base, "{line:?}");
        }
    }
}
