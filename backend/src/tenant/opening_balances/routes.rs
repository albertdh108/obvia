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
use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post, put};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/opening_balances",
        Router::new()
            .route(
                "/get",
                get(handler::get::<A>).route_layer(permission(
                    &module,
                    Module::OpeningBalances,
                    Action::View,
                )),
            )
            .route(
                "/save",
                put(handler::save::<A>).route_layer(permission(
                    &module,
                    Module::OpeningBalances,
                    Action::Update,
                )),
            )
            .route(
                "/import",
                post(handler::import::<A>)
                    .layer(DefaultBodyLimit::max(5 * 1024 * 1024 + 64 * 1024))
                    .route_layer(permission(&module, Module::OpeningBalances, Action::Create)),
            )
            .route(
                "/post",
                post(handler::post::<A>).route_layer(permission(
                    &module,
                    Module::OpeningBalances,
                    Action::Post,
                )),
            )
            .route(
                "/delete",
                delete(handler::delete::<A>).route_layer(permission(
                    &module,
                    Module::OpeningBalances,
                    Action::Delete,
                )),
            )
            .route(
                "/open_items",
                get(handler::open_items::<A>).route_layer(permission(
                    &module,
                    Module::OpeningBalances,
                    Action::View,
                )),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
