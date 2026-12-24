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

//! Stock valuation (docs/stock-valuation.md): valuation layers per
//! product, FIFO, average cost (AVCO) or standard price per product
//! category, automated (perpetual) or manual (periodic) valuation, the
//! opening stock, price differences, landed costs, the Stock Valuation
//! report with its check against the stock accounts, and the closing
//! entry of a manual valuation. The flow and the names follow Odoo 18
//! `stock_account` and `stock_landed_costs` (LGPL-3.0); the rules are
//! rebuilt in Rust and their test cases ported ([`engine`], [`landed`]).
//!
//! A bounded module that could become a crate: its own tables, routes,
//! permission module (`stock_valuation`) and background job; it reads the
//! stock movements, products, warehouses, accounts and the country pack
//! (accounts), and posts entries through `journal_entries`. The pure
//! parts (`engine`, `landed`, `export`) need no database.

#[cfg(test)]
pub(crate) mod db_tests;
pub mod dto;
pub mod engine;
pub mod export;
pub mod handler;
pub mod jobs;
pub mod landed;
pub mod model;
pub mod repository;
pub mod routes;
