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

use crate::common::error::v2::AppError;
use crate::common::types::{IsoDate, UuidVO};
use crate::common::value_object::{ValueObjectOptional, ValueObjectRequired};
use crate::tenant::sales::calc::parse_decimal;
use crate::tenant::sales::document::{DocumentInputError, NOTES_TOO_LONG};
use crate::tenant::sales::lines::REQUIRED;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const QUANTITY_DECIMALS: &str = "A mennyiség legfeljebb 2 tizedesjegy lehet";

#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct DeliveryLineHelper {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub quantity: String,
}

/// A draft delivery note as the client sends it: warehouse, planned date, notes
/// and the quantity of each line (0: not delivered now). `updated_at`: the
/// version read; a later change gives 409.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct DeliveryNoteInputHelper {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub warehouse_id: String,
    #[serde(default)]
    pub planned_date: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub lines: Vec<DeliveryLineHelper>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeliveryNoteInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub warehouse_id: Option<Uuid>,
    pub planned_date: NaiveDate,
    pub notes: String,
    pub lines: Vec<(Uuid, BigDecimal)>,
}

/// Field errors as quotes and invoices give them (422 with `fields`).
#[derive(Debug)]
pub struct DeliveryInputError(pub Value);

impl From<DeliveryInputError> for AppError {
    fn from(value: DeliveryInputError) -> Self {
        DocumentInputError(value.0).into()
    }
}

impl TryFrom<DeliveryNoteInputHelper> for DeliveryNoteInput {
    type Error = DeliveryInputError;

    fn try_from(value: DeliveryNoteInputHelper) -> Result<Self, Self::Error> {
        let mut fields = Map::new();
        let id = value
            .id
            .parse::<ValueObjectRequired<UuidVO>>()
            .map_err(|e| fields.insert("id".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_uuid().ok());
        let warehouse_id = value
            .warehouse_id
            .parse::<ValueObjectOptional<UuidVO>>()
            .map_err(|e| fields.insert("warehouse_id".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_uuid());
        let planned_date = value
            .planned_date
            .parse::<ValueObjectRequired<IsoDate>>()
            .map_err(|e| fields.insert("planned_date".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_date_naive().ok().copied());
        let notes = value.notes.trim().to_string();
        if notes.chars().count() > 2000 {
            fields.insert("notes".into(), NOTES_TOO_LONG.into());
        }
        let mut line_errors = Vec::new();
        let mut lines = Vec::new();
        for line in &value.lines {
            let line_id = line.id.parse::<Uuid>().ok();
            let quantity = match parse_decimal(&line.quantity, 12, 2) {
                Ok(Some(q)) => Ok(q),
                Ok(None) => Err(REQUIRED),
                Err(crate::tenant::sales::calc::TOO_MANY_DECIMALS) => Err(QUANTITY_DECIMALS),
                Err(message) => Err(message),
            };
            match (line_id, quantity) {
                (Some(line_id), Ok(quantity)) => {
                    line_errors.push(Value::Null);
                    lines.push((line_id, quantity));
                }
                (None, _) => line_errors.push(json!({"id": REQUIRED})),
                (_, Err(message)) => line_errors.push(json!({"quantity": message})),
            }
        }
        if line_errors.iter().any(|e| !e.is_null()) {
            fields.insert("line_errors".into(), Value::Array(line_errors));
        }
        if value.updated_at.is_none() {
            fields.insert("updated_at".into(), REQUIRED.into());
        }
        match (id, planned_date, value.updated_at) {
            (Some(id), Some(planned_date), Some(updated_at)) if fields.is_empty() => {
                Ok(DeliveryNoteInput {
                    id,
                    updated_at,
                    warehouse_id,
                    planned_date,
                    notes,
                    lines,
                })
            }
            _ => Err(DeliveryInputError(Value::Object(fields))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_quantities_have_two_decimals_and_may_be_zero() {
        let line = Uuid::now_v7();
        let input = DeliveryNoteInput::try_from(DeliveryNoteInputHelper {
            id: Uuid::now_v7().to_string(),
            updated_at: Some(chrono::Utc::now()),
            planned_date: "2027-01-20".into(),
            lines: vec![DeliveryLineHelper {
                id: line.to_string(),
                quantity: "0".into(),
            }],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(input.lines, vec![(line, BigDecimal::from(0))]);
        assert_eq!(input.warehouse_id, None);
        let Err(error) = DeliveryNoteInput::try_from(DeliveryNoteInputHelper {
            id: Uuid::now_v7().to_string(),
            planned_date: "".into(),
            lines: vec![DeliveryLineHelper {
                id: line.to_string(),
                quantity: "1,555".into(),
            }],
            ..Default::default()
        }) else {
            panic!("three decimals accepted");
        };
        assert_eq!(error.0["line_errors"][0]["quantity"], QUANTITY_DECIMALS);
        assert!(error.0.get("planned_date").is_some());
        // The version read is required (409 on a later change).
        assert_eq!(error.0["updated_at"], REQUIRED);
    }
}
