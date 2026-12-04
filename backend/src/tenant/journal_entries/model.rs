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

use crate::common::types::serialize_money;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use derive_builder::Builder;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct JournalEntry {
    pub id: Uuid,
    pub journal_id: Uuid,
    pub fiscal_year_id: Uuid,
    /// Given at posting; drafts have none.
    pub number: Option<i32>,
    pub entry_date: NaiveDate,
    pub description: String,
    /// draft | posted
    pub status: String,
    pub reversal_of_id: Option<Uuid>,
    pub posted_at: Option<DateTime<Utc>>,
    pub posted_by_id: Option<Uuid>,
    pub created_by_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl JournalEntry {
    pub fn is_posted(&self) -> bool {
        self.status == "posted"
    }
}

/// An entry with names and totals, as listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct JournalEntryResolved {
    pub id: Uuid,
    pub journal_id: Uuid,
    pub journal_code: String,
    pub journal_name: String,
    pub fiscal_year_id: Uuid,
    pub fiscal_year_name: String,
    pub number: Option<i32>,
    /// e.g. VER/2027/00001; none for drafts
    pub display_number: Option<String>,
    pub entry_date: NaiveDate,
    pub description: String,
    pub status: String,
    pub reversal_of_id: Option<Uuid>,
    pub reversed_by_id: Option<Uuid>,
    pub posted_at: Option<DateTime<Utc>>,
    pub posted_by: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_credit: BigDecimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct JournalEntryLineResolved {
    pub id: Uuid,
    pub line_no: i32,
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub description: String,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub credit: BigDecimal,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
}

/// An entry with its lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct JournalEntryFull {
    #[serde(flatten)]
    pub entry: JournalEntryResolved,
    pub lines: Vec<JournalEntryLineResolved>,
}
