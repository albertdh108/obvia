/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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
use crate::access::{Permission, requires};
use crate::common::AppStateInterface;
use crate::manager::auth::middleware::require_auth;
use crate::manager::two_factor::handler as two_factor;
use axum::middleware::from_fn_with_state;
use axum::{
    Router,
    routing::{get, post},
};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(users_module: Arc<A>) -> Router {
    let setup = || requires(&users_module, Permission::TwoFactorSetup);
    Router::new().nest(
        "/users",
        Router::new()
            // Open before the second factor: the screens read the user.
            .route(
                "/get_claims",
                get(handler::get_claims::<A>)
                    .route_layer(requires(&users_module, Permission::TwoFactorSetup)),
            )
            .nest(
                "/two_factor",
                Router::new()
                    .route("/status", get(two_factor::status::<A>).route_layer(setup()))
                    .route("/setup", post(two_factor::setup::<A>).route_layer(setup()))
                    .route(
                        "/confirm",
                        post(two_factor::confirm::<A>).route_layer(setup()),
                    )
                    .route(
                        "/recovery_codes",
                        post(two_factor::recovery_codes::<A>).route_layer(setup()),
                    )
                    .route(
                        "/disable",
                        post(two_factor::disable::<A>).route_layer(setup()),
                    )
                    // Requests per client address (docs/security.md).
                    .layer(axum::middleware::from_fn(crate::common::security::throttle)),
            )
            .layer(from_fn_with_state(users_module.clone(), require_auth))
            .with_state(users_module),
    )
}
