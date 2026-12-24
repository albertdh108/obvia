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

//! What the client sends to the asset routes. Amounts come as text.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct UuidQuery {
    pub uuid: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    /// draft, open, paused, close, cancelled; empty: all.
    pub status: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct RegisterQuery {
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LineInput {
    /// The purchase invoice line.
    pub line_id: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettingsInput {
    pub expense_threshold: String,
    pub auto_post: bool,
    pub journal_id: Option<Uuid>,
    pub gain_account_id: Option<Uuid>,
    pub loss_account_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ModelInput {
    pub id: Option<Uuid>,
    pub name: String,
    pub method: String,
    pub method_number: i32,
    pub method_period: i32,
    pub degressive_factor: String,
    pub prorata: String,
    pub asset_account_id: Uuid,
    pub depreciation_account_id: Uuid,
    pub expense_account_id: Uuid,
    pub journal_id: Option<Uuid>,
    #[serde(default)]
    pub auto_create: bool,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TemplateInput {
    /// The key of a model the country pack suggests.
    pub key: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct AssetInput {
    pub id: Option<Uuid>,
    pub name: String,
    pub model_id: Option<Uuid>,
    pub acquisition_date: NaiveDate,
    pub prorata_date: Option<NaiveDate>,
    pub original_value: String,
    #[serde(default)]
    pub salvage_value: String,
    #[serde(default)]
    pub already_depreciated: String,
    /// Required with an amount already depreciated: the last day it covers.
    #[serde(default)]
    pub depreciated_until: Option<NaiveDate>,
    pub method: String,
    pub method_number: i32,
    pub method_period: i32,
    #[serde(default)]
    pub degressive_factor: String,
    pub prorata: String,
    pub asset_account_id: Uuid,
    pub depreciation_account_id: Uuid,
    pub expense_account_id: Uuid,
    pub journal_id: Option<Uuid>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct FromPurchaseInput {
    pub line_id: Uuid,
    pub model_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct DateInput {
    pub id: Uuid,
    pub date: NaiveDate,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct PostUntilInput {
    /// One asset; none: every running asset.
    pub id: Option<Uuid>,
    pub date: NaiveDate,
}

/// Sell or dispose (Odoo: "Sell or Dispose").
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct DisposeInput {
    pub id: Uuid,
    pub date: NaiveDate,
    /// sold or disposed.
    pub kind: String,
    #[serde(default)]
    pub sale_amount: String,
    /// The account the sales invoice line credited (default: the asset
    /// account).
    pub sale_account_id: Option<Uuid>,
    pub sale_invoice_id: Option<Uuid>,
}

/// Modify (re-evaluation): a new book value and duration from a date.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ModifyInput {
    pub id: Uuid,
    pub date: NaiveDate,
    pub new_value: String,
    /// The new duration in periods, from the start.
    pub method_number: i32,
    /// For an increase: the account credited (e.g. a revaluation surplus).
    pub counter_account_id: Option<Uuid>,
    #[serde(default)]
    pub note: String,
}
