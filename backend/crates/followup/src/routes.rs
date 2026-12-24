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
    let p = |action| permission(&module, Module::Followup, action);
    Router::new().nest(
        "/followup",
        Router::new()
            .route(
                "/overview",
                get(handler::overview::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/overview_csv",
                get(handler::overview_csv::<A>).route_layer(p(Action::Export)),
            )
            .route(
                "/count",
                get(handler::count::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/customer",
                get(handler::customer::<A>).route_layer(p(Action::View)),
            )
            .route(
                "/preview",
                get(handler::preview::<A>).route_layer(p(Action::View)),
            )
            .route("/pdf", get(handler::pdf::<A>).route_layer(p(Action::View)))
            .route(
                "/send",
                post(handler::send::<A>).route_layer(p(Action::Update)),
            )
            .route(
                "/postpone",
                post(handler::postpone::<A>).route_layer(p(Action::Update)),
            )
            .route(
                "/exclude",
                post(handler::exclude::<A>).route_layer(p(Action::Update)),
            )
            .route(
                "/note",
                post(handler::note::<A>).route_layer(p(Action::Update)),
            )
            .route(
                "/block",
                post(handler::block::<A>).route_layer(p(Action::Update)),
            )
            .route(
                "/interest_invoice",
                post(handler::interest_invoice::<A>).route_layer(p(Action::Update)),
            )
            .route(
                "/levels",
                get(handler::levels::<A>)
                    .route_layer(p(Action::View))
                    .merge(put(handler::save_levels::<A>).route_layer(p(Action::Administer))),
            )
            .route(
                "/settings",
                get(handler::get_settings::<A>)
                    .route_layer(p(Action::View))
                    .merge(put(handler::save_settings::<A>).route_layer(p(Action::Administer))),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), "followup"),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}
