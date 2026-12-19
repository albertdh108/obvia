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

//! Input of the VAT return calls. All fields are text, parsed here.

use crate::tenant::vat_return::xml::amount;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

pub const DATE_INVALID: &str = "Hibás dátum";
pub const ID_INVALID: &str = "Hibás uuid!";
pub const VERSION_INVALID: &str = "Hibás időbélyeg";
pub const AMOUNT_INVALID: &str = "Adjon meg egy nem negatív összeget legfeljebb két tizedessel";
pub const GRID_INVALID: &str = "Ismeretlen rovat";
pub const YEAR_INVALID: &str = "Hibás év";

/// A text field; `null` counts as empty.
fn text<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// `POST /create`: the first day of the period; empty: the next period.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CreateInput {
    #[serde(default, deserialize_with = "text")]
    pub period_start: String,
}

/// `PUT /update`: the grids typed in (empty: none).
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateInput {
    #[serde(default, deserialize_with = "text")]
    pub id: String,
    #[serde(default, deserialize_with = "text")]
    pub updated_at: String,
    #[serde(default, deserialize_with = "text")]
    pub grid_61: String,
    #[serde(default, deserialize_with = "text")]
    pub grid_62: String,
}

/// `POST /close`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CloseInput {
    #[serde(default, deserialize_with = "text")]
    pub id: String,
    #[serde(default, deserialize_with = "text")]
    pub updated_at: String,
}

/// `GET /lines?id=&grid=`.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct LinesQuery {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub grid: String,
}

/// `GET /xml?id=`.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct IdQuery {
    #[serde(default)]
    pub id: String,
}

pub fn parse_date(text: &str) -> Result<NaiveDate, &'static str> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").map_err(|_| DATE_INVALID)
}

pub fn parse_id(text: &str) -> Result<Uuid, &'static str> {
    Uuid::parse_str(text.trim()).map_err(|_| ID_INVALID)
}

pub fn parse_version(text: &str) -> Result<DateTime<Utc>, &'static str> {
    DateTime::parse_from_rfc3339(text.trim())
        .map(|d| d.with_timezone(&Utc))
        .map_err(|_| VERSION_INVALID)
}

/// A grid amount: empty, or zero or more with at most two decimals (a comma
/// is read as the decimal mark).
pub fn parse_grid_amount(text: &str) -> Result<Option<BigDecimal>, &'static str> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    let value = BigDecimal::from_str(&text).map_err(|_| AMOUNT_INVALID)?;
    if value < BigDecimal::zero() || value.fractional_digit_count() > 2 || value > 99_999_999_999i64
    {
        return Err(AMOUNT_INVALID);
    }
    Ok(if value.is_zero() { None } else { Some(value) })
}

/// The grids entered by hand that the update input carries. A stored
/// manual grid that is no longer one of them (91, abolished) is kept as it
/// is when the others are saved.
pub const EDITABLE_GRIDS: [&str; 2] = ["61", "62"];

/// The parsed update; field errors keyed as the input.
#[derive(Clone, Debug, PartialEq)]
pub struct ManualGrids {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub grids: BTreeMap<String, String>,
}

impl ManualGrids {
    pub fn parse(input: &UpdateInput) -> Result<ManualGrids, Value> {
        let mut errors = Map::new();
        let id = parse_id(&input.id)
            .map_err(|e| errors.insert("id".into(), e.into()))
            .ok();
        let updated_at = parse_version(&input.updated_at)
            .map_err(|e| errors.insert("updated_at".into(), e.into()))
            .ok();
        let mut grids = BTreeMap::new();
        let [g61, g62] = EDITABLE_GRIDS;
        for (field, grid, text) in [
            ("grid_61", g61, &input.grid_61),
            ("grid_62", g62, &input.grid_62),
        ] {
            match parse_grid_amount(text) {
                Ok(Some(value)) => {
                    grids.insert(grid.to_string(), amount(&value));
                }
                Ok(None) => {}
                Err(e) => {
                    errors.insert(field.into(), e.into());
                }
            }
        }
        match (id, updated_at) {
            (Some(id), Some(updated_at)) if errors.is_empty() => Ok(ManualGrids {
                id,
                updated_at,
                grids,
            }),
            _ => Err(Value::Object(errors)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_grid_amounts() {
        assert_eq!(parse_grid_amount(""), Ok(None));
        assert_eq!(parse_grid_amount("0"), Ok(None));
        assert_eq!(
            parse_grid_amount("12,5"),
            Ok(Some(BigDecimal::from_str("12.5").unwrap()))
        );
        assert_eq!(parse_grid_amount("-1"), Err(AMOUNT_INVALID));
        assert_eq!(parse_grid_amount("1.234"), Err(AMOUNT_INVALID));
        assert_eq!(parse_grid_amount("abc"), Err(AMOUNT_INVALID));
    }

    #[test]
    fn test_manual_grids() {
        let input = UpdateInput {
            id: Uuid::nil().to_string(),
            updated_at: "2027-01-01T10:00:00.123456Z".into(),
            grid_61: "10".into(),
            grid_62: "x".into(),
        };
        let errors = ManualGrids::parse(&input).unwrap_err();
        assert_eq!(errors["grid_62"], AMOUNT_INVALID);
        let input = UpdateInput {
            grid_62: "".into(),
            ..input
        };
        let parsed = ManualGrids::parse(&input).unwrap();
        assert_eq!(parsed.grids.get("61").map(String::as_str), Some("10.00"));
        assert_eq!(parsed.grids.len(), 1);
    }

    /// Grid 91 is abolished: a value sent for it is not taken.
    #[test]
    fn grid_91_is_not_taken() {
        let input: UpdateInput = serde_json::from_value(serde_json::json!({
            "id": Uuid::nil().to_string(),
            "updated_at": "2027-01-01T10:00:00Z",
            "grid_91": "500",
        }))
        .unwrap();
        assert!(ManualGrids::parse(&input).unwrap().grids.is_empty());
    }
}
