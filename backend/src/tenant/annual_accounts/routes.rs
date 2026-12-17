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
use axum::routing::{delete, get, post, put};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/annual_accounts",
        Router::new()
            .route(
                "/company",
                get(handler::company::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("annual_accounts")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::AnnualAccounts, Action::View))
                    .merge(
                        put(handler::save_company::<A>)
                            .route_layer(from_fn_with_state(
                                (module.clone(), Feature::Report("annual_accounts")),
                                require_feature::<A>,
                            ))
                            .route_layer(permission(
                                &module,
                                Module::AnnualAccounts,
                                Action::Update,
                            )),
                    ),
            )
            .route(
                "/get",
                get(handler::get::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("annual_accounts")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::AnnualAccounts, Action::View)),
            )
            .route(
                "/save",
                put(handler::save::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("annual_accounts")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::AnnualAccounts, Action::Update)),
            )
            .route(
                "/previous_filing",
                post(handler::previous_filing::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("annual_accounts")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::AnnualAccounts, Action::Update))
                    .merge(
                        delete(handler::remove_previous_filing::<A>)
                            .route_layer(from_fn_with_state(
                                (module.clone(), Feature::Report("annual_accounts")),
                                require_feature::<A>,
                            ))
                            .route_layer(permission(
                                &module,
                                Module::AnnualAccounts,
                                Action::Delete,
                            )),
                    ),
            )
            .route(
                "/xbrl",
                get(handler::xbrl::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("annual_accounts")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::AnnualAccounts, Action::File)),
            )
            .route(
                "/pdf",
                get(handler::pdf::<A>)
                    .route_layer(from_fn_with_state(
                        (module.clone(), Feature::Report("annual_accounts")),
                        require_feature::<A>,
                    ))
                    .route_layer(permission(&module, Module::AnnualAccounts, Action::Export)),
            )
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
