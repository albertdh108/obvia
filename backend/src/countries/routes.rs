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
use crate::access::{Action, Module, Permission, permission, requires};
use crate::common::AppStateInterface;
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new()
        .nest(
            "/onboarding",
            Router::new()
                .route(
                    "/",
                    get(super::onboarding::get_status::<A>)
                        .route_layer(permission(&module, Module::Company, Action::View))
                        .merge(
                            post(super::onboarding::install::<A>).route_layer(permission(
                                &module,
                                Module::Company,
                                Action::Administer,
                            )),
                        ),
                )
                .route(
                    "/confirm",
                    post(super::onboarding::confirm::<A>).route_layer(permission(
                        &module,
                        Module::Company,
                        Action::Administer,
                    )),
                )
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module.clone()),
        )
        .nest(
            "/countries",
            Router::new()
                .route(
                    "/legal_mentions",
                    get(handler::get_legal_mentions::<A>)
                        .route_layer(requires(&module, Permission::Member)),
                )
                .route(
                    "/company",
                    get(handler::get_company::<A>)
                        .route_layer(requires(&module, Permission::Member)),
                )
                .route(
                    "/small_business",
                    get(handler::get_small_business::<A>)
                        .route_layer(permission(&module, Module::VatReturns, Action::View))
                        .merge(
                            put(handler::put_small_business::<A>).route_layer(permission(
                                &module,
                                Module::VatReturns,
                                Action::Administer,
                            )),
                        ),
                )
                .route(
                    "/",
                    get(handler::get_countries::<A>)
                        .route_layer(requires(&module, Permission::Member)),
                )
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module),
        )
}
