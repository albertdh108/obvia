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
pub struct Journal {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// sale | purchase | financial | miscellaneous
    pub journal_type: String,
    /// Bank or cash account of a financial journal.
    pub account_id: Option<Uuid>,
    /// IBAN of the own bank account (financial journals).
    #[builder(default)]
    pub iban: Option<String>,
    pub is_active: bool,
    pub created_by_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct JournalResolved {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub journal_type: String,
    pub account_id: Option<Uuid>,
    pub account_code: Option<String>,
    pub account_name: Option<String>,
    pub iban: Option<String>,
    pub is_active: bool,
    pub created_by_id: Uuid,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Result of creating the standard journals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CreateDefaultsResult {
    pub added: u64,
}

/// A journal to create with the standard journals.
#[derive(Debug, Clone, PartialEq)]
pub struct NewJournal {
    pub code: String,
    pub name: String,
    pub journal_type: String,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;

    pub fn test_journal(code: &str, journal_type: &str) -> Journal {
        JournalBuilder::default()
            .id(Uuid::now_v7())
            .code(code.to_string())
            .name(format!("Journal {code}"))
            .journal_type(journal_type.to_string())
            .account_id(None)
            .is_active(true)
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .build()
            .unwrap()
    }
}
