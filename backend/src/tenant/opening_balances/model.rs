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
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// A line of the opening balance as shown.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OpeningBalanceLine {
    pub id: Uuid,
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub contact_id: Option<Uuid>,
    pub contact_name: Option<String>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub credit: BigDecimal,
    pub document_number: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub payment_reference: Option<String>,
    /// An open item in another currency: its code. Added in 0.38.
    #[sqlx(default)]
    pub currency_code: Option<String>,
    /// The amount open in that currency. Added in 0.38.
    #[sqlx(default)]
    #[schema(value_type = Option<String>)]
    #[serde(serialize_with = "crate::common::types::amount::serialize_optional_money")]
    pub amount_currency: Option<BigDecimal>,
}

impl OpeningBalanceLine {
    /// The currency of an open item, as the line input carries it.
    pub fn currency(
        &self,
    ) -> Option<crate::tenant::journal_entries::dto::user_input::LineCurrency> {
        match (&self.currency_code, &self.amount_currency) {
            (Some(code), Some(amount)) => Some(
                crate::tenant::journal_entries::dto::user_input::LineCurrency {
                    code: code.clone(),
                    amount: amount.clone(),
                },
            ),
            _ => None,
        }
    }
}

/// The fiscal year of an opening balance.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct OpeningYear {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub status: String,
    /// No fiscal year starts before it.
    pub is_first: bool,
}

/// The opening balance record (without lines).
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct OpeningHeader {
    pub id: Uuid,
    pub status: String,
    pub entry_id: Option<Uuid>,
    pub entry_display_number: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// What the repository reads for one fiscal year.
#[derive(Clone, Debug, PartialEq)]
pub struct OpeningState {
    pub year: OpeningYear,
    pub header: Option<OpeningHeader>,
    pub lines: Vec<OpeningBalanceLine>,
}

/// `GET /get` and the answer of save and post.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct OpeningBalanceView {
    pub id: Option<Uuid>,
    /// draft | posted | null (none yet)
    pub status: Option<String>,
    pub entry_id: Option<Uuid>,
    pub entry_display_number: Option<String>,
    /// Whether the opening balance can still be entered.
    pub allowed: bool,
    /// Why not (translated).
    pub reason: Option<String>,
    pub lines: Vec<OpeningBalanceLine>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_credit: BigDecimal,
    pub updated_at: Option<DateTime<Utc>>,
}

/// A line read from a CSV file (not saved).
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ImportedLine {
    pub account_code: String,
    pub contact_id: Option<Uuid>,
    pub contact_name: Option<String>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub credit: BigDecimal,
    pub document_number: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub payment_reference: Option<String>,
}

/// A line of the file that could not be read.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ImportError {
    /// Line number in the file (1 = first line).
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ImportResult {
    pub lines: Vec<ImportedLine>,
    pub errors: Vec<ImportError>,
    /// The separator used: given, or detected (`;`, `,` or a tab).
    pub separator: String,
    /// Whether the first line was read as a header and skipped.
    pub header: bool,
}

/// An open item of a posted opening balance.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OpenItem {
    pub id: Uuid,
    pub account_code: String,
    pub contact_id: Uuid,
    pub contact_name: String,
    pub document_number: String,
    pub document_date: NaiveDate,
    pub due_date: NaiveDate,
    pub payment_reference: Option<String>,
    /// Paid by money in (a receivable); otherwise by money out.
    pub incoming: bool,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub amount: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub open_amount: BigDecimal,
    /// open | partial | paid
    pub payment_status: String,
}

/// A contact the import can find (by VAT number or exact name).
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct ImportContact {
    pub id: Uuid,
    pub name: String,
    pub vat_number: Option<String>,
}

/// An account by code, with whether it can be booked on.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct CodeAccount {
    pub id: Uuid,
    pub code: String,
    pub usable: bool,
}

pub const NOT_FIRST_YEAR: &str = "Nyitómérleg csak az első üzleti évben vihető fel; a későbbi évek nyitó tételét a zárás könyveli";
pub const ALREADY_POSTED: &str = "A nyitómérleg már könyvelve van";
pub use crate::tenant::journal_entries::service::CLOSED_FISCAL_YEAR;

impl OpeningState {
    /// Why the opening balance can no longer be entered, if so.
    pub fn refusal(&self) -> Option<&'static str> {
        if self.header.as_ref().is_some_and(|h| h.status == "posted") {
            Some(ALREADY_POSTED)
        } else if !self.year.is_first {
            Some(NOT_FIRST_YEAR)
        } else if self.year.status != "open" {
            Some(CLOSED_FISCAL_YEAR)
        } else {
            None
        }
    }
}
