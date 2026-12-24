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

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use obvia::tenant::sales::model::serialize_decimal;
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// A delivery note with its order, customer and warehouse, as lists show it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct DeliveryNoteResolved {
    pub id: Uuid,
    pub number: Option<i32>,
    pub year: Option<i32>,
    /// `L2027/00001`; none for a draft.
    pub display_number: Option<String>,
    pub sales_order_id: Uuid,
    pub order_display_number: Option<String>,
    pub customer_id: Uuid,
    pub customer_name: String,
    /// The language of the order (the PDF is printed in it).
    pub language: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    /// The day the delivery is planned (the agenda of the warehouse).
    pub planned_date: NaiveDate,
    /// The day it was validated; the planned day until then.
    pub delivery_date: NaiveDate,
    /// draft, validated or cancelled.
    pub status: String,
    pub notes: String,
    pub validated_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl DeliveryNoteResolved {
    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }
}

/// A line: the quantity of this note next to the order line.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct DeliveryNoteLineView {
    pub id: Uuid,
    pub line_no: i32,
    pub sales_order_line_id: Uuid,
    pub product_id: Uuid,
    pub description: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub quantity: BigDecimal,
    /// On the order line.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub ordered: BigDecimal,
    /// On other validated delivery notes of the order line.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub delivered_before: BigDecimal,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct DeliveryNoteFull {
    #[serde(flatten)]
    pub note: DeliveryNoteResolved,
    /// The customer's address, where the goods go.
    pub delivery_address: String,
    pub lines: Vec<DeliveryNoteLineView>,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use obvia::common::TEST_TIME;

    pub fn test_delivery_note(status: &str) -> DeliveryNoteFull {
        DeliveryNoteFull {
            note: DeliveryNoteResolved {
                id: Uuid::now_v7(),
                number: (status != "draft").then_some(1),
                year: (status != "draft").then_some(2027),
                display_number: (status != "draft").then(|| "L2027/00001".to_string()),
                sales_order_id: Uuid::now_v7(),
                order_display_number: Some("B2027/00001".to_string()),
                customer_id: Uuid::now_v7(),
                customer_name: "Test Customer".to_string(),
                language: "nl".to_string(),
                warehouse_id: Some(Uuid::now_v7()),
                warehouse_name: Some("Main".to_string()),
                planned_date: "2027-01-20".parse().unwrap(),
                delivery_date: "2027-01-20".parse().unwrap(),
                status: status.to_string(),
                notes: String::new(),
                validated_at: None,
                cancelled_at: None,
                created_by: "Test User".to_string(),
                created_at: *TEST_TIME,
                updated_at: *TEST_TIME,
            },
            delivery_address: "Kerkstraat 1, 9000 Gent".to_string(),
            lines: Vec::new(),
        }
    }
}
