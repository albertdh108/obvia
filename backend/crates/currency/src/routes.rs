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
use axum::routing::{get, post};
use obvia::access::{Action, Module, permission};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

/// Every route needs a permission of the module `currencies` (decision
/// 36, proposed): view (the currencies, rates and settings, the rate of a
/// document's day), administer (switch currencies on and off, enter,
/// fetch or delete rates, the settings).
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::Currencies, action);
    Router::new().nest(
        "/currencies",
        Router::new()
            .route(
                "/list",
                get(handler::list::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/activate",
                post(handler::activate::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/deactivate",
                post(handler::deactivate::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/rates",
                get(handler::rates::<A>)
                    .route_layer(p(Action::View))
                    .merge(post(handler::save_rate::<A>).route_layer(p(Action::Administer))),
            )
            .route(
                "/rates/delete",
                post(handler::delete_rate::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/rate",
                get(handler::rate_on::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/fetch",
                post(handler::fetch::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/settings",
                get(handler::get_settings::<A>)
                    .route_layer(p(Action::View))
                    .merge(
                        axum::routing::put(handler::save_settings::<A>)
                            .route_layer(p(Action::Administer)),
                    ),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), crate::MODULE),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}
