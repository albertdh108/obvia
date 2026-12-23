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

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use std::collections::BTreeMap;
use uuid::Uuid;

/// A return as stored.
#[derive(Clone, Debug, FromRow)]
pub struct VatReturnRow {
    pub id: Uuid,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub status: String,
    /// The country of the pack whose grids the return follows.
    pub country: String,
    pub grids: serde_json::Value,
    pub manual_grids: serde_json::Value,
    pub settlement_entry_id: Option<Uuid>,
    pub settlement_entry_display_number: Option<String>,
    pub closed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A return as the API shows it: the live sums while draft, the frozen
/// ones once closed. Amounts as text with two decimals; grids by their
/// number on the form ("00", "01", ..., "71" or "72").
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct VatReturnView {
    pub id: Uuid,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    /// draft | closed
    pub status: String,
    pub grids: BTreeMap<String, String>,
    /// The grids typed in, as stored (also a read-only one kept from an
    /// older form, e.g. Belgian grid 91).
    pub manual_grids: BTreeMap<String, String>,
    /// The country of the pack whose grids the return follows ("BE").
    pub country: String,
    /// The grids typed in on this return's form, from the pack version of
    /// its period: the screen shows these, the update is checked against
    /// them.
    pub manual_fields: Vec<crate::tenant::vat_return::pack::ManualField>,
    /// Grid 71: to pay to the State ("0.00" when there is a refund).
    pub total_due: String,
    /// Grid 72: owed by the State ("0.00" when there is something to pay).
    pub total_refund: String,
    /// Total VAT due, grid XX (54+55+56+57+61+63).
    pub total_xx: String,
    /// Total deductible VAT, grid YY (59+62+64).
    pub total_yy: String,
    /// What the books owe for the period: the credit balance of the VAT
    /// accounts up to the period end, without this return's settlement
    /// entry (negative: to recover). This is what the settlement books.
    pub ledger_balance: String,
    /// The balance of the return without the typed-in grids the
    /// settlement does not book (Belgium: 61 and 62; positive: to pay):
    /// what the ledger balance should be.
    pub return_balance: String,
    /// ledger_balance - return_balance. Not "0.00" when entries on the VAT
    /// accounts have no grids (manual entries) or grids that are not
    /// booked (Belgium: 61/62) are used.
    pub balance_difference: String,
    /// Posted sales and purchase entries of the period without grids
    /// (always 0 once closed); closing is refused while there are any.
    pub entries_without_grids: i64,
    pub settlement_entry_id: Option<Uuid>,
    pub settlement_entry_display_number: Option<String>,
    pub closed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A line behind a grid (drill-down).
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct GridLine {
    pub entry_id: Uuid,
    pub entry_display_number: Option<String>,
    pub entry_date: NaiveDate,
    /// invoice | credit_note | purchase_invoice | purchase_credit_note
    pub document_kind: Option<String>,
    pub document_id: Option<Uuid>,
    pub document_display_number: Option<String>,
    pub contact_name: Option<String>,
    /// Signed, as it counts in the grid.
    #[sqlx(skip)]
    pub amount: String,
    #[serde(skip)]
    #[sqlx(rename = "amount")]
    pub amount_value: BigDecimal,
}

/// A downloadable file.
#[derive(Clone, Debug, PartialEq)]
pub struct XmlFile {
    pub file_name: String,
    pub content: String,
}
