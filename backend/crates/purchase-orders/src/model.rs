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

//! What the purchase order routes answer. Every number is sent as text.
//! A receipt carries no price: the magazijnmedewerker works receipts
//! without seeing purchase prices (decision 31, as decision 26).

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use obvia::common::types::amount::serialize_money;
use obvia::tenant::sales::model::{serialize_decimal, serialize_optional_decimal, serialize_price};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// The purchase settings of the company.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PurchaseSettings {
    /// received or ordered: the bill control of goods.
    pub bill_policy: String,
    pub lock_confirmed: bool,
    pub approval_enabled: bool,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub approval_amount: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub price_tolerance_percent: BigDecimal,
    pub price_tolerance_block: bool,
    pub expense_account_id: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
}

/// An order (request for quotation or purchase order) as lists show it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OrderHead {
    pub id: Uuid,
    pub number: i32,
    pub year: i32,
    /// `P2027/00001`.
    pub display_number: String,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub supplier_email: Option<String>,
    pub order_date: NaiveDate,
    /// Expected arrival.
    pub planned_date: NaiveDate,
    pub vendor_reference: String,
    pub payment_days: Option<i32>,
    pub currency_code: String,
    /// Units of the order currency for one unit of the company currency;
    /// fixed when the order is confirmed (docs/currency.md).
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub currency_rate: BigDecimal,
    pub currency_rate_date: Option<NaiveDate>,
    pub currency_rate_manual: bool,
    pub language: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    /// draft (RFQ), sent (RFQ Sent), to_approve, purchase (Purchase
    /// Order), done (Locked), cancel.
    pub status: String,
    /// rfq (draft, sent, to approve), order (purchase, done) or cancel:
    /// the Requests for Quotation and Purchase Orders menus.
    pub stage: String,
    /// none, pending, partial or full (Odoo receipt_status).
    pub receipt_status: Option<String>,
    /// no, to_bill or billed (Odoo invoice_status).
    pub billing_status: String,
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
}

/// An order line with what is received and billed of it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OrderLine {
    pub id: Uuid,
    pub line_no: i32,
    pub product_id: Option<Uuid>,
    pub description: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub quantity: BigDecimal,
    #[serde(serialize_with = "serialize_price")]
    #[schema(value_type = String)]
    pub unit_price: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub discount_percent: BigDecimal,
    pub tax_id: Uuid,
    pub tax_label: String,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub vat_rate: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub net: BigDecimal,
    pub planned_date: NaiveDate,
    /// received or ordered.
    pub bill_policy: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub received: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub billed: BigDecimal,
    /// Odoo qty_to_invoice: negative when more is billed than received.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub to_bill: BigDecimal,
}

/// VAT per tax of an order.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OrderVat {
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
}

/// A receipt, return or bill of an order.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct LinkedDocument {
    pub id: Uuid,
    /// receipt, return, invoice or credit_note.
    pub kind: String,
    pub display_number: Option<String>,
    pub status: String,
    pub date: NaiveDate,
}

/// An order with its lines, VAT, receipts and bills.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct OrderFull {
    #[serde(flatten)]
    pub order: OrderHead,
    pub lines: Vec<OrderLine>,
    pub vat_breakdown: Vec<OrderVat>,
    pub receipts: Vec<LinkedDocument>,
    pub bills: Vec<LinkedDocument>,
    /// The order needs an approval before it is confirmed.
    pub approval_needed: bool,
}

/// A receipt or a return, without prices.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct ReceiptHead {
    pub id: Uuid,
    /// receipt or return.
    pub kind: String,
    /// `R2027/00001` (receipt) or `RR2027/00001` (return); none while ready.
    pub display_number: Option<String>,
    pub purchase_order_id: Uuid,
    pub order_display_number: String,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub origin_id: Option<Uuid>,
    pub origin_display_number: Option<String>,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub planned_date: NaiveDate,
    /// The day of validation; planned until then.
    pub done_date: NaiveDate,
    /// ready or done.
    pub status: String,
    pub notes: String,
    /// The agenda filter: `all`, or `all open` with ` today` and ` week`.
    pub agenda: String,
    pub validated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A line of a receipt or return, without prices.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct ReceiptLine {
    pub id: Uuid,
    pub line_no: i32,
    pub purchase_order_line_id: Uuid,
    pub origin_line_id: Option<Uuid>,
    pub product_id: Uuid,
    pub description: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub quantity: BigDecimal,
    /// Ordered on the order line.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub ordered: BigDecimal,
    /// At most this quantity: still to receive (receipt), still to send
    /// back of the received line (return).
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub open: BigDecimal,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ReceiptFull {
    #[serde(flatten)]
    pub receipt: ReceiptHead,
    pub lines: Vec<ReceiptLine>,
}

/// A vendor price (Odoo product.supplierinfo).
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct SupplierPrice {
    pub id: Uuid,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub product_id: Uuid,
    pub product_name: String,
    pub vendor_code: String,
    pub vendor_name: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub min_qty: BigDecimal,
    #[serde(serialize_with = "serialize_price")]
    #[schema(value_type = String)]
    pub price: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub discount_percent: BigDecimal,
    pub currency_code: String,
    pub date_start: Option<NaiveDate>,
    pub date_end: Option<NaiveDate>,
    pub delay_days: i32,
    pub sequence: i32,
    pub updated_at: DateTime<Utc>,
}

/// The price a new line of this supplier and product gets.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PriceProposal {
    #[serde(serialize_with = "serialize_price")]
    #[schema(value_type = String)]
    pub unit_price: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub discount_percent: BigDecimal,
    /// The order date plus the vendor's delay.
    pub planned_date: NaiveDate,
    /// The vendor price used; none: the product's cost.
    pub supplier_price_id: Option<Uuid>,
    /// The vendor's own name of the product, when it has one.
    pub description: Option<String>,
}

