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
use crate::common::AppStateInterface;
use crate::countries::middleware::{Feature, require_feature};
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post, put};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/vat_returns",
        Router::new()
            .route("/list", get(handler::list::<A>))
            .route("/get", get(handler::get::<A>))
            .route("/create", post(handler::create::<A>))
            .route("/update", put(handler::update::<A>))
            .route("/close", post(handler::close::<A>))
            .route("/lines", get(handler::lines::<A>))
            .route("/without_grids", get(handler::without_grids::<A>))
            .route("/xml", get(handler::xml::<A>))
            .route("/pdf", get(handler::pdf::<A>))
            .route("/delete", delete(handler::delete::<A>))
            .layer(from_fn_with_state(
                (module.clone(), Feature::Report("vat_returns")),
                require_feature::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
