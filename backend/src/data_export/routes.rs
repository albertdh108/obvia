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
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::DataExport, action);
    Router::new().nest(
        "/data_export",
        Router::new()
            .route(
                "/list",
                get(handler::list::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/start",
                post(handler::start::<A>).route_layer(p(Action::Export)),
            )
            .route(
                "/download",
                get(handler::download::<A>).route_layer(p(Action::Export)),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}
