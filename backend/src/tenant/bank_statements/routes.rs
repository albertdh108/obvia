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
use crate::countries::CODA;
use crate::countries::middleware::{Feature, require_feature};
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/bank_statements",
        Router::new()
            .route(
                "/get",
                get(handler::get::<A>).route_layer(permission(&module, Module::Bank, Action::View)),
            )
            .route(
                "/list",
                get(handler::list::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::View,
                )),
            )
            .route(
                "/import",
                // 5 MB file plus the rest of the form.
                post(handler::import::<A>)
                    .layer(DefaultBodyLimit::max(5 * 1024 * 1024 + 64 * 1024))
                    .layer(from_fn_with_state(
                        (module.clone(), Feature::BankFormat(CODA)),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::Bank, Action::Create)),
            )
            .route(
                "/delete",
                delete(handler::delete::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::Delete,
                )),
            )
            .route(
                "/post",
                post(handler::post::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::Post,
                )),
            )
            .route(
                "/lines/allocate",
                post(handler::allocate::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::Update,
                )),
            )
            .route(
                "/lines/unallocate",
                post(handler::unallocate::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::Update,
                )),
            )
            .route(
                "/lines/accept_suggestion",
                post(handler::accept_suggestion::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::Update,
                )),
            )
            .route(
                "/open_documents",
                get(handler::open_documents::<A>).route_layer(permission(
                    &module,
                    Module::Bank,
                    Action::View,
                )),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
