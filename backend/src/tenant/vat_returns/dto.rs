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

use crate::tenant::vat_return::pack::ManualField;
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
pub const SIGNED_AMOUNT_INVALID: &str =
    "Adjon meg egy összeget legfeljebb két tizedessel (javításnál negatívat is)";
pub const GRID_INVALID: &str = "Ismeretlen rovat";
pub const GRID_READ_ONLY: &str = "Ez a rovat ebben a bevallásban nem módosítható";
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

/// `PUT /update`: the grids typed in, by form grid, as the return's
/// `manual_fields` define them. Only the grids named change; an empty one
/// is cleared, the others stay as stored.
///
/// Older clients send `grid_61` and `grid_62` (and may send `grid_<code>`
/// for any other grid): read as `grids`, checked the same way.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateInput {
    #[serde(default, deserialize_with = "text")]
    pub id: String,
    #[serde(default, deserialize_with = "text")]
    pub updated_at: String,
    /// The grids typed in by form grid ("61"); "" clears one. A JSON
    /// number is read as its text.
    #[serde(default, deserialize_with = "amount_map")]
    pub grids: BTreeMap<String, String>,
    /// Deprecated: `grids["61"]`.
    #[serde(
        default,
        deserialize_with = "legacy_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub grid_61: Option<String>,
    /// Deprecated: `grids["62"]`.
    #[serde(
        default,
        deserialize_with = "legacy_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub grid_62: Option<String>,
    /// Any other key; a `grid_<code>` key is read as `grids[code]`.
    #[serde(flatten)]
    #[schema(ignore)]
    pub other: BTreeMap<String, Value>,
}

/// An amount sent as text, as a JSON number or as `null` (empty).
fn amount_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

/// A legacy grid field: present (text, number; `null` counts as empty) or
/// absent.
fn legacy_text<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    amount_text(&value)
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom(AMOUNT_INVALID))
}

/// The grids by code, each amount as [`amount_text`] reads it.
fn amount_map<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    Option::<BTreeMap<String, Value>>::deserialize(deserializer)?
        .unwrap_or_default()
        .into_iter()
        .map(|(code, value)| {
            amount_text(&value)
                .map(|text| (code, text))
                .ok_or_else(|| serde::de::Error::custom(AMOUNT_INVALID))
        })
        .collect()
}

impl UpdateInput {
    /// Every grid the input names, the legacy fields included, with its
    /// text; a `grid_<code>` key that is not text is an error.
    fn named_grids(&self, errors: &mut Map<String, Value>) -> BTreeMap<String, String> {
        let mut named: BTreeMap<String, String> = BTreeMap::new();
        for (key, value) in &self.other {
            let Some(code) = key.strip_prefix("grid_") else {
                continue;
            };
            match amount_text(value) {
                Some(text) => {
                    named.insert(code.to_string(), text);
                }
                None => {
                    errors.insert(key.clone(), AMOUNT_INVALID.into());
                }
            }
        }
        if let Some(text) = &self.grid_61 {
            named.insert("61".into(), text.clone());
        }
        if let Some(text) = &self.grid_62 {
            named.insert("62".into(), text.clone());
        }
        named.extend(self.grids.iter().map(|(k, v)| (k.clone(), v.clone())));
        named
    }
}

/// A form grid code: letters, digits and `_`, at most 16 (Belgium "61",
/// the Netherlands "1d_btw").
pub fn grid_code_ok(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 16
        && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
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
    match parse_signed_grid_amount(text) {
        Ok(Some(value)) if value < BigDecimal::zero() => Err(AMOUNT_INVALID),
        Ok(value) => Ok(value),
        Err(_) => Err(AMOUNT_INVALID),
    }
}

/// A grid amount that may be negative (a field the pack marks `signed`):
/// at most two decimals.
pub fn parse_signed_grid_amount(text: &str) -> Result<Option<BigDecimal>, &'static str> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    let value = BigDecimal::from_str(&text).map_err(|_| SIGNED_AMOUNT_INVALID)?;
    if value.fractional_digit_count() > 2 || value.abs() > 99_999_999_999i64 {
        return Err(SIGNED_AMOUNT_INVALID);
    }
    Ok(if value.is_zero() { None } else { Some(value) })
}

/// The parsed update: the grids named, each with its amount ("" clears
/// it); field errors keyed `grid_<code>`.
#[derive(Clone, Debug, PartialEq)]
pub struct ManualGrids {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub grids: BTreeMap<String, String>,
}

