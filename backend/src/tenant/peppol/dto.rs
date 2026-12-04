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

use crate::tenant::accounting_error::AccountingServiceError;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

pub const ID_INVALID: &str = "Hibás azonosító";

/// `{ id }` (also the query of `GET /xml`).
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema, utoipa::IntoParams)]
pub struct PeppolIdInput {
    #[serde(default)]
    pub id: String,
}

/// `{ customer_id }`.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct VerifyCustomerInput {
    #[serde(default)]
    pub customer_id: String,
}

/// `{ invoice_id }`.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct SendPeppolInput {
    #[serde(default)]
    pub invoice_id: String,
}

/// A uuid field, or the field error.
pub fn parse_id(field: &str, text: &str) -> Result<Uuid, AccountingServiceError> {
    text.trim()
        .parse()
        .map_err(|_| AccountingServiceError::Fields(json!({ field: ID_INVALID })))
}
