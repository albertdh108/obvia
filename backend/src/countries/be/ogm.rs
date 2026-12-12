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

//! The Belgian structured reference ("OGM", `+++123/4567/89012+++`): ten
//! digits and two check digits, the ten digits modulo 97 (97 when that is
//! 0). The one copy of these rules; invoices make it, CODA and the opening
//! balance read it.

/// The check digits of ten digits.
fn check(base: u64) -> u64 {
    match base % 97 {
        0 => 97,
        rest => rest,
    }
}

/// The reference of a document number: the year and the number on six
/// digits.
pub fn make(year: i32, number: i32) -> String {
    let base = i64::from(year) * 1_000_000 + i64::from(number % 1_000_000);
    let base = u64::try_from(base % 10_000_000_000).unwrap_or_default();
    let digits = format!("{base:010}{:02}", check(base));
    format!(
        "+++{}/{}/{}+++",
        &digits[0..3],
        &digits[3..7],
        &digits[7..12]
    )
}

/// The 12 digits of a text when they are a valid reference.
pub fn digits_if_valid(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 12 {
        return None;
    }
    let base: u64 = digits[..10].parse().ok()?;
    let given: u64 = digits[10..].parse().ok()?;
    (given == check(base)).then_some(digits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn made_references_are_read_back() {
        assert_eq!(make(2027, 1), "+++202/7000/00122+++");
        for (year, number) in [(2027, 12345), (2026, 999_999), (2030, 97)] {
            assert!(digits_if_valid(&make(year, number)).is_some());
        }
        assert_eq!(
            digits_if_valid("+++000/0000/09797+++").as_deref(),
            Some("000000009797")
        );
    }
}
