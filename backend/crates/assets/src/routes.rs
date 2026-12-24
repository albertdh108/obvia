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

/// Every route needs a permission of the module `assets` (decision 29,
/// proposed): view, export (register CSV, PDF), create (a new or changed
/// draft, one from a purchase line), delete (a draft), post
/// (confirm, pause, resume, post, modify, sell or dispose), administer
/// (settings, models).
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::Assets, action);
    Router::new().nest(
        "/assets",
        Router::new()
            .route(
                "/settings",
                get(handler::get_settings::<A>)
                    .route_layer(p(Action::View))
                    .merge(put(handler::save_settings::<A>).route_layer(p(Action::Administer))),
            )
            .route(
                "/models",
                get(handler::models::<A>)
                    .route_layer(p(Action::View))
                    .merge(post(handler::save_model::<A>).route_layer(p(Action::Administer))),
            )
            .route(
                "/models/delete",
                post(handler::delete_model::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/models/from_template",
                post(handler::model_from_template::<A>).route_layer(p(Action::Administer)),
            )
            .route(
                "/list",
                get(handler::list::<A>).route_layer(p(Action::View)),
            )
            .route("/get", get(handler::get::<A>).route_layer(p(Action::View)))
            .route(
                "/save",
                post(handler::save::<A>).route_layer(p(Action::Create)),
            )
            .route(
                "/delete",
                post(handler::delete::<A>).route_layer(p(Action::Delete)),
            )
            .route(
                "/confirm",
                post(handler::confirm::<A>).route_layer(p(Action::Post)),
            )
            .route(
                "/pause",
                post(handler::pause::<A>).route_layer(p(Action::Post)),
            )
            .route(
                "/resume",
                post(handler::resume::<A>).route_layer(p(Action::Post)),
            )
            .route(
                "/post_until",
                post(handler::post_until::<A>).route_layer(p(Action::Post)),
            )
            .route(
                "/modify",
                post(handler::modify::<A>).route_layer(p(Action::Post)),
            )
            .route(
                "/dispose",
                post(handler::dispose::<A>).route_layer(p(Action::Post)),
            )
            .route(
                "/purchase_lines",
                get(handler::purchase_lines::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/from_purchase",
                post(handler::from_purchase::<A>).route_layer(p(Action::Create)),
            )
            .route(
                "/purchase_lines/dismiss",
                post(handler::dismiss_purchase_line::<A>).route_layer(p(Action::Delete)),
            )
            .route(
                "/register",
                get(handler::register::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/register_csv",
                get(handler::register_csv::<A>).route_layer(p(Action::Export)),
            )
            .route(
                "/register_pdf",
                get(handler::register_pdf::<A>).route_layer(p(Action::Export)),
            )
            .route(
                "/count",
                get(handler::count::<A>).route_layer(p(Action::View)),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), "assets"),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}
