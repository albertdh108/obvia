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

//! What the asset routes answer.

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AssetSettings {
    pub expense_threshold: BigDecimal,
    pub auto_post: bool,
    pub journal_id: Option<Uuid>,
    pub gain_account_id: Option<Uuid>,
    pub loss_account_id: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
    /// The models the country pack suggests (account codes).
    #[schema(value_type = Vec<Object>)]
    pub templates: Vec<crate::countries::valuation::ModelTemplate>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct AssetModel {
    pub id: Uuid,
    pub name: String,
    pub method: String,
    pub method_number: i32,
    pub method_period: i32,
    pub degressive_factor: BigDecimal,
    pub prorata: String,
    pub asset_account_id: Uuid,
    pub depreciation_account_id: Uuid,
    pub expense_account_id: Uuid,
    pub journal_id: Option<Uuid>,
    pub auto_create: bool,
    pub active: bool,
    pub asset_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct AssetRow {
    pub id: Uuid,
    pub name: String,
    pub model_name: Option<String>,
    pub status: String,
    pub disposal: Option<String>,
    pub acquisition_date: NaiveDate,
    pub original_value: BigDecimal,
    /// Depreciation posted (and before Obvia).
    pub depreciated: BigDecimal,
    pub book_value: BigDecimal,
    /// The next depreciation line not posted.
    pub next_date: Option<NaiveDate>,
    pub next_amount: Option<BigDecimal>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct AssetHead {
    pub id: Uuid,
    pub name: String,
    pub model_id: Option<Uuid>,
    pub status: String,
    pub disposal: Option<String>,
    pub acquisition_date: NaiveDate,
    pub prorata_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub original_value: BigDecimal,
    pub salvage_value: BigDecimal,
    pub already_depreciated: BigDecimal,
    /// The last day the depreciation taken over covers.
    pub depreciated_until: Option<NaiveDate>,
    pub method: String,
    pub method_number: i32,
    pub method_period: i32,
    pub degressive_factor: BigDecimal,
    pub prorata: String,
    pub asset_account_id: Uuid,
    pub depreciation_account_id: Uuid,
    pub expense_account_id: Uuid,
    pub journal_id: Option<Uuid>,
    pub purchase_invoice_id: Option<Uuid>,
    pub purchase_invoice_line_id: Option<Uuid>,
    pub paused_on: Option<NaiveDate>,
    pub resumed_on: Option<NaiveDate>,
    pub paused_days: i32,
    pub disposal_date: Option<NaiveDate>,
    pub sale_amount: Option<BigDecimal>,
    pub sale_account_id: Option<Uuid>,
    pub sale_invoice_id: Option<Uuid>,
    pub disposal_entry_id: Option<Uuid>,
    pub note: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct BoardLine {
    pub line_no: i32,
    pub period_start: NaiveDate,
    pub line_date: NaiveDate,
    pub amount: BigDecimal,
    /// Depreciated after this line, and the book value.
    pub cumulative: BigDecimal,
    pub book_value: BigDecimal,
    pub entry_id: Option<Uuid>,
    pub entry_number: Option<String>,
}

#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct Modification {
    pub modify_date: NaiveDate,
    pub kind: String,
    pub old_value: Option<BigDecimal>,
    pub new_value: Option<BigDecimal>,
    pub old_end_date: Option<NaiveDate>,
    pub new_end_date: Option<NaiveDate>,
    pub entry_id: Option<Uuid>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Asset {
    #[serde(flatten)]
    pub head: AssetHead,
    pub depreciated: BigDecimal,
    pub book_value: BigDecimal,
    /// The board: as stored once confirmed, computed for a draft.
    pub lines: Vec<BoardLine>,
    pub modifications: Vec<Modification>,
    /// Rules of the country pack the asset breaks (shown on a draft,
    /// refused at confirmation).
    pub rule_problems: Vec<String>,
}

/// A line of a final purchase invoice on the asset account of a model,
/// without an asset yet.
#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
pub struct PurchaseCandidate {
    pub line_id: Uuid,
    pub purchase_invoice_id: Uuid,
    pub supplier_number: String,
    pub supplier_name: String,
    pub invoice_date: NaiveDate,
    pub description: String,
    pub value: BigDecimal,
    pub account_code: String,
    pub model_id: Uuid,
    pub model_name: String,
    pub below_threshold: bool,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct RegisterAmounts {
    pub gross_start: BigDecimal,
    pub additions: BigDecimal,
    pub disposals: BigDecimal,
    pub gross_end: BigDecimal,
    pub depreciation_start: BigDecimal,
    pub depreciation_year: BigDecimal,
    pub depreciation_removed: BigDecimal,
    pub depreciation_end: BigDecimal,
    pub book_end: BigDecimal,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct RegisterRow {
    pub asset_id: Uuid,
    pub name: String,
    pub model_name: String,
    pub acquisition_date: NaiveDate,
    pub status: String,
    #[serde(flatten)]
    pub amounts: RegisterAmounts,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Register {
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub rows: Vec<RegisterRow>,
    pub total: RegisterAmounts,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AssetTodo {
    pub to_confirm: i64,
    pub due_lines: i64,
    pub purchase_lines: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct PostResult {
    pub posted: usize,
    /// Assets whose due lines wait: a closed VAT period or no open fiscal
    /// year.
    pub blocked: Vec<String>,
}
