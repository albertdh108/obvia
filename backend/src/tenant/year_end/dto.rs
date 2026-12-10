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

//! Input of the year-end calls. All fields are text, parsed here.

use crate::common::types::amount::Amount;
use crate::common::value_object::{ValueObjectData, ValueObjectError};
use crate::tenant::year_end::rules::Allocation;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

pub const ID_INVALID: &str = "Hibás uuid!";
pub const VERSION_INVALID: &str = "Hibás időbélyeg";

/// A text field; `null` counts as empty.
pub fn text<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

pub fn parse_id(text: &str) -> Result<Uuid, &'static str> {
    text.trim().parse().map_err(|_| ID_INVALID)
}

pub fn parse_version(text: &str) -> Result<DateTime<Utc>, &'static str> {
    text.trim().parse().map_err(|_| VERSION_INVALID)
}

/// An amount of zero or more with at most two decimals; empty is zero.
pub fn parse_amount(text: &str) -> Result<BigDecimal, &'static str> {
    let message = |e: ValueObjectError| match e {
        ValueObjectError::InvalidInput(m) => m,
        _ => Amount::PARSE_ERROR,
    };
    match Amount::new(text).map_err(message)? {
        None => Ok(BigDecimal::zero().with_scale(2)),
        Some(amount) => {
            amount.validate().map_err(message)?;
            Ok(amount.get_data().with_scale(2))
        }
    }
}

/// An amount that may be negative (e.g. a loss); empty is an error.
pub fn parse_signed_amount(text: &str) -> Result<BigDecimal, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(crate::common::value_object::ValueObjectError::REQUIRED);
    }
    match text.strip_prefix('-') {
        Some(rest) => parse_amount(rest).map(|v| -v),
        None => parse_amount(text),
    }
}

/// `GET /preview?fiscal_year_id=`.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    #[serde(default)]
    pub fiscal_year_id: String,
}

/// The amounts of the allocation form; empty is zero.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AllocationInput {
    #[serde(default, deserialize_with = "text")]
    pub legal_reserve: String,
    #[serde(default, deserialize_with = "text")]
    pub other_reserves: String,
    #[serde(default, deserialize_with = "text")]
    pub contribution_addition: String,
    #[serde(default, deserialize_with = "text")]
    pub contribution_withdrawal: String,
    #[serde(default, deserialize_with = "text")]
    pub reserves_withdrawal: String,
    #[serde(default, deserialize_with = "text")]
    pub dividend: String,
    #[serde(default, deserialize_with = "text")]
    pub directors: String,
    #[serde(default, deserialize_with = "text")]
    pub employees: String,
    #[serde(default, deserialize_with = "text")]
    pub other_beneficiaries: String,
    #[serde(default, deserialize_with = "text")]
    pub partners_contribution: String,
}

impl AllocationInput {
    /// The amounts, or the errors per field.
    pub fn parse(&self) -> Result<Allocation, Map<String, Value>> {
        let mut errors = Map::new();
        let mut amount = |name: &str, text: &str| match parse_amount(text) {
            Ok(value) => value,
            Err(message) => {
                errors.insert(name.to_string(), message.into());
                BigDecimal::zero()
            }
        };
        let allocation = Allocation {
            legal_reserve: amount("legal_reserve", &self.legal_reserve),
            other_reserves: amount("other_reserves", &self.other_reserves),
            contribution_addition: amount("contribution_addition", &self.contribution_addition),
            contribution_withdrawal: amount(
                "contribution_withdrawal",
                &self.contribution_withdrawal,
            ),
            reserves_withdrawal: amount("reserves_withdrawal", &self.reserves_withdrawal),
            dividend: amount("dividend", &self.dividend),
            directors: amount("directors", &self.directors),
            employees: amount("employees", &self.employees),
            other_beneficiaries: amount("other_beneficiaries", &self.other_beneficiaries),
            partners_contribution: amount("partners_contribution", &self.partners_contribution),
        };
        if errors.is_empty() {
            Ok(allocation)
        } else {
            Err(errors)
        }
    }
}

/// `POST /simulate`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SimulateInput {
    #[serde(default, deserialize_with = "text")]
    pub fiscal_year_id: String,
    #[serde(default)]
    pub allocation: AllocationInput,
}

/// `POST /close`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CloseInput {
    #[serde(default, deserialize_with = "text")]
    pub fiscal_year_id: String,
    #[serde(default, deserialize_with = "text")]
    pub updated_at: String,
    /// `result_to_allocate` of the preview the screen shows; the closing is
    /// refused (409) when it changed since.
    #[serde(default, deserialize_with = "text")]
    pub result_to_allocate: String,
    #[serde(default)]
    pub allocation: AllocationInput,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn amounts_of_the_form() {
        let input: AllocationInput = serde_json::from_value(serde_json::json!({
            "legal_reserve": "50,5", "dividend": null, "directors": "",
            "employees": "-1", "other_beneficiaries": "1.234",
        }))
        .unwrap();
        let errors = input.parse().unwrap_err();
        assert_eq!(
            errors.get("employees").and_then(Value::as_str),
            Some(Amount::NEGATIVE_ERROR)
        );
        assert_eq!(
            errors.get("other_beneficiaries").and_then(Value::as_str),
            Some(Amount::DECIMALS_ERROR)
        );
        assert_eq!(errors.len(), 2);
        let input = AllocationInput {
            legal_reserve: "50,5".into(),
            ..Default::default()
        };
        let allocation = input.parse().unwrap();
        assert_eq!(allocation.legal_reserve.to_string(), "50.50");
        assert_eq!(format!("{:.2}", allocation.dividend), "0.00");
    }

    #[test]
    fn signed_amounts() {
        assert_eq!(
            format!("{:.2}", parse_signed_amount("-12,5").unwrap()),
            "-12.50"
        );
        assert_eq!(format!("{:.2}", parse_signed_amount("0").unwrap()), "0.00");
        assert!(parse_signed_amount("").is_err());
        assert!(parse_signed_amount("--1").is_err());
    }

    #[test]
    fn ids_and_versions() {
        assert_eq!(parse_id(" x "), Err(ID_INVALID));
        assert!(parse_id(&Uuid::max().to_string()).is_ok());
        assert_eq!(parse_version("2027"), Err(VERSION_INVALID));
        assert!(parse_version("2026-01-02T11:11:11Z").is_ok());
    }
}
