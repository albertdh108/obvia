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

//! Purchase orders (docs/purchase-orders.md): requests for quotation,
//! purchase orders with approval and lock, vendor prices, receipts with
//! backorders and returns, vendor bills made from an order or linked to
//! it under the control policy (ordered or received quantities), the
//! billing status, and the three-way match with the price difference
//! booked against the stock valuation. The flow, the statuses and the
//! names follow Odoo 18 `purchase`, `purchase_stock` and `stock_account`
//! (LGPL-3.0); the rules are rebuilt in Rust and their test cases ported
//! ([`engine`]).
//!
//! A module of its own (`purchase_orders`, ADR 0017): its tables, routes,
//! permission modules (`purchase_orders`, `receipts`) and job. It reads
//! suppliers, products, taxes, warehouses and the vendor bills of the
//! core, moves stock through `inventory_movements`, and books price
//! differences through the stock valuation crate.

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod db_tests;
pub mod dto;
pub mod engine;
pub mod handler;
pub mod jobs;
pub mod matching;
pub mod model;
pub mod print;
pub mod query;
pub mod repository;
pub mod routes;

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::get_order,
    crate::handler::list_orders,
    crate::handler::create_order,
    crate::handler::update_order,
    crate::handler::delete_order,
    crate::handler::confirm_order,
    crate::handler::approve_order,
    crate::handler::cancel_order,
    crate::handler::draft_order,
    crate::handler::lock_order,
    crate::handler::unlock_order,
    crate::handler::print_order,
    crate::handler::send_order,
    crate::handler::order_to_receipt,
    crate::handler::order_to_bill,
    crate::handler::link_bill,
    crate::handler::unlink_bill,
    crate::handler::bill_match,
    crate::handler::vendor_price,
    crate::handler::count_orders,
    crate::handler::get_settings,
    crate::handler::save_settings,
    crate::handler::list_prices,
    crate::handler::get_price,
    crate::handler::save_price,
    crate::handler::delete_price,
    crate::handler::get_receipt,
    crate::handler::list_receipts,
    crate::handler::update_receipt,
    crate::handler::delete_receipt,
    crate::handler::validate_receipt,
    crate::handler::return_receipt,
    crate::handler::print_receipt,
    crate::handler::count_receipts,
    crate::handler::match_now,
))]
pub struct ApiDoc;

/// What the core calls when a purchase document is made final.
struct Bills;

#[async_trait::async_trait]
impl obvia::modules::hooks::PurchaseBills for Bills {
    async fn check_finalize(
        &self,
        conn: &mut sqlx::PgConnection,
        id: uuid::Uuid,
    ) -> obvia::common::error::RepositoryResult<Option<&'static str>> {
        matching::check_finalize(conn, id).await
    }

    async fn after_finalize(&self, pool: &sqlx::PgPool, user: uuid::Uuid) {
        jobs::after_change_in(pool, user).await;
    }
}

/// Registers the hooks of purchase orders in the core; the application
/// calls it at start.
pub fn register_hooks() {
    obvia::modules::register_built(&["purchase_orders"]);
    obvia::modules::hooks::register_purchase_bills(Box::new(Bills));
}
