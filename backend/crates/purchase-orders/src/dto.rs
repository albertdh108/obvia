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

//! What the client sends to the purchase order routes. Quantities, prices
//! and percentages come as text (a decimal comma is accepted).

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct UuidQuery {
    pub uuid: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

/// `{ id, updated_at }`: the change applies only to the version read.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct VersionInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct OrderLineInput {
    #[serde(default)]
    pub product_id: Option<Uuid>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub quantity: String,
    /// Excl. VAT, at most four decimals; empty: the vendor price (or the
    /// product's cost).
    #[serde(default)]
    pub unit_price: String,
    /// Empty: the vendor price's discount, else 0.
    #[serde(default)]
    pub discount_percent: String,
    /// Empty: the product's tax.
    #[serde(default)]
    pub tax_id: Option<Uuid>,
    /// Empty: the order's expected arrival (or the vendor's delay).
    #[serde(default)]
    pub planned_date: Option<NaiveDate>,
    /// received or ordered; empty: the settings' (goods), ordered (other).
    #[serde(default)]
    pub bill_policy: String,
}

/// A request for quotation as the client sends it.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct OrderInput {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub supplier_id: Uuid,
    /// Empty: today.
    #[serde(default)]
    pub order_date: Option<NaiveDate>,
    /// Empty: the order date.
    #[serde(default)]
    pub planned_date: Option<NaiveDate>,
    #[serde(default)]
    pub vendor_reference: String,
    /// Payment term in days; empty: the supplier's.
    #[serde(default)]
    pub payment_days: Option<i32>,
    /// Empty: the supplier's language, else the company's.
    #[serde(default)]
    pub language: String,
    /// Empty: the only active warehouse, if there is one.
    #[serde(default)]
    pub warehouse_id: Option<Uuid>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub lines: Vec<OrderLineInput>,
    /// ISO 4217 code of the order currency; empty: unchanged (a new order:
    /// the company currency). Added in 0.38 (docs/currency.md).
    #[serde(default)]
    pub currency_code: String,
    /// A rate agreed with the supplier; empty: the rate of the table.
    #[serde(default)]
    pub currency_rate: String,
}

/// `{ id, to }`: e-mail the request for quotation or the order; `to`
/// empty: the supplier's address.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SendInput {
    pub id: Uuid,
    #[serde(default)]
    pub to: String,
}

/// `{ id, warehouse_id }`: a receipt of what is still to receive.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ToReceiptInput {
    pub id: Uuid,
    #[serde(default)]
    pub warehouse_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ReceiptLineInput {
    pub id: Uuid,
    pub quantity: String,
}

/// A ready receipt or return: warehouse, planned day, notes, quantities.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ReceiptInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub warehouse_id: Option<Uuid>,
    pub planned_date: NaiveDate,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub lines: Vec<ReceiptLineInput>,
}

/// `{ id, updated_at, backorder }`: validate a ready receipt or return;
/// `backorder` false: what is not received is not expected any more
/// (Odoo "No Backorder").
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ValidateInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    #[serde(default = "yes")]
    pub backorder: bool,
}

fn yes() -> bool {
    true
}

/// A bill line and the order line it bills (none: unlinked).
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LinkLineInput {
    pub line_id: Uuid,
    #[serde(default)]
    pub purchase_order_line_id: Option<Uuid>,
}

/// Link a draft bill (entered by hand or received over Peppol) to the
/// lines of a purchase order.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LinkBillInput {
    pub purchase_order_id: Uuid,
    pub purchase_invoice_id: Uuid,
    pub lines: Vec<LinkLineInput>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct PriceQuery {
    pub supplier_id: Uuid,
    pub product_id: Uuid,
    /// Empty: 1.
    pub quantity: Option<String>,
    /// The order date; empty: today.
    pub date: Option<NaiveDate>,
    /// The order currency; empty: the company's (docs/currency.md).
    #[serde(default)]
    pub currency_code: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct PricesQuery {
    pub supplier_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SupplierPriceInput {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub supplier_id: Uuid,
    pub product_id: Uuid,
    #[serde(default)]
    pub vendor_code: String,
    #[serde(default)]
    pub vendor_name: String,
    #[serde(default)]
    pub min_qty: String,
    pub price: String,
    #[serde(default)]
    pub discount_percent: String,
    #[serde(default)]
    pub date_start: Option<NaiveDate>,
    #[serde(default)]
    pub date_end: Option<NaiveDate>,
    #[serde(default)]
    pub delay_days: Option<i32>,
    #[serde(default)]
    pub sequence: Option<i32>,
    /// The currency of the price; empty: the company's.
    #[serde(default)]
    pub currency_code: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettingsInput {
    pub bill_policy: String,
    pub lock_confirmed: bool,
    pub approval_enabled: bool,
    pub approval_amount: String,
    pub price_tolerance_percent: String,
    pub price_tolerance_block: bool,
    #[serde(default)]
    pub expense_account_id: Option<Uuid>,
}
