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

//! Supplier payments and batch payments with a SEPA credit transfer file
//! (docs/payments.md). The flow and names follow Odoo: "Pay" on bills
//! registers payments (in process), a batch payment groups SEPA payments
//! of one bank journal and is validated, which makes the pain.001 file;
//! the bill is paid when the bank statement line is reconciled. Obvia adds
//! the approval of a batch by another user (company setting, on by
//! default) and keeps the trusted bank account rule of Odoo. Nothing is
//! booked before the bank statement.
//!
//! A bounded module: its own tables, routes and permission module
//! (`payments`); it reads purchase invoices, open items, contacts,
//! journals and bank lines, and the bank statements call [`matching`].
//! The pure parts (`sepa`, `pain001`) need no database.

#[cfg(test)]
mod db_tests;
pub mod dto;
pub mod handler;
pub mod matching;
pub mod model;
pub mod pain001;
pub mod repository;
pub mod routes;
pub mod sepa;
