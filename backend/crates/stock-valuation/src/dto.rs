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

//! What the client sends to the stock valuation routes. Amounts come as
//! text (a decimal comma is accepted).

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct AsOfQuery {
    /// The day of the report; empty: today.
    pub date: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct LayersQuery {
    pub product_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct UuidQuery {
    pub uuid: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettingsInput {
    pub start_date: Option<NaiveDate>,
    pub journal_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct CategoryInput {
    pub id: Option<Uuid>,
    pub name: String,
    /// fifo, average or standard.
    pub cost_method: String,
    /// perpetual (automated) or periodic (manual).
    pub valuation: String,
    pub stock_account_id: Option<Uuid>,
    pub input_account_id: Option<Uuid>,
    pub output_account_id: Option<Uuid>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ProductInput {
    pub product_id: Uuid,
    pub category_id: Option<Uuid>,
    /// The standard price (standard method only).
    pub cost: String,
    pub weight: String,
    pub volume: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct OpeningLineInput {
    pub product_id: Uuid,
    pub quantity: String,
    pub unit_cost: String,
}

/// The opening stock: a layer per product on the start date.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct OpeningInput {
    pub lines: Vec<OpeningLineInput>,
    /// Book stock against stock input (automated categories); off when
    /// the stock account already holds the opening balance.
    #[serde(default)]
    pub book: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct PriceDifferenceInput {
    /// The incoming layer (the receipt).
    pub layer_id: Uuid,
    /// The unit price on the vendor bill.
    pub unit_cost: String,
    pub purchase_invoice_id: Option<Uuid>,
    pub date: NaiveDate,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LandedCostLineInput {
    pub description: String,
    pub amount: String,
    pub split_method: String,
    pub account_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LandedCostInput {
    pub id: Option<Uuid>,
    pub cost_date: NaiveDate,
    #[serde(default)]
    pub description: String,
    pub purchase_invoice_id: Option<Uuid>,
    pub lines: Vec<LandedCostLineInput>,
    /// The incoming movements (receipts).
    pub receipts: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ClosingInput {
    pub date: NaiveDate,
}
