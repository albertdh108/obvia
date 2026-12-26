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
use obvia::common::types::amount::serialize_money;
use obvia::tenant::sales::model::{SalesLineView, VatBreakdownView, serialize_decimal};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// An order with its customer, totals and progress, as lists show it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct SalesOrderResolved {
    pub id: Uuid,
    pub number: Option<i32>,
    pub year: Option<i32>,
    /// `B2027/00001`; none for a draft.
    pub display_number: Option<String>,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_type: String,
    pub customer_email: Option<String>,
    pub quote_id: Option<Uuid>,
    pub quote_display_number: Option<String>,
    pub order_date: NaiveDate,
    pub delivery_date: NaiveDate,
    pub language: String,
    /// draft, confirmed, done or cancelled (done: confirmed, everything
    /// delivered and invoiced).
    pub status: String,
    /// none (no goods), to_deliver, partial or delivered.
    pub delivery_status: String,
    /// nothing, to_invoice, partial or invoiced.
    pub invoice_status: String,
    pub notes: String,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_net: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_vat: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    /// The document currency (ISO 4217; docs/currency.md).
    pub currency_code: String,
    /// Units of the document currency for one unit of the company
    /// currency, as an indication on an order; 1 in company currency.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub currency_rate: BigDecimal,
    pub currency_rate_date: Option<NaiveDate>,
    pub currency_rate_manual: bool,
    /// The company currency. Added in 0.38.
    #[sqlx(default)]
    pub company_currency: String,
}

impl SalesOrderResolved {
    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }
}

/// An order line with what is delivered and invoiced of it.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SalesOrderLineView {
    #[serde(flatten)]
    pub line: SalesLineView,
    pub is_goods: bool,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub delivered: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub invoiced: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub to_deliver: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub to_invoice: BigDecimal,
}

/// A delivery note or invoice of the order.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct LinkedDocument {
    pub id: Uuid,
    /// delivery_note, invoice or credit_note.
    pub kind: String,
    pub display_number: Option<String>,
    pub status: String,
    pub date: NaiveDate,
}

/// An order with its lines, VAT breakdown, delivery notes and invoices.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SalesOrderFull {
    #[serde(flatten)]
    pub order: SalesOrderResolved,
    pub lines: Vec<SalesOrderLineView>,
    pub vat_breakdown: Vec<VatBreakdownView>,
    pub delivery_notes: Vec<LinkedDocument>,
    pub invoices: Vec<LinkedDocument>,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use obvia::common::TEST_TIME;

    pub fn test_order(status: &str) -> SalesOrderFull {
        SalesOrderFull {
            order: SalesOrderResolved {
                id: Uuid::now_v7(),
                number: (status != "draft").then_some(1),
                year: (status != "draft").then_some(2027),
                display_number: (status != "draft").then(|| "B2027/00001".to_string()),
                customer_id: Uuid::now_v7(),
                customer_name: "Test Customer".to_string(),
                customer_type: "company".to_string(),
                customer_email: Some("customer@example.com".to_string()),
                quote_id: None,
                quote_display_number: None,
                order_date: "2027-01-15".parse().unwrap(),
                delivery_date: "2027-01-20".parse().unwrap(),
                language: "nl".to_string(),
                status: status.to_string(),
                delivery_status: "to_deliver".to_string(),
                invoice_status: "nothing".to_string(),
                notes: String::new(),
                confirmed_at: None,
                created_by: "Test User".to_string(),
                created_at: *TEST_TIME,
                updated_at: *TEST_TIME,
                total_net: BigDecimal::from(100),
                total_vat: BigDecimal::from(21),
                total: BigDecimal::from(121),
                currency_code: "EUR".to_string(),
                currency_rate: BigDecimal::from(1),
                currency_rate_date: None,
                currency_rate_manual: false,
                company_currency: "EUR".into(),
            },
            lines: Vec::new(),
            vat_breakdown: Vec::new(),
            delivery_notes: Vec::new(),
            invoices: Vec::new(),
        }
    }
}
