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
use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use obvia::access::{Action, Module, permission};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

/// The routes of the data import (decision 33, approved by the owner, 25 Dec 2026): the module
/// `data_import` view (targets, jobs, reports, templates, connections),
/// create (upload, mapping, test, templates, fetch from Odoo), post
/// (execute), delete (jobs, templates) and administer (the Odoo
/// connections). The handlers add the permissions of the target.
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::DataImport, action);
    let limit =
        (module.config().migration().max_file_mb.max(1) * 1024 * 1024 + 256 * 1024) as usize;
    Router::new()
        .nest(
            "/data_import",
            Router::new()
                .route(
                    "/targets",
                    get(handler::targets::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/example",
                    get(handler::example::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/list",
                    get(handler::list::<A>).route_layer(p(Action::View)),
                )
                .route("/get", get(handler::get::<A>).route_layer(p(Action::View)))
                .route(
                    "/errors_csv",
                    get(handler::errors_csv::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/upload",
                    post(handler::upload::<A>)
                        .route_layer(p(Action::Create))
                        .layer(DefaultBodyLimit::max(limit)),
                )
                .route(
                    "/mapping",
                    put(handler::set_mapping::<A>).route_layer(p(Action::Create)),
                )
                .route(
                    "/test",
                    post(handler::test::<A>).route_layer(p(Action::Create)),
                )
                .route(
                    "/execute",
                    post(handler::execute::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/delete",
                    post(handler::delete::<A>).route_layer(p(Action::Delete)),
                )
                .route(
                    "/templates",
                    get(handler::templates::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/templates/save",
                    post(handler::save_template::<A>).route_layer(p(Action::Create)),
                )
                .route(
                    "/templates/delete",
                    post(handler::delete_template::<A>).route_layer(p(Action::Delete)),
                )
                .route(
                    "/odoo/connections",
                    get(handler::connections::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/odoo/connections/save",
                    post(handler::save_connection::<A>).route_layer(p(Action::Administer)),
                )
                .route(
                    "/odoo/connections/delete",
                    post(handler::delete_connection::<A>).route_layer(p(Action::Administer)),
                )
                .route(
                    "/odoo/connections/check",
                    post(handler::check_connection::<A>).route_layer(p(Action::Administer)),
                )
                .route(
                    "/odoo/fetch",
                    post(handler::fetch_odoo::<A>).route_layer(p(Action::Create)),
                ),
        )
        // ADR 0017: 404 while the module is not active for the company.
        .route_layer(from_fn_with_state(
            (module.clone(), crate::MODULE_ID),
            obvia::modules::gate::require_module::<A>,
        ))
        .layer(from_fn_with_state(module.clone(), require_auth))
        .with_state(module.clone())
}
