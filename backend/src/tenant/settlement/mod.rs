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

//! The settlement of final documents: the narrow interface between the
//! documents (sales and purchase invoices) and the bank reconciliation that
//! settles them (issue #10 part 3, `docs/architecture.md`, "Bank
//! reconciliation and the documents").
//!
//! | What | Owner |
//! |---|---|
//! | the amount to settle: the receivable or payable line of the posting | the document (`invoices`, `purchase_invoices`) |
//! | the outstanding balance: amount, credit notes of the group, allocations | the views `invoice_open_amounts` and `purchase_invoice_open_amounts` |
//! | the settlement: a bank allocation and its entry | `bank_statements` (and `obvia-payments` through `modules::hooks::BankMatching`) |
//! | the reversal of a settlement on a posted statement | `bank_statements` (a reversal entry) |
//!
//! The documents read their payments here, not in `bank_statements`, so a
//! document module does not depend on the bank and the bank does not
//! depend on a document module. Every function takes the caller's
//! connection, so it runs in the caller's transaction.

use crate::common::error::RepositoryResult;
use crate::common::types::amount::serialize_money;
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[cfg(test)]
mod db_tests;

/// A document that a bank allocation can settle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// A sales invoice or credit note (`invoices`).
    Sales,
    /// A purchase invoice or credit note (`purchase_invoices`).
    Purchase,
}

impl Settled {
    /// The column of `bank_allocations` that points to the document.
    fn allocation_column(self) -> &'static str {
        match self {
            Settled::Sales => "invoice_id",
            Settled::Purchase => "purchase_invoice_id",
        }
    }
}

/// A payment (allocation) of a document, as its view shows it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PaymentView {
    pub allocation_id: Uuid,
    pub statement_id: Uuid,
    pub statement_display_number: String,
    /// draft or posted.
    pub statement_status: String,
    pub entry_date: NaiveDate,
    /// Positive: money in; negative: money out.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
}

/// The payments of a document, oldest first.
pub async fn payments_on(
    conn: &mut PgConnection,
    document: Settled,
    document_id: Uuid,
) -> RepositoryResult<Vec<PaymentView>> {
    let column = document.allocation_column();
    Ok(
        sqlx::query_as::<_, PaymentView>(sqlx::AssertSqlSafe(format!(
            "SELECT a.id as allocation_id, s.id as statement_id,
             j.code || '/' || s.year || '/' || lpad(s.sequence::TEXT, greatest(3, length(s.sequence::TEXT)), '0')
                 as statement_display_number,
             s.status as statement_status, l.entry_date, a.amount
         FROM bank_allocations a
         JOIN bank_statement_lines l ON l.id = a.line_id
         JOIN bank_statements s ON s.id = l.statement_id
         JOIN accounting_journals j ON j.id = s.journal_id
         WHERE a.{column} = $1
         ORDER BY l.entry_date, a.created_at"
        )))
        .bind(document_id)
        .fetch_all(&mut *conn)
        .await?,
    )
}
