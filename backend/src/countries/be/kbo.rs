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

//! The Belgian enterprise number (KBO/BCE): ten digits starting with 0 or 1,
//! the last two 97 minus the first eight modulo 97. The one copy of these
//! rules; VAT numbers, Peppol, fiche 281.50 and the annual account use it.

/// Ten digits starting with 0 or 1 (the check digits are not looked at).
pub fn well_formed(number: &str) -> bool {
    number.len() == 10
        && number.starts_with(['0', '1'])
        && number.chars().all(|c| c.is_ascii_digit())
}

/// A well-formed number whose check digits match.
pub fn valid(number: &str) -> bool {
    if !well_formed(number) {
        return false;
    }
    let (Ok(base), Ok(check)) = (number[..8].parse::<u64>(), number[8..].parse::<u64>()) else {
        return false;
    };
    97 - base % 97 == check
}

/// Letters and digits only, upper case, without a leading `BE`.
fn bare(text: &str) -> String {
    let compact: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    compact.strip_prefix("BE").unwrap_or(&compact).to_string()
}

/// The well-formed number in a VAT number such as `BE0123456749`, or in a
/// bare number. The check digits are not looked at.
pub fn from_text(text: &str) -> Option<String> {
    let number = bare(text);
    well_formed(&number).then_some(number)
}

/// As [`from_text`], but an old nine-digit number gets its leading 0.
pub fn from_vat_number(vat_number: Option<&str>) -> Option<String> {
    let number = bare(vat_number?);
    let number = if number.len() == 9 {
        format!("0{number}")
    } else {
        number
    };
    well_formed(&number).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn check_digits() {
        assert!(valid("0123456749"));
        assert!(!valid("0123456748"));
        assert!(!valid("2123456789"));
        assert!(!valid("012345674"));
        assert!(well_formed("0123456748"));
    }

    #[test]
    fn numbers_from_text() {
        assert_eq!(from_text("BE 0123.456.749").as_deref(), Some("0123456749"));
        assert_eq!(from_text("123456749"), None);
        assert_eq!(
            from_vat_number(Some("BE123456749")).as_deref(),
            Some("0123456749")
        );
        assert_eq!(from_vat_number(Some("NL123456789B01")), None);
        assert_eq!(from_vat_number(None), None);
    }
}