/// One line of a bill against its order line (the three-way match).
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct MatchLine {
    pub line_id: Uuid,
    pub line_no: i32,
    pub description: String,
    pub purchase_order_line_id: Option<Uuid>,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub billed_quantity: BigDecimal,
    #[serde(serialize_with = "serialize_price")]
    #[schema(value_type = String)]
    pub billed_price: BigDecimal,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub ordered: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub received: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub order_price: Option<BigDecimal>,
    pub bill_policy: Option<String>,
    /// More billed on the order line than received (received policy).
    pub over_received: bool,
    /// The bill price is outside the tolerance.
    pub price_off: bool,
    /// Why the price difference of the line could not be booked yet (the
    /// job tries again); none when booked or nothing to book.
    pub difference_error: Option<String>,
}

/// The three-way match of a bill.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct BillMatch {
    pub purchase_invoice_id: Uuid,
    pub purchase_order_id: Option<Uuid>,
    pub purchase_order_display_number: Option<String>,
    pub lines: Vec<MatchLine>,
}

/// The "to do" counts of the purchase app.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct OrderCounts {
    /// Orders waiting bills.
    pub to_bill: i64,
    /// Orders waiting for approval.
    pub to_approve: i64,
    /// Bill lines whose price difference could not be booked.
    pub price_differences: i64,
}

/// The "to do" count of the warehouse.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ReceiptCounts {
    /// Receipts and returns ready, planned today or earlier.
    pub ready: i64,
}

/// What the matching job did.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct MatchResult {
    /// Bill lines matched (fully or partly) to receipt layers.
    pub matched: usize,
    /// Price difference layers booked.
    pub booked: usize,
    /// Credit note lines that released (part of) a matched bill.
    pub released: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    out.push(k.clone());
                    keys(v, out);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| keys(v, out)),
            _ => {}
        }
    }

    /// Decision 31: the magazijnmedewerker works the receipts
    /// and sees no prices. Every receipt route answers with these types
    /// (or a message), so none may carry a price, cost, amount or total.
    #[test]
    fn receipts_carry_no_prices() {
        let now = Utc::now();
        let receipt = ReceiptFull {
            receipt: ReceiptHead {
                id: Uuid::nil(),
                kind: "receipt".into(),
                display_number: None,
                purchase_order_id: Uuid::nil(),
                order_display_number: "P2027/00001".into(),
                supplier_id: Uuid::nil(),
                supplier_name: "Leverancier BV".into(),
                origin_id: None,
                origin_display_number: None,
                warehouse_id: None,
                warehouse_name: None,
                planned_date: now.date_naive(),
                done_date: now.date_naive(),
                status: "ready".into(),
                notes: String::new(),
                agenda: "all".into(),
                validated_at: None,
                created_at: now,
                updated_at: now,
            },
            lines: vec![ReceiptLine {
                id: Uuid::nil(),
                line_no: 1,
                purchase_order_line_id: Uuid::nil(),
                origin_line_id: None,
                product_id: Uuid::nil(),
                description: "Bout".into(),
                quantity: BigDecimal::from(1),
                ordered: BigDecimal::from(1),
                open: BigDecimal::from(1),
            }],
        };
        let mut found = Vec::new();
        keys(&serde_json::to_value(&receipt).unwrap(), &mut found);
        keys(
            &serde_json::to_value(ReceiptCounts { ready: 1 }).unwrap(),
            &mut found,
        );
        assert!(found.len() > 20);
        for key in found {
            for word in ["price", "cost", "amount", "total", "net", "value", "vat"] {
                assert!(!key.contains(word), "{key}");
            }
        }
    }
}
