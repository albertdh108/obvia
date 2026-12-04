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
use bigdecimal::{BigDecimal, Zero};
use std::fmt::Display;
use std::str::FromStr;

/// A money amount: zero or more, at most two decimals, fits NUMERIC(15, 2).
/// A comma is accepted as decimal separator; an empty text is no amount.
#[derive(Debug, PartialEq, Clone)]
pub struct Amount(BigDecimal);

/// NUMERIC(15, 2): at most 13 digits before the decimal separator.
const MAX_INTEGER_DIGITS: usize = 13;

impl Amount {
    pub const PARSE_ERROR: &'static str = "Hibás összeg formátum!";
    pub const NEGATIVE_ERROR: &'static str = "Az összeg nem lehet negatív";
    pub const DECIMALS_ERROR: &'static str = "Az összeg legfeljebb két tizedesjegyet tartalmazhat";
    pub const TOO_LARGE_ERROR: &'static str = "Az összeg túl nagy";
}

impl ValueObjectData for Amount {
    type DataType = BigDecimal;

    fn new(data: &str) -> ValueObjectResult<Option<Self>> {
        let data = data.trim();
        if data.is_empty() {
            return Ok(None);
        }
        // Check the text before parsing: BigDecimal also accepts exponents
        // ("1e9999999999"), and scaling such a value hangs or runs out of
        // memory. Only digits, one decimal separator and a minus sign pass.
        let (negative, unsigned) = match data.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, data),
        };
        let (integer, decimals) = match unsigned.split_once(['.', ',']) {
            Some((integer, decimals)) => (integer, Some(decimals)),
            None => (unsigned, None),
        };
        let digits_only = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits_only(integer) || decimals.is_some_and(|d| !digits_only(d)) {
            return Err(ValueObjectError::InvalidInput(Self::PARSE_ERROR));
        }
        if negative {
            return Err(ValueObjectError::InvalidInput(Self::NEGATIVE_ERROR));
        }
        if integer.len() > MAX_INTEGER_DIGITS {
            return Err(ValueObjectError::InvalidInput(Self::TOO_LARGE_ERROR));
        }
        if decimals.is_some_and(|d| d.len() > 2) {
            return Err(ValueObjectError::InvalidInput(Self::DECIMALS_ERROR));
        }
        BigDecimal::from_str(&unsigned.replace(',', "."))
            .map(|value| Some(Self(value)))
            .map_err(|_| ValueObjectError::InvalidInput(Self::PARSE_ERROR))
    }

    fn validate(&self) -> Result<(), ValueObjectError> {
        if self.0 < BigDecimal::zero() {
            return Err(ValueObjectError::InvalidInput(Self::NEGATIVE_ERROR));
        }
        if self.0.with_scale(2) != self.0 {
            return Err(ValueObjectError::InvalidInput(Self::DECIMALS_ERROR));
        }
        if self.0 >= 10_000_000_000_000_i64 {
            return Err(ValueObjectError::InvalidInput(Self::TOO_LARGE_ERROR));
        }
        Ok(())
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for Amount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.with_scale(2))
    }
}

/// Serializes a money amount as a string with two decimals ("121.00").
pub fn serialize_money<S: serde::Serializer>(
    value: &BigDecimal,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    // BigDecimal prints zero as "0" whatever its scale, so format explicitly.
    serializer.serialize_str(&format!("{:.2}", value.with_scale(2)))
}

/// Like [`serialize_money`], for an amount that may be absent.
pub fn serialize_optional_money<S: serde::Serializer>(
    value: &Option<BigDecimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serialize_money(value, serializer),
        None => serializer.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn parse(input: &str) -> Result<String, String> {
        input
            .parse::<ValueObjectOptional<Amount>>()
            .map(|v| v.to_string())
            .map_err(|e| e.to_string())
    }

    #[test]
    fn test_money_has_two_decimals() {
        #[derive(serde::Serialize)]
        struct Money {
            #[serde(serialize_with = "serialize_money")]
            value: BigDecimal,
        }
        let json = serde_json::to_string(&Money {
            value: BigDecimal::from(121),
        })
        .unwrap();
        assert_eq!(json, r#"{"value":"121.00"}"#);
        let zero = serde_json::to_string(&Money {
            value: BigDecimal::from(0),
        })
        .unwrap();
        assert_eq!(zero, r#"{"value":"0.00"}"#);
    }

    #[test]
    fn test_amounts() {
        assert_eq!(parse("121"), Ok("121.00".to_owned()));
        assert_eq!(parse("121,5"), Ok("121.50".to_owned()));
        assert_eq!(parse(""), Ok("".to_owned()));
        assert_eq!(parse("-1"), Err(Amount::NEGATIVE_ERROR.to_owned()));
        assert_eq!(parse("1.005"), Err(Amount::DECIMALS_ERROR.to_owned()));
        assert_eq!(parse("abc"), Err(Amount::PARSE_ERROR.to_owned()));
        assert_eq!(
            parse("10000000000000"),
            Err(Amount::TOO_LARGE_ERROR.to_owned())
        );
        assert_eq!(parse("9999999999999.99"), Ok("9999999999999.99".to_owned()));
    }

    #[test]
    fn test_exponents_and_other_notations_are_refused() {
        for text in [
            "1e9999999999",
            "1E5",
            "1.5e3",
            "+1",
            "1.",
            ".5",
            "1,2,3",
            "1 000",
            "0x10",
            "NaN",
        ] {
            assert_eq!(parse(text), Err(Amount::PARSE_ERROR.to_owned()), "{text}");
        }
    }
}
