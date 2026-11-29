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
        BigDecimal::from_str(&data.replace(',', "."))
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
    }
}
