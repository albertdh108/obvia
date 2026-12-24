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
use axum::routing::{get, post};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/modules",
        Router::new()
            .route(
                "/list",
                // Every member: the screens hide the menus of inactive
                // modules.
                get(handler::list::<A>).route_layer(requires(&module, Permission::Member)),
            )
            // Decision 30 (approved by the owner, 24 Dec 2026): only the
            // bedrijfsbeheerder manages apps (company:administer).
            .route(
                "/activate",
                post(handler::activate::<A>).route_layer(permission(
                    &module,
                    Module::Company,
                    Action::Administer,
                )),
            )
            .route(
                "/deactivate",
                post(handler::deactivate::<A>).route_layer(permission(
                    &module,
                    Module::Company,
                    Action::Administer,
                )),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
