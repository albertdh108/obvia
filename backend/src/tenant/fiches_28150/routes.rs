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
use crate::countries::middleware::{Feature, require_feature};
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/fiches_28150",
        Router::new()
            .route(
                "/beneficiary",
                get(handler::beneficiary::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("fiches_28150")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::Fiches28150, Action::View))
                    .merge(
                        put(handler::save_beneficiary::<A>)
                            .route_layer(from_fn_with_state(
                                (module.clone(), Feature::Report("fiches_28150")),
                                require_feature::<A>,
                            ))
                            .route_layer(permission(&module, Module::Fiches28150, Action::Update)),
                    ),
            )
            .route(
                "/beneficiary/check",
                post(handler::check_beneficiary::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("fiches_28150")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::Fiches28150, Action::Update)),
            )
            .route(
                "/report",
                get(handler::report::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("fiches_28150")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::Fiches28150, Action::View)),
            )
            .route(
                "/jsonl",
                get(handler::jsonl::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("fiches_28150")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::Fiches28150, Action::File)),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