impl ManualGrids {
    /// Checks the input against the return's field definition
    /// ([`crate::tenant::vat_return::pack::Form::manual_definition`]): a
    /// grid that is not one of its fields is unknown, one that is not
    /// editable is refused, the amount follows the field.
    pub fn parse(input: &UpdateInput, fields: &[ManualField]) -> Result<ManualGrids, Value> {
        let mut errors = Map::new();
        let id = parse_id(&input.id)
            .map_err(|e| errors.insert("id".into(), e.into()))
            .ok();
        let updated_at = parse_version(&input.updated_at)
            .map_err(|e| errors.insert("updated_at".into(), e.into()))
            .ok();
        let mut grids = BTreeMap::new();
        for (code, text) in input.named_grids(&mut errors) {
            let key = format!("grid_{code}");
            let field = fields.iter().find(|f| f.code == code);
            let Some(field) = field.filter(|_| grid_code_ok(&code)) else {
                errors.insert(key, GRID_INVALID.into());
                continue;
            };
            if !field.editable {
                errors.insert(key, GRID_READ_ONLY.into());
                continue;
            }
            let parsed = if field.signed {
                parse_signed_grid_amount(&text)
            } else {
                parse_grid_amount(&text)
            };
            match parsed {
                Ok(value) => {
                    grids.insert(code, value.map(|v| amount(&v)).unwrap_or_default());
                }
                Err(e) => {
                    errors.insert(key, e.into());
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

    fn field(code: &str, editable: bool, signed: bool) -> ManualField {
        ManualField {
            code: code.into(),
            label: BTreeMap::new(),
            editable,
            signed,
        }
    }

    /// The Belgian fields of a current return: 61 and 62.
    fn current() -> Vec<ManualField> {
        vec![field("61", true, false), field("62", true, false)]
    }

    fn input(json: Value) -> UpdateInput {
        let mut base = serde_json::json!({
            "id": Uuid::nil().to_string(),
            "updated_at": "2027-01-01T10:00:00.123456Z",
        });
        base.as_object_mut()
            .unwrap()
            .extend(json.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    }

    /// The request of older clients (grid_61, grid_62) still works.
    #[test]
    fn test_manual_grids() {
        let legacy = input(serde_json::json!({"grid_61": "10", "grid_62": "x"}));
        let errors = ManualGrids::parse(&legacy, &current()).unwrap_err();
        assert_eq!(errors["grid_62"], AMOUNT_INVALID);
        let legacy = input(serde_json::json!({"grid_61": "10", "grid_62": null}));
        let parsed = ManualGrids::parse(&legacy, &current()).unwrap();
        assert_eq!(
            parsed.grids,
            BTreeMap::from([
                ("61".to_string(), "10.00".to_string()),
                ("62".to_string(), String::new())
            ])
        );
        // The same with the field definition's shape.
        let new = input(serde_json::json!({"grids": {"61": "10", "62": ""}}));
        assert_eq!(ManualGrids::parse(&new, &current()).unwrap(), parsed);
        // Only the grids named change.
        let one = input(serde_json::json!({"grids": {"62": "1,5"}}));
        assert_eq!(
            ManualGrids::parse(&one, &current()).unwrap().grids,
            BTreeMap::from([("62".to_string(), "1.50".to_string())])
        );
    }

    /// Amounts may come as JSON numbers, in every shape of the request.
    #[test]
    fn amounts_as_numbers() {
        for json in [
            serde_json::json!({"grids": {"61": 10.5, "62": null}}),
            serde_json::json!({"grid_61": 10.5, "grid_62": null}),
        ] {
            assert_eq!(
                ManualGrids::parse(&input(json.clone()), &current())
                    .unwrap()
                    .grids,
                BTreeMap::from([
                    ("61".to_string(), "10.50".to_string()),
                    ("62".to_string(), String::new())
                ]),
                "{json}"
            );
        }
        // Anything else is refused.
        for json in [
            serde_json::json!({"grids": {"61": [1]}}),
            serde_json::json!({"grid_61": {"a": 1}}),
        ] {
            let mut base = serde_json::json!({"id": "", "updated_at": ""});
            base.as_object_mut()
                .unwrap()
                .extend(json.as_object().unwrap().clone());
            assert!(
                serde_json::from_value::<UpdateInput>(base).is_err(),
                "{json}"
            );
        }
    }

    /// Grid 91 is abolished: on a current return it is no field, on an
    /// older one it is read-only; either way the update is refused.
    #[test]
    fn grid_91_is_refused() {
        for json in [
            serde_json::json!({"grid_91": "500"}),
            serde_json::json!({"grids": {"61": "1", "91": "500"}}),
        ] {
            let errors = ManualGrids::parse(&input(json.clone()), &current()).unwrap_err();
            assert_eq!(errors["grid_91"], GRID_INVALID, "{json}");
            let older = [current(), vec![field("91", false, false)]].concat();
            let errors = ManualGrids::parse(&input(json.clone()), &older).unwrap_err();
            assert_eq!(errors["grid_91"], GRID_READ_ONLY, "{json}");
        }
        // Other keys are no grids.
        assert!(ManualGrids::parse(&input(serde_json::json!({"x": 1})), &current()).is_ok());
    }

    /// A pack field may take negative amounts; codes are checked.
    #[test]
    fn signed_fields_and_codes() {
        let fields = [field("1d_btw", true, true), field("3c", true, false)];
        let errors = ManualGrids::parse(
            &input(serde_json::json!({"grids": {"1d_btw": "-12,50", "3c": "-1", "bad code": "1"}})),
            &fields,
        )
        .unwrap_err();
        assert_eq!(errors["grid_3c"], AMOUNT_INVALID);
        assert_eq!(errors["grid_bad code"], GRID_INVALID);
        assert!(errors.get("grid_1d_btw").is_none());
        let errors = ManualGrids::parse(
            &input(serde_json::json!({"grids": {"1d_btw": "-1.234"}})),
            &fields,
        )
        .unwrap_err();
        assert_eq!(errors["grid_1d_btw"], SIGNED_AMOUNT_INVALID);
        assert!(grid_code_ok("61") && grid_code_ok("5b_btw"));
        assert!(!grid_code_ok("") && !grid_code_ok("1a btw") && !grid_code_ok(&"x".repeat(17)));
    }
}
