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

use super::handler;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use obvia::access::{Action, Module, permission};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

/// The routes of purchase orders (decision 31). Orders and
/// vendor prices need the module `purchase_orders`: view (also print),
/// create, update (a request for quotation, setting a cancelled order
/// back, vendor prices), delete, post (confirm, send, cancel, lock,
/// unlock), approve, administer (settings). Receipts and returns need the
/// module `receipts` and show no prices. A bill made from or linked to an
/// order needs `purchase_invoices` create or update, and order view in
/// the handler.
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::PurchaseOrders, action);
    let r = |action| permission(&module, Module::Receipts, action);
    let bills = |action| permission(&module, Module::PurchaseInvoices, action);
    Router::new()
        .nest(
            "/purchase_orders",
            Router::new()
                .route(
                    "/get",
                    get(handler::get_order::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/list",
                    get(handler::list_orders::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/create",
                    post(handler::create_order::<A>).route_layer(p(Action::Create)),
                )
                .route(
                    "/update",
                    put(handler::update_order::<A>).route_layer(p(Action::Update)),
                )
                .route(
                    "/delete",
                    post(handler::delete_order::<A>).route_layer(p(Action::Delete)),
                )
                .route(
                    "/confirm",
                    post(handler::confirm_order::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/approve",
                    post(handler::approve_order::<A>).route_layer(p(Action::Approve)),
                )
                .route(
                    "/cancel",
                    post(handler::cancel_order::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/draft",
                    post(handler::draft_order::<A>).route_layer(p(Action::Update)),
                )
                .route(
                    "/lock",
                    post(handler::lock_order::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/unlock",
                    post(handler::unlock_order::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/print",
                    get(handler::print_order::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/send",
                    post(handler::send_order::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/to_receipt",
                    post(handler::order_to_receipt::<A>).route_layer(r(Action::Create)),
                )
                .route(
                    "/to_bill",
                    post(handler::order_to_bill::<A>).route_layer(bills(Action::Create)),
                )
                .route(
                    "/link_bill",
                    post(handler::link_bill::<A>).route_layer(bills(Action::Update)),
                )
                .route(
                    "/unlink_bill",
                    post(handler::unlink_bill::<A>).route_layer(bills(Action::Update)),
                )
                .route(
                    "/bill_match",
                    get(handler::bill_match::<A>).route_layer(bills(Action::View)),
                )
                .route(
                    "/vendor_price",
                    get(handler::vendor_price::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/count",
                    get(handler::count_orders::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/match",
                    post(handler::match_now::<A>).route_layer(bills(Action::Update)),
                )
                .route(
                    "/settings",
                    get(handler::get_settings::<A>)
                        .route_layer(p(Action::View))
                        .merge(put(handler::save_settings::<A>).route_layer(p(Action::Administer))),
                ),
        )
        .nest(
            "/supplier_prices",
            Router::new()
                .route(
                    "/list",
                    get(handler::list_prices::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/get",
                    get(handler::get_price::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/save",
                    post(handler::save_price::<A>).route_layer(p(Action::Update)),
                )
                .route(
                    "/delete",
                    post(handler::delete_price::<A>).route_layer(p(Action::Delete)),
                ),
        )
        .nest(
            "/purchase_receipts",
            Router::new()
                .route(
                    "/get",
                    get(handler::get_receipt::<A>).route_layer(r(Action::View)),
                )
                .route(
                    "/list",
                    get(handler::list_receipts::<A>).route_layer(r(Action::View)),
                )
                .route(
                    "/update",
                    put(handler::update_receipt::<A>).route_layer(r(Action::Update)),
                )
                .route(
                    "/delete",
                    post(handler::delete_receipt::<A>).route_layer(r(Action::Delete)),
                )
                .route(
                    "/validate",
                    post(handler::validate_receipt::<A>).route_layer(r(Action::Post)),
                )
                .route(
                    "/return",
                    post(handler::return_receipt::<A>).route_layer(r(Action::Create)),
                )
                .route(
                    "/print",
                    get(handler::print_receipt::<A>).route_layer(r(Action::View)),
                )
                .route(
                    "/count",
                    get(handler::count_receipts::<A>).route_layer(r(Action::View)),
                ),
        )
        // ADR 0017: 404 while the module is not active for the company.
        .route_layer(from_fn_with_state(
            (module.clone(), "purchase_orders"),
            obvia::modules::gate::require_module::<A>,
        ))
        .layer(from_fn_with_state(module.clone(), require_auth))
        .with_state(module.clone())
}
