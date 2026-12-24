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

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod db_tests;
pub mod dto;
pub mod engine;
pub mod export;
pub mod handler;
pub mod jobs;
pub mod landed;
pub mod model;
#[cfg(test)]
mod proptests;
pub mod repository;
pub mod routes;

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::get_settings,
    crate::handler::save_settings,
    crate::handler::categories,
    crate::handler::save_category,
    crate::handler::delete_category,
    crate::handler::products,
    crate::handler::save_product,
    crate::handler::layers,
    crate::handler::run_now,
    crate::handler::opening_proposal,
    crate::handler::opening,
    crate::handler::price_difference,
    crate::handler::report,
    crate::handler::closings,
    crate::handler::closing,
    crate::handler::count,
    crate::handler::landed_costs,
    crate::handler::landed_cost,
    crate::handler::landed_cost_receipts,
    crate::handler::save_landed_cost,
    crate::handler::delete_landed_cost,
    crate::handler::cancel_landed_cost,
    crate::handler::validate_landed_cost,
    crate::handler::report_csv,
    crate::handler::report_pdf,
))]
pub struct ApiDoc;

/// What the core calls after a stock movement (ADR 0017).
struct Movements;

#[async_trait::async_trait]
impl obvia::modules::hooks::StockMovements for Movements {
    async fn after_movement(&self, pool: &sqlx::PgPool, user: uuid::Uuid) {
        if !obvia::modules::repository::is_active(pool, "stock_valuation").await {
            return;
        }
        if let Err(e) = jobs::run_company(pool, user).await {
            tracing::warn!("Stock valuation: {e}");
        }
    }
}

/// Registers the hooks of the stock valuation in the core; the application
/// calls it at start.
pub fn register_hooks() {
    obvia::modules::register_built(&["stock_valuation"]);
    obvia::modules::hooks::register_stock_movements(Box::new(Movements));
}
