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
use crate::tenant::sales::model::{serialize_decimal, serialize_optional_decimal, serialize_price};
use crate::tenant::settlement::PaymentView;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

/// A purchase invoice or credit note with its supplier and totals, as lists
/// show it. For a final document the supplier name comes from its copy.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PurchaseInvoiceResolved {
    pub id: Uuid,
    /// invoice or credit_note.
    pub kind: String,
    pub number: Option<i32>,
    pub year: Option<i32>,
    /// `AAN/2027/00001` (the code of the purchase journal); none for a draft.
    pub display_number: Option<String>,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    /// The number the supplier gave the document.
    pub supplier_number: String,
    pub invoice_date: NaiveDate,
    pub due_date: NaiveDate,
    pub reverse_charge: bool,
    /// draft or final.
    pub status: String,
    pub credited_invoice_id: Option<Uuid>,
    pub credited_invoice_display_number: Option<String>,
    /// The purchase order the bill was made from or linked to.
    pub purchase_order_id: Option<Uuid>,
    /// `P2027/00001`.
    pub purchase_order_display_number: Option<String>,
    pub journal_entry_id: Option<Uuid>,
    pub journal_entry_display_number: Option<String>,
    /// The date of the accounting entry. Differs from the invoice date
    /// when the document was dated in a closed VAT period: it is then
    /// booked on the first open day, in the next return.
    pub booking_date: Option<NaiveDate>,
    pub notes: String,
    /// The structured communication the supplier asks (Peppol PaymentID
    /// or typed in): the communication of its payments.
    pub payment_reference: Option<String>,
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
    pub total_deductible_vat: BigDecimal,
    /// Net + VAT, also under reverse charge.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    /// What is owed to the supplier: `total`, or `total_net` under reverse
    /// charge.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_payable: BigDecimal,
    /// Final documents: what is still to be paid (or refunded).
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub open_amount: Option<BigDecimal>,
    /// Final documents: open, partial or paid.
    pub payment_status: Option<String>,
    /// Made from a document received over Peppol.
    pub peppol_received: bool,
    /// `total_payable` minus the payable amount of the received UBL, when
    /// they differ (a warning on the draft).
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub peppol_total_difference: Option<BigDecimal>,
    /// The payable amount of the received UBL.
    #[serde(skip)]
    pub peppol_ubl_total: Option<BigDecimal>,
    /// The document currency (ISO 4217; docs/currency.md).
    pub currency_code: String,
    /// Units of the document currency for one unit of the company
    /// currency; 1 in company currency.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub currency_rate: BigDecimal,
    /// The date of the rate from the rate table; none for a typed rate.
    pub currency_rate_date: Option<NaiveDate>,
    /// The rate was typed (agreed with the supplier).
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
    pub total_deductible_vat_company: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub total_company: Option<BigDecimal>,
    /// Final documents: the open amount in company currency.
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub open_amount_company: Option<BigDecimal>,
}

impl PurchaseInvoiceResolved {
    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }
}

/// A stored line, with a copy of its tax.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PurchaseLine {
    pub id: Uuid,
    pub line_no: i32,
    pub description: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub quantity: BigDecimal,
    #[serde(serialize_with = "serialize_price")]
    #[schema(value_type = String)]
    pub unit_price: BigDecimal,
    pub tax_id: Uuid,
    pub tax_label: String,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub vat_rate: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub deductible_percent: BigDecimal,
    pub expense_account_id: Uuid,
    /// Code and name of the expense account.
    pub expense_account: String,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub net: BigDecimal,
    /// The purchase order line the line bills.
    pub purchase_order_line_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PurchaseVatView {
    pub tax_id: Uuid,
    pub description: String,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub rate: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub base: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub vat: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub deductible_vat: BigDecimal,
}

/// An attached file, without its content.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct AttachmentInfo {
    pub id: Uuid,
    pub purchase_invoice_id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size: i32,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
}

/// An attached file with its content.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct AttachmentFile {
    pub purchase_invoice_id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

/// A purchase document with its lines, VAT per rate, attachments and, when
/// final, the copy of the supplier it was entered with.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PurchaseInvoiceFull {
    #[serde(flatten)]
    pub invoice: PurchaseInvoiceResolved,
    pub lines: Vec<PurchaseLine>,
    pub vat_breakdown: Vec<PurchaseVatView>,
    pub attachments: Vec<AttachmentInfo>,
    #[schema(value_type = Option<Object>)]
    pub supplier_copy: Option<Value>,
    /// Bank allocations of the document.
    pub payments: Vec<PaymentView>,
}

/// What a purchase document needs to know about its supplier.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct SupplierFacts {
    pub id: Uuid,
    pub name: String,
    pub is_supplier: bool,
    pub payment_days: Option<i32>,
    pub vat_number: Option<String>,
    pub expense_account_id: Option<Uuid>,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;

    pub fn test_purchase_invoice(kind: &str, status: &str) -> PurchaseInvoiceFull {
        let final_ = status == "final";
        PurchaseInvoiceFull {
            invoice: PurchaseInvoiceResolved {
                id: Uuid::now_v7(),
                kind: kind.to_string(),
                number: final_.then_some(1),
                year: final_.then_some(2027),
                display_number: final_.then(|| "AAN/2027/00001".to_string()),
                supplier_id: Uuid::now_v7(),
                supplier_name: "Test Supplier".to_string(),
                supplier_number: "F-123".to_string(),
                invoice_date: "2027-01-15".parse().unwrap(),
                due_date: "2027-02-14".parse().unwrap(),
                reverse_charge: false,
                status: status.to_string(),
                credited_invoice_id: (kind == "credit_note").then(Uuid::now_v7),
                credited_invoice_display_number: None,
                purchase_order_id: None,
                purchase_order_display_number: None,
                journal_entry_id: final_.then(Uuid::now_v7),
                journal_entry_display_number: None,
                booking_date: None,
                notes: String::new(),
                payment_reference: None,
                finalized_at: final_.then_some(*TEST_TIME),
                created_by: "Test User".to_string(),
                created_at: *TEST_TIME,
                updated_at: *TEST_TIME,
                total_net: BigDecimal::from(100),
                total_vat: BigDecimal::from(21),
                total_deductible_vat: BigDecimal::from(21),
                total: BigDecimal::from(121),
                total_payable: BigDecimal::from(121),
                open_amount: final_.then(|| BigDecimal::from(121)),
                payment_status: final_.then(|| "open".to_string()),
                peppol_received: false,
                peppol_total_difference: None,
                peppol_ubl_total: None,
                currency_code: "EUR".to_string(),
                currency_rate: BigDecimal::from(1),
                currency_rate_date: None,
                currency_rate_manual: false,
                total_net_company: None,
                total_vat_company: None,
                total_deductible_vat_company: None,
                total_company: None,
                open_amount_company: None,
            },
            lines: Vec::new(),
            vat_breakdown: Vec::new(),
            attachments: Vec::new(),
            supplier_copy: None,
            payments: Vec::new(),
        }
    }

    pub fn test_supplier() -> SupplierFacts {
        SupplierFacts {
            id: Uuid::now_v7(),
            name: "Test Supplier".to_string(),
            is_supplier: true,
            payment_days: Some(30),
            vat_number: Some("BE0123456749".to_string()),
            expense_account_id: Some(Uuid::now_v7()),
        }
    }
}
