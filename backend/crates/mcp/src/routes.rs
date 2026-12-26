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

use super::settings;
use super::transport::{Endpoint, handle};
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use obvia::access::{Action, Module, permission};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

/// The routes of the MCP setting, under `/api` (the screens). The
/// endpoint `/mcp` is [`crate::transport::endpoint`].
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::Integrations, action);
    Router::new().nest(
        "/mcp",
        Router::new()
            .route(
                "/settings",
                get(settings::get::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/settings/update",
                put(settings::update::<A>).route_layer(p(Action::Administer)),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), crate::MODULE_ID),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}

/// The endpoint `/mcp` (JSON-RPC, outside `/api` and outside the OpenAPI
/// document): no permission of its own, since each tool call is a request
/// to an operation of `/api/v1` through that route's permission layer.
/// The layers in front of it are added by [`crate::transport::endpoint`].
pub fn endpoint<A: AppStateInterface>(state: Arc<Endpoint<A>>) -> Router {
    Router::new()
        .route("/mcp", post(handle::<A>))
        // Some clients are configured with a trailing slash.
        .route("/mcp/", post(handle::<A>))
        .with_state(state)
}
