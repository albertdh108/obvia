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
use axum::routing::{delete, get, post, put};
use obvia::access::{Action, Module, permission};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/delivery_notes",
        Router::new()
            .route(
                "/get",
                get(handler::get::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::View,
                )),
            )
            .route(
                "/list",
                get(handler::list::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::View,
                )),
            )
            .route(
                "/update",
                put(handler::update::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::Update,
                )),
            )
            .route(
                "/delete",
                delete(handler::delete::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::Delete,
                )),
            )
            .route(
                "/validate",
                post(handler::validate::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::Post,
                )),
            )
            .route(
                "/cancel",
                post(handler::cancel::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::Post,
                )),
            )
            .route(
                "/print",
                get(handler::print::<A>).route_layer(permission(
                    &module,
                    Module::Deliveries,
                    Action::View,
                )),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), "sales_orders"),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
