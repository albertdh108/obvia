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

use crate::common::types::amount::{serialize_money, serialize_optional_money};
use crate::tenant::sales::model::{SalesLineView, VatBreakdownView, serialize_decimal};
use crate::tenant::settlement::PaymentView;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

/// An invoice or credit note with its customer and totals, as lists show
/// it. For a final document the customer name and type come from the copy
/// kept in the document.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct InvoiceResolved {
    pub id: Uuid,
    /// invoice or credit_note.
    pub kind: String,
    pub number: Option<i32>,
    pub year: Option<i32>,
    /// `2027/00001`; none for a draft.
    pub display_number: Option<String>,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_type: String,
    pub customer_email: Option<String>,
    pub invoice_date: NaiveDate,
    pub due_date: NaiveDate,
    pub language: String,
    /// draft or final.
    pub status: String,
    pub credited_invoice_id: Option<Uuid>,
    pub credited_invoice_display_number: Option<String>,
    pub quote_id: Option<Uuid>,
    pub quote_display_number: Option<String>,
    /// The sales order this invoice (or the invoice it credits) was made from.
    pub sales_order_id: Option<Uuid>,
    pub sales_order_display_number: Option<String>,
    pub structured_reference: Option<String>,
    pub journal_entry_id: Option<Uuid>,
    pub journal_entry_display_number: Option<String>,
    pub notes: String,
    pub finalized_at: Option<DateTime<Utc>>,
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
    /// Final documents: what is still to be paid (or refunded).
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub open_amount: Option<BigDecimal>,
    /// Final documents: open, partial or paid.
    pub payment_status: Option<String>,
    /// The last Peppol attempt: queued, sent, delivered or failed; none
    /// when the document was never sent over Peppol.
    pub peppol_status: Option<String>,
    /// Errors of the last attempt: `[{ rule, message }]`.
    #[schema(value_type = Vec<Object>)]
    pub peppol_errors: Value,
    /// The attempt (`GET /api/peppol/xml?id=`).
    pub peppol_document_id: Option<Uuid>,
    /// The document currency (ISO 4217; docs/currency.md).
    pub currency_code: String,
    /// Units of the document currency for one unit of the company
    /// currency; 1 in company currency.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub currency_rate: BigDecimal,
    /// The date of the rate from the rate table; none for a typed rate.
    pub currency_rate_date: Option<NaiveDate>,
    /// The rate was typed (agreed with the customer).
    pub currency_rate_manual: bool,
    /// Final documents in a foreign currency: the totals in company
    /// currency, as booked.
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub total_net_company: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub total_vat_company: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub total_company: Option<BigDecimal>,
    /// Final documents: the open amount in company currency (its carrying
    /// value).
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub open_amount_company: Option<BigDecimal>,
    /// The company currency: the `*_company` amounts are in it. Added in
    /// 0.38.
    #[sqlx(default)]
    pub company_currency: String,
}

impl InvoiceResolved {
    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }
}

/// An invoice with its lines, VAT breakdown and, when final, the copies of
/// seller and customer it was issued with.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct InvoiceFull {
    #[serde(flatten)]
    pub invoice: InvoiceResolved,
    pub lines: Vec<SalesLineView>,
    pub vat_breakdown: Vec<VatBreakdownView>,
    #[schema(value_type = Option<Object>)]
    pub seller_copy: Option<Value>,
    #[schema(value_type = Option<Object>)]
    pub customer_copy: Option<Value>,
    /// Bank allocations of the document.
    pub payments: Vec<PaymentView>,
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;

    pub fn test_invoice(kind: &str, status: &str) -> InvoiceFull {
        let final_ = status == "final";
        InvoiceFull {
            invoice: InvoiceResolved {
                id: Uuid::now_v7(),
                kind: kind.to_string(),
                number: final_.then_some(1),
                year: final_.then_some(2027),
                display_number: final_.then(|| "2027/00001".to_string()),
                customer_id: Uuid::now_v7(),
                customer_name: "Test Customer".to_string(),
                customer_type: "company".to_string(),
                customer_email: Some("customer@example.com".to_string()),
                invoice_date: "2027-01-15".parse().unwrap(),
                due_date: "2027-02-14".parse().unwrap(),
                language: "nl".to_string(),
                status: status.to_string(),
                credited_invoice_id: (kind == "credit_note").then(Uuid::now_v7),
                credited_invoice_display_number: None,
                quote_id: None,
                quote_display_number: None,
                sales_order_id: None,
                sales_order_display_number: None,
                structured_reference: final_.then(|| "+++202/7000/00122+++".to_string()),
                journal_entry_id: final_.then(Uuid::now_v7),
                journal_entry_display_number: None,
                notes: String::new(),
                finalized_at: final_.then_some(*TEST_TIME),
                created_by: "Test User".to_string(),
                created_at: *TEST_TIME,
                updated_at: *TEST_TIME,
                total_net: BigDecimal::from(100),
                total_vat: BigDecimal::from(21),
                total: BigDecimal::from(121),
                open_amount: final_.then(|| BigDecimal::from(121)),
                payment_status: final_.then(|| "open".to_string()),
                peppol_status: None,
                peppol_errors: Value::Array(Vec::new()),
                peppol_document_id: None,
                currency_code: "EUR".to_string(),
                currency_rate: BigDecimal::from(1),
                currency_rate_date: None,
                currency_rate_manual: false,
                total_net_company: None,
                total_vat_company: None,
                total_company: None,
                open_amount_company: None,
                company_currency: "EUR".into(),
            },
            lines: Vec::new(),
            vat_breakdown: Vec::new(),
            seller_copy: None,
            customer_copy: None,
            payments: Vec::new(),
        }
    }
}
