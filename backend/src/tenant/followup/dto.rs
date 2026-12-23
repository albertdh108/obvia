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

//! What the client sends to the follow-up routes.

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct OverviewQuery {
    /// action, overdue, excluded, none or all; empty: action, overdue and
    /// excluded.
    pub status: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct UuidQuery {
    pub uuid: Uuid,
}

/// "Send by e-mail" or "Print" of a customer's follow-up.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SendInput {
    pub customer_id: Uuid,
    /// email or letter.
    pub channel: String,
    /// Another address than the customer's.
    #[serde(default)]
    pub to: Option<String>,
}

/// "Do it later": the next reminder on this date (none: now).
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct PostponeInput {
    pub customer_id: Uuid,
    pub until: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ExcludeInput {
    pub customer_id: Uuid,
    pub excluded: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct NoteInput {
    pub customer_id: Uuid,
    pub note: String,
}

/// Block (disputed) or release an item.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct BlockInput {
    /// invoice or opening_item.
    pub target: String,
    pub id: Uuid,
    pub blocked: bool,
    #[serde(default)]
    pub note: String,
}

/// A draft sales invoice with the interest and indemnity of today.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct InterestInvoiceInput {
    pub customer_id: Uuid,
    /// The tax of the lines (interest and indemnity are usually outside
    /// the scope of VAT).
    pub tax_id: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LevelInputDto {
    pub id: Option<Uuid>,
    pub days: i32,
    pub send_email: bool,
    pub print_letter: bool,
    pub automatic: bool,
    pub add_interest: bool,
    #[schema(value_type = Object)]
    pub names: Value,
    #[schema(value_type = Object)]
    pub texts: Value,
}

/// The levels in order; levels left out are removed.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LevelsInput {
    pub levels: Vec<LevelInputDto>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettingsInput {
    pub automatic: bool,
    /// Text with a dot, e.g. "0.10".
    pub tolerance: String,
    pub consumer_damages_clause: bool,
}
