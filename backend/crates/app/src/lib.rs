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

//! The Obvia server as it is built: the core (`obvia`) and the crates of
//! the modules chosen with the Cargo features of this package (ADR 0017).
//! This crate only wires them together: the route list, the API document,
//! the jobs and the module registry.

#![forbid(unsafe_code)]

use axum::Router;
use lettre::{AsyncSmtpTransport, Tokio1Executor};
use obvia::common::AppState;
use obvia::common::AppStateInterface;
use obvia::common::database::PgPoolManager;
use std::sync::Arc;
use utoipa::OpenApi;

#[cfg(test)]
mod tests;

/// Every route of the API, without the `/api` prefix and the API docs.
pub fn api_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    let router = obvia::common::init::core_routes(app_state.clone());
    obvia::common::init::with_layers(router)
}

/// The OpenAPI document of the core and of every module crate built in.
pub fn api_doc() -> utoipa::openapi::OpenApi {
    let mut doc = obvia::common::api_docs::ApiDoc::openapi();
    obvia::common::api_docs::finish(&mut doc);
    doc
}

/// Swagger UI and the JSON document, outside the `/api` router.
pub fn docs_routes() -> Router {
    obvia::common::api_docs::routes(api_doc())
}

/// Starts the jobs and returns the application.
pub async fn init_default_app(
    app_state: AppState<PgPoolManager, AsyncSmtpTransport<Tokio1Executor>>,
) -> anyhow::Result<Router> {
    let app_state = Arc::new(app_state);
    obvia::common::init::spawn_core_jobs(app_state.clone());
    Ok(Router::new()
        .merge(docs_routes())
        .nest("/api", api_routes(app_state)))
}
