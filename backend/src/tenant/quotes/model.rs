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

use crate::common::types::amount::serialize_money;
use crate::tenant::sales::model::{SalesLineView, VatBreakdownView, serialize_decimal};
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// A quote with its customer and totals, as lists show it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct QuoteResolved {
    pub id: Uuid,
    pub number: Option<i32>,
    pub year: Option<i32>,
    /// `O2027/00001`; none for a draft.
    pub display_number: Option<String>,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_type: String,
    pub customer_email: Option<String>,
    pub quote_date: NaiveDate,
    pub valid_until: NaiveDate,
    pub language: String,
    /// draft, issued, accepted, rejected or invoiced.
    pub status: String,
    pub notes: String,
    /// The invoice made from this quote, if any.
    pub invoice_id: Option<Uuid>,
    pub invoice_display_number: Option<String>,
    /// The sales order made when the quote was confirmed, if any (not
    /// cancelled).
    pub sales_order_id: Option<Uuid>,
    pub sales_order_display_number: Option<String>,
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
    /// currency, as an indication on a quote; 1 in company currency.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub currency_rate: BigDecimal,
    pub currency_rate_date: Option<NaiveDate>,
    pub currency_rate_manual: bool,
    /// The company currency. Added in 0.38.
    #[sqlx(default)]
    pub company_currency: String,
}

impl QuoteResolved {
    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }
}

/// A quote with its lines and VAT breakdown.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct QuoteFull {
    #[serde(flatten)]
    pub quote: QuoteResolved,
    pub lines: Vec<SalesLineView>,
    pub vat_breakdown: Vec<VatBreakdownView>,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;

    pub fn test_quote(status: &str) -> QuoteFull {
        QuoteFull {
            quote: QuoteResolved {
                id: Uuid::now_v7(),
                number: (status != "draft").then_some(1),
                year: (status != "draft").then_some(2027),
                display_number: (status != "draft").then(|| "O2027/00001".to_string()),
                customer_id: Uuid::now_v7(),
                customer_name: "Test Customer".to_string(),
                customer_type: "company".to_string(),
                customer_email: Some("customer@example.com".to_string()),
                quote_date: "2027-01-15".parse().unwrap(),
                valid_until: "2027-02-14".parse().unwrap(),
                language: "nl".to_string(),
                status: status.to_string(),
                notes: String::new(),
                invoice_id: None,
                invoice_display_number: None,
                sales_order_id: None,
                sales_order_display_number: None,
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
        }
    }
}
