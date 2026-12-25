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

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::Integrations, action);
    Router::new().nest(
        "/integrations",
        Router::new()
            .route(
                "/list",
                get(handler::list::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/options",
                get(handler::options::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/create",
                post(handler::create::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/update",
                put(handler::update::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/keys/create",
                post(handler::create_key::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/keys/revoke",
                post(handler::revoke_key::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/webhooks/list",
                get(handler::list_webhooks::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/webhooks/deliveries",
                get(handler::deliveries::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/webhooks/create",
                post(handler::create_webhook::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/webhooks/update",
                put(handler::update_webhook::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/webhooks/delete",
                post(handler::delete_webhook::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/webhooks/resend",
                post(handler::resend::<A>).route_layer(p(Action::Administer)),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), obvia::integrations::MODULE_ID),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}
