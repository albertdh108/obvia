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

//! What the stock valuation routes answer.

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Settings {
    /// Movements from this day on are valued; empty: valuation off.
    pub start_date: Option<NaiveDate>,
    pub journal_id: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
    /// Movements since the start not yet valued.
    pub pending_movements: i64,
    /// Layers of automated categories waiting for an entry (no open
    /// fiscal year for their date).
    pub waiting_entries: i64,
    /// Whether layers exist (the start date no longer changes).
    pub has_layers: bool,
    /// The accounts the country pack suggests (codes).
    #[schema(value_type = Option<Object>)]
    pub suggested_accounts: Option<crate::countries::valuation::StockAccounts>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    pub cost_method: String,
    pub valuation: String,
    pub stock_account_id: Option<Uuid>,
    pub input_account_id: Option<Uuid>,
    pub output_account_id: Option<Uuid>,
    pub is_default: bool,
    pub product_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct ProductValuation {
    pub product_id: Uuid,
    pub product_name: String,
    pub category_id: Option<Uuid>,
    pub category_name: Option<String>,
    pub cost_method: Option<String>,
    pub cost: BigDecimal,
    pub weight: BigDecimal,
    pub volume: BigDecimal,
    /// On hand by the layers.
    pub quantity: BigDecimal,
    pub value: BigDecimal,
    /// On hand by the stock records (all warehouses).
    pub on_hand: BigDecimal,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct LayerRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub warehouse_name: Option<String>,
    pub movement_id: Option<Uuid>,
    pub parent_id: Option<Uuid>,
    pub kind: String,
    pub layer_date: NaiveDate,
    pub quantity: BigDecimal,
    pub unit_cost: BigDecimal,
    pub value: BigDecimal,
    pub remaining_qty: BigDecimal,
    pub remaining_value: BigDecimal,
    pub description: String,
    pub needs_entry: bool,
    pub entry_id: Option<Uuid>,
    pub entry_number: Option<String>,
    pub landed_cost_id: Option<Uuid>,
}

/// A receipt a landed cost can go to: an incoming layer.
#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct Receipt {
    pub movement_id: Uuid,
    pub layer_id: Uuid,
    pub layer_date: NaiveDate,
    pub product_id: Uuid,
    pub product_name: String,
    pub warehouse_name: Option<String>,
    pub quantity: BigDecimal,
    pub remaining_qty: BigDecimal,
    pub value: BigDecimal,
    pub cost_method: String,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct LandedCostHead {
    pub id: Uuid,
    pub number: Option<String>,
    pub cost_date: NaiveDate,
    pub status: String,
    pub description: String,
    pub purchase_invoice_id: Option<Uuid>,
    pub purchase_invoice_number: Option<String>,
    pub entry_id: Option<Uuid>,
    pub amount_total: BigDecimal,
    pub receipt_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct LandedCostLine {
    pub id: Uuid,
    pub line_no: i32,
    pub description: String,
    pub amount: BigDecimal,
    pub split_method: String,
    pub account_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct Adjustment {
    pub cost_line_id: Uuid,
    pub cost_line: String,
    pub movement_id: Uuid,
    pub product_name: String,
    pub quantity: BigDecimal,
    pub weight: BigDecimal,
    pub volume: BigDecimal,
    pub former_cost: BigDecimal,
    pub additional_cost: BigDecimal,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LandedCost {
    #[serde(flatten)]
    pub head: LandedCostHead,
    pub lines: Vec<LandedCostLine>,
    pub receipts: Vec<Receipt>,
    /// The split: computed for a draft, as validated otherwise.
    pub adjustments: Vec<Adjustment>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LocationValue {
    pub warehouse_name: String,
    pub quantity: BigDecimal,
    pub value: BigDecimal,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ReportRow {
    pub product_id: Uuid,
    pub product_name: String,
    pub category_name: String,
    pub cost_method: String,
    pub valuation: String,
    pub quantity: BigDecimal,
    pub value: BigDecimal,
    pub unit_value: BigDecimal,
    /// The physical stock on that day (the movements), when it differs
    /// from the layers.
    pub stock_quantity: BigDecimal,
    pub locations: Vec<LocationValue>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct CategoryTotal {
    pub name: String,
    pub valuation: String,
    pub value: BigDecimal,
}

/// A stock account against the valuation of the categories using it.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Reconciliation {
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub book_balance: BigDecimal,
    pub valuation: BigDecimal,
    pub difference: BigDecimal,
    /// Manual (periodic) valuation: the account follows only at the
    /// closing entries.
    pub periodic: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ValuationReport {
    pub as_of: NaiveDate,
    pub start_date: Option<NaiveDate>,
    pub rows: Vec<ReportRow>,
    pub categories: Vec<CategoryTotal>,
    pub total: BigDecimal,
    pub accounts: Vec<Reconciliation>,
    /// Codes: not_started, pending_movements, waiting_entries,
    /// accounts_differ, quantity_differs, failures.
    pub warnings: Vec<String>,
    pub pending_movements: i64,
    pub waiting_entries: i64,
    /// What the valuation could not do, with the reason.
    pub failures: Vec<ValuationFailure>,
}

/// A movement not valued or an entry not posted, with the reason.
#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct ValuationFailure {
    /// movement or entry.
    pub kind: String,
    pub product_name: String,
    pub date: NaiveDate,
    pub error: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct OpeningProposal {
    pub product_id: Uuid,
    pub product_name: String,
    /// On hand on the start date (stock now minus the movements since).
    pub quantity: BigDecimal,
    pub cost: BigDecimal,
    pub already_opened: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Closing {
    pub closing_date: NaiveDate,
    pub stock_value: BigDecimal,
    pub booked_before: BigDecimal,
    pub entry_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct RunResult {
    pub valued: usize,
    pub posted: usize,
    pub waiting: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct TodoCount {
    pub pending_movements: i64,
    pub waiting_entries: i64,
    /// Movements that could not be valued and entries that could not be
    /// posted (the reasons are on the report).
    pub failed: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Created {
    pub id: Option<Uuid>,
}
