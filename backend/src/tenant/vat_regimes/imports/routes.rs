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
use crate::access::{Action, Module, permission};
use crate::common::AppStateInterface;
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post, put};
use std::sync::Arc;

/// Customs declarations belong to the purchases: the permissions of the
/// purchase invoices.
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let m = Module::PurchaseInvoices;
    Router::new().nest(
        "/import_declarations",
        Router::new()
            .route(
                "/list",
                get(handler::list::<A>).route_layer(permission(&module, m, Action::View)),
            )
            .route(
                "/get",
                get(handler::get::<A>).route_layer(permission(&module, m, Action::View)),
            )
            .route(
                "/create",
                post(handler::create::<A>).route_layer(permission(&module, m, Action::Create)),
            )
            .route(
                "/update",
                put(handler::update::<A>).route_layer(permission(&module, m, Action::Update)),
            )
            .route(
                "/delete",
                delete(handler::delete::<A>).route_layer(permission(&module, m, Action::Delete)),
            )
            .route(
                "/finalize",
                post(handler::finalize::<A>).route_layer(permission(&module, m, Action::Post)),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
