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

use crate::common::value_object::*;
use regex::Regex;
use std::fmt::Display;

/// A VAT number such as BE0123456749. Spaces and dots are removed and
/// letters are capitalised; a bare Belgian enterprise number (0123.456.749)
/// gets the BE prefix. Belgian numbers must have valid check digits.
#[derive(Debug, PartialEq, Clone)]
pub struct VatNumber(String);

impl VatNumber {
    pub const VALIDATION_ERROR: &'static str = "Hibás adószám formátum";
    pub const BELGIAN_CHECK_ERROR: &'static str =
        "Hibás belga adószám: az ellenőrző szám nem egyezik";

    fn normalize(data: &str) -> String {
        let compact: String = data
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '.')
            .collect::<String>()
            .to_uppercase();
        let bare_belgian = compact.len() == 10
            && compact.starts_with(['0', '1'])
            && compact.chars().all(|c| c.is_ascii_digit());
        if bare_belgian {
            format!("BE{compact}")
        } else {
            compact
        }
    }

    /// Belgian check: the last two digits are 97 minus the first eight
    /// digits modulo 97.
    fn belgian_check_digits_valid(digits: &str) -> bool {
        let (Ok(base), Ok(check)) = (digits[..8].parse::<u64>(), digits[8..].parse::<u64>()) else {
            return false;
        };
        97 - base % 97 == check
    }
}

impl ValueObjectData for VatNumber {
    type DataType = String;

    fn new(data: &str) -> ValueObjectResult<Option<Self>> {
        let normalized = Self::normalize(data);
        if normalized.is_empty() {
            Ok(None)
        } else {
            Ok(Some(Self(normalized)))
        }
    }

    fn validate(&self) -> Result<(), ValueObjectError> {
        if let Some(digits) = self.0.strip_prefix("BE") {
            if !Regex::new(r"^[01]\d{9}$")?.is_match(digits) {
                return Err(ValueObjectError::InvalidInput(Self::VALIDATION_ERROR));
            }
            if !Self::belgian_check_digits_valid(digits) {
                return Err(ValueObjectError::InvalidInput(Self::BELGIAN_CHECK_ERROR));
            }
            return Ok(());
        }
        // Other EU VAT numbers, or a Hungarian tax number (12345678-1-23).
        let eu = Regex::new(r"^[A-Z]{2}[0-9A-Z+*]{2,13}$")?;
        let hungarian = Regex::new(r"^\d{8}-\d-\d{2}$")?;
        if eu.is_match(&self.0) || hungarian.is_match(&self.0) {
            Ok(())
        } else {
            Err(ValueObjectError::InvalidInput(Self::VALIDATION_ERROR))
        }
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for VatNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn parse(input: &str) -> Result<String, String> {
        input
            .parse::<ValueObjectRequired<VatNumber>>()
            .map(|v| v.as_str().unwrap().to_owned())
            .map_err(|e| e.to_string())
    }

    #[test]
    fn test_belgian_numbers_are_normalized() {
        assert_eq!(parse("BE 0123.456.749"), Ok("BE0123456749".to_owned()));
        assert_eq!(parse("be0123456749"), Ok("BE0123456749".to_owned()));
        assert_eq!(parse("0123.456.749"), Ok("BE0123456749".to_owned()));
    }

    #[test]
    fn test_belgian_check_digits() {
        assert_eq!(
            parse("BE0123456748"),
            Err(VatNumber::BELGIAN_CHECK_ERROR.to_owned())
        );
        assert_eq!(
            parse("BE012345674"),
            Err(VatNumber::VALIDATION_ERROR.to_owned())
        );
    }

    #[test]
    fn test_other_numbers() {
        assert_eq!(parse("NL123456789B01"), Ok("NL123456789B01".to_owned()));
        assert_eq!(parse("HU12345678"), Ok("HU12345678".to_owned()));
        assert_eq!(parse("12345678-1-23"), Ok("12345678-1-23".to_owned()));
        assert_eq!(parse("123"), Err(VatNumber::VALIDATION_ERROR.to_owned()));
    }

    #[test]
    fn test_empty_is_none() {
        let value = "  ".parse::<ValueObjectOptional<VatNumber>>().unwrap();
        assert!(!value.is_present());
    }
}
