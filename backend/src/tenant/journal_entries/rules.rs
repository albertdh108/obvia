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

//! Bookkeeping rules that do not need the database.

use bigdecimal::{BigDecimal, Zero};

pub const NEEDS_TWO_LINES: &str = "A könyveléshez legalább két sor szükséges";
pub const NOT_BALANCED: &str = "A tartozik és a követel oldal összege nem egyezik";

/// Sum of debits and sum of credits, with two decimals.
pub fn totals<'a>(
    lines: impl IntoIterator<Item = (&'a BigDecimal, &'a BigDecimal)>,
) -> (BigDecimal, BigDecimal) {
    let (debit, credit) = lines.into_iter().fold(
        (BigDecimal::zero(), BigDecimal::zero()),
        |(debit, credit), (line_debit, line_credit)| (debit + line_debit, credit + line_credit),
    );
    (debit.with_scale(2), credit.with_scale(2))
}

/// An entry can be posted with at least two lines and equal totals.
pub fn check_postable<'a>(
    lines: impl IntoIterator<Item = (&'a BigDecimal, &'a BigDecimal)>,
) -> Result<(), &'static str> {
    let lines: Vec<_> = lines.into_iter().collect();
    if lines.len() < 2 {
        return Err(NEEDS_TWO_LINES);
    }
    let (debit, credit) = totals(lines);
    if debit != credit {
        return Err(NOT_BALANCED);
    }
    Ok(())
}

/// The number of the next posted entry in a journal and fiscal year.
pub fn next_number(current_max: Option<i32>) -> i32 {
    current_max.unwrap_or(0) + 1
}

/// The number as shown, e.g. VER/2027/00001.
pub fn display_number(journal_code: &str, fiscal_year_name: &str, number: i32) -> String {
    format!(
        "{journal_code}/{fiscal_year_name}/{}",
        crate::common::utils::document_number(number.into())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(value: &str) -> BigDecimal {
        BigDecimal::from_str(value).unwrap()
    }

    #[test]
    fn test_balance() {
        let lines = [
            (d("121.00"), d("0")),
            (d("0"), d("100.00")),
            (d("0"), d("21.00")),
        ];
        assert_eq!(check_postable(lines.iter().map(|(a, b)| (a, b))), Ok(()));
        let unbalanced = [(d("121.00"), d("0")), (d("0"), d("100.00"))];
        assert_eq!(
            check_postable(unbalanced.iter().map(|(a, b)| (a, b))),
            Err(NOT_BALANCED)
        );
        let single = [(d("0"), d("0"))];
        assert_eq!(
            check_postable(single.iter().map(|(a, b)| (a, b))),
            Err(NEEDS_TWO_LINES)
        );
    }

    #[test]
    fn test_totals_have_two_decimals() {
        let lines = [(d("1.5"), d("0")), (d("0"), d("1.5"))];
        let (debit, credit) = totals(lines.iter().map(|(a, b)| (a, b)));
        assert_eq!(debit.to_string(), "1.50");
        assert_eq!(credit.to_string(), "1.50");
    }

    #[test]
    fn test_numbering() {
        assert_eq!(next_number(None), 1);
        assert_eq!(next_number(Some(41)), 42);
        assert_eq!(display_number("VER", "2027", 1), "VER/2027/00001");
        assert_eq!(display_number("VER", "2027", 12345), "VER/2027/12345");
    }
}
