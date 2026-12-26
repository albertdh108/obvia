/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

//! Exact decimal numbers typed by a user (backlog 9): prices, rates and
//! quantities of the upstream modules. They were `f64` before; the value
//! ends in a `numeric` column, so it is now parsed into a `BigDecimal`
//! and bound as `numeric`, never through a binary float.

use crate::common::value_object::*;
use bigdecimal::BigDecimal;
use std::fmt::Display;
use std::str::FromStr;

/// The longest text read as a number: far more digits than any `numeric`
/// column holds, and short enough that parsing costs nothing.
const MAX_LENGTH: usize = 40;

/// Reads a decimal number as the upstream float fields did, but exactly:
/// an optional sign, digits with one decimal separator (`.` or `,`; `.5`
/// and `5.` as before), nothing else. The text is not trimmed (a space was
/// refused before too). Refused, where `f64` accepted them: exponents
/// (`1e5`), `inf`, `NaN` (stored as NaN in a `numeric` column) and texts
/// longer than [`MAX_LENGTH`].
pub fn parse_decimal(data: &str) -> Option<BigDecimal> {
    if data.len() > MAX_LENGTH {
        return None;
    }
    let normal = data.replace(',', ".");
    let unsigned = normal
        .strip_prefix('-')
        .or_else(|| normal.strip_prefix('+'))
        .unwrap_or(normal.as_str());
    let (integer, decimals) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if (integer.is_empty() && decimals.is_empty()) || !digits(integer) || !digits(decimals) {
        return None;
    }
    let text = if normal.ends_with('.') {
        &normal[..normal.len() - 1]
    } else {
        &normal
    };
    let text = text.strip_prefix('+').unwrap_or(text);
    let text = match text.strip_prefix("-.") {
        Some(rest) => format!("-0.{rest}"),
        None => match text.strip_prefix('.') {
            Some(rest) => format!("0.{rest}"),
            None => text.to_string(),
        },
    };
    BigDecimal::from_str(&text).ok()
}

/// A decimal number without further rule (the unit price of a stock
/// movement).
#[derive(Debug, PartialEq, Clone)]
pub struct Decimal(BigDecimal);

impl Decimal {
    pub const PARSE_ERROR: &'static str = "Hibás formátum!";
}

impl ValueObjectData for Decimal {
    type DataType = BigDecimal;

    fn new(data: &str) -> ValueObjectResult<Option<Self>> {
        if !data.trim().is_empty() {
            Ok(Some(Self(parse_decimal(data).ok_or(
                ValueObjectError::InvalidInput(Self::PARSE_ERROR),
            )?)))
        } else {
            Ok(None)
        }
    }
    fn validate(&self) -> Result<(), ValueObjectError> {
        Ok(())
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for Decimal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn test_valid_decimal() {
        let price = "123.45".parse::<ValueObjectRequired<Decimal>>().unwrap();
        assert_eq!(price.as_decimal().unwrap(), &d("123.45"));

        let price = "123,45".parse::<ValueObjectRequired<Decimal>>().unwrap();
        assert_eq!(price.as_decimal().unwrap(), &d("123.45"));
    }

    #[test]
    fn test_empty_decimal() {
        let price = "".parse::<ValueObjectOptional<Decimal>>().unwrap();
        assert!(price.as_decimal().is_none());

        let price = "  ".parse::<ValueObjectOptional<Decimal>>().unwrap();
        assert!(price.as_decimal().is_none());
    }

    #[test]
    fn test_invalid_decimal_format() {
        let cases = vec![
            r#""abc""#,
            r#""12.34.56""#,
            r#""12,34,56""#,
            r#""12a34""#,
            r#""$123""#,
        ];

        for case in cases {
            let price = case.parse::<ValueObjectOptional<Decimal>>();
            assert!(price.is_err());
        }
    }

    /// What `f64` read is read the same, exactly; what it read wrongly is
    /// refused.
    #[test]
    fn parse_decimal_is_exact_and_strict() {
        for (text, want) in [
            ("0", "0"),
            ("-1", "-1"),
            ("+1", "1"),
            (".5", "0.5"),
            ("-.5", "-0.5"),
            ("5.", "5"),
            ("0,1", "0.1"),
            ("1234567890123.4567", "1234567890123.4567"),
            (
                "0.1000000000000000055511151231257827",
                "0.1000000000000000055511151231257827",
            ),
        ] {
            assert_eq!(parse_decimal(text), Some(d(want)), "{text}");
        }
        for text in [
            "",
            ".",
            "-",
            "+",
            "1e5",
            "1E5",
            "inf",
            "-inf",
            "NaN",
            "infinity",
            " 1",
            "1 ",
            "1 000",
            "0x10",
            "--1",
            "+-1",
            "1.2.3",
            "1,2.3",
            "11111111111111111111111111111111111111111",
        ] {
            assert_eq!(parse_decimal(text), None, "{text}");
        }
    }
}
