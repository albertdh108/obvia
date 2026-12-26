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

use crate::execute::Executor;
use crate::handler;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use obvia::access::{Action, Module, Permission, permission, requires};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

/// The routes under `/api` (and, for `approvals/get`, `/api/v1`).
/// `executor` gives the routes of version 1 that an approved request runs
/// through.
pub fn routes<A: AppStateInterface>(module: Arc<A>, executor: Executor) -> Router {
    let p = |action| permission(&module, Module::Approvals, action);
    let i = |action| permission(&module, Module::Integrations, action);
    Router::new().nest(
        "/approvals",
        Router::new()
            .route(
                "/list",
                get(handler::list::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/pending_count",
                get(handler::pending_count::<A>).route_layer(p(Action::View)),
            )
            // A key reads its own requests; a person needs approvals:view
            // (checked in the handler).
            .route(
                "/get",
                get(handler::get::<A>).route_layer(requires(&module, Permission::Member)),
            )
            .route(
                "/approve",
                post(handler::approve::<A>).route_layer(p(Action::Approve)),
            )
            .route(
                "/reject",
                post(handler::reject::<A>).route_layer(p(Action::Approve)),
            )
            .route(
                "/policy",
                get(handler::policy::<A>).route_layer(i(Action::View)),
            )
            .route(
                "/policy/update",
                put(handler::update_policy::<A>).route_layer(i(Action::Administer)),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), crate::MODULE_ID),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .layer(Extension(executor))
            .with_state(module.clone()),
    )
}
