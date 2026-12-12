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

use chrono::{DateTime, Utc};
use derive_builder::Builder;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct Account {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub allows_posting: bool,
    pub is_active: bool,
    /// Box of fiche 281.50 (2060-2063) for costs booked on this account.
    #[builder(default)]
    #[sqlx(default)]
    pub fiche_28150_box: Option<String>,
    /// The code of the account in a reference scheme of the country pack
    /// (`CountryPack::account_reference_scheme`, e.g. RGS in the
    /// Netherlands); filled by the chart template, changeable by the user.
    #[builder(default)]
    #[sqlx(default)]
    pub reference_code: Option<String>,
    pub created_by_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct AccountResolved {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub allows_posting: bool,
    pub is_active: bool,
    /// Box of fiche 281.50 (2060-2063) for costs booked on this account.
    #[builder(default)]
    #[sqlx(default)]
    pub fiche_28150_box: Option<String>,
    /// The code of the account in a reference scheme of the country pack
    /// (`CountryPack::account_reference_scheme`, e.g. RGS in the
    /// Netherlands); filled by the chart template, changeable by the user.
    #[builder(default)]
    #[sqlx(default)]
    pub reference_code: Option<String>,
    pub created_by_id: Uuid,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Result of loading a chart of accounts template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LoadTemplateResult {
    pub added: u64,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;

    pub fn test_account(code: &str) -> Account {
        AccountBuilder::default()
            .id(Uuid::now_v7())
            .code(code.to_string())
            .name(format!("Account {code}"))
            .allows_posting(true)
            .is_active(true)
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .build()
            .unwrap()
    }
}
