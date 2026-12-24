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

//! Partner reports of the receivable and payable accounts, as in Odoo's
//! Accounting > Reporting: the "Aged Receivable" and "Aged Payable" (open
//! items per partner on a date, by days past the due date: Not due, 1-30,
//! 31-60, 61-90, 91-120, Older) and the "Partner Ledger" (the movements on
//! those accounts per partner with a running balance). Functions 3.4 of
//! the functional decomposition; docs/followup.md.
//!
//! The open items are the documents (invoices with their credit notes,
//! purchase invoices, opening items) less what the bank matched up to the
//! date, plus the bank lines booked straight to the account. What the
//! ledger holds beyond that (manual entries) comes as "other entries", so
//! the totals always equal the receivable and payable accounts of the
//! trial balance. Read-only; permissions of `accounting_reports`.

pub mod aging;
pub mod export;
pub mod handler;
pub mod model;
pub mod repository;
pub mod routes;

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::aged,
    crate::handler::aged_csv,
    crate::handler::aged_pdf,
    crate::handler::partner_ledger,
    crate::handler::partner_ledger_csv,
    crate::handler::partner_ledger_pdf,
))]
pub struct ApiDoc;
