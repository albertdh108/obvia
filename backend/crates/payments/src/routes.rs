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
    Router::new()
        .nest(
            "/payments",
            Router::new()
                .route(
                    "/payables",
                    get(handler::payables::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::View,
                    )),
                )
                .route(
                    "/register",
                    post(handler::register::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Create,
                    )),
                )
                .route(
                    "/list",
                    get(handler::list::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::View,
                    )),
                )
                .route(
                    "/get",
                    get(handler::get::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::View,
                    )),
                )
                .route(
                    "/update",
                    post(handler::update::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Update,
                    )),
                )
                .route(
                    "/cancel",
                    post(handler::cancel::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Delete,
                    )),
                )
                .route(
                    "/vendor",
                    get(handler::vendor::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::View,
                    )),
                )
                .route(
                    "/vendor/trust",
                    post(handler::trust::<A>).route_layer(permission(
                        &module,
                        Module::Contacts,
                        Action::Approve,
                    )),
                )
                .route(
                    "/vendor/method",
                    post(handler::method::<A>).route_layer(permission(
                        &module,
                        Module::Contacts,
                        Action::Update,
                    )),
                )
                .route(
                    "/settings",
                    get(handler::get_settings::<A>)
                        .route_layer(permission(&module, Module::Payments, Action::View))
                        .merge(put(handler::save_settings::<A>).route_layer(permission(
                            &module,
                            Module::Company,
                            Action::Administer,
                        ))),
                )
                // ADR 0017: 404 while the module is not active for the company.
                .route_layer(from_fn_with_state(
                    (module.clone(), "payments"),
                    obvia::modules::gate::require_module::<A>,
                ))
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module.clone()),
        )
        .nest(
            "/batch_payments",
            Router::new()
                .route(
                    "/list",
                    get(handler::batch_list::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::View,
                    )),
                )
                .route(
                    "/get",
                    get(handler::batch_get::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::View,
                    )),
                )
                .route(
                    "/create",
                    post(handler::batch_create::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Create,
                    )),
                )
                .route(
                    "/update",
                    post(handler::batch_update::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Update,
                    )),
                )
                .route(
                    "/cancel",
                    post(handler::batch_cancel::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Delete,
                    )),
                )
                .route(
                    "/submit",
                    post(handler::batch_submit::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Update,
                    )),
                )
                .route(
                    "/validate",
                    post(handler::batch_validate::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Post,
                    )),
                )
                .route(
                    "/to_approve",
                    get(handler::batch_to_approve::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Approve,
                    )),
                )
                .route(
                    "/open_bank_lines",
                    get(handler::batch_open_bank_lines::<A>).route_layer(permission(
                        &module,
                        Module::Bank,
                        Action::View,
                    )),
                )
                .route(
                    "/reconcile",
                    post(handler::batch_reconcile::<A>).route_layer(permission(
                        &module,
                        Module::Bank,
                        Action::Update,
                    )),
                )
                .route(
                    "/approve",
                    post(handler::batch_approve::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Approve,
                    )),
                )
                .route(
                    "/xml",
                    get(handler::batch_xml::<A>).route_layer(permission(
                        &module,
                        Module::Payments,
                        Action::Export,
                    )),
                )
                // ADR 0017: 404 while the module is not active for the company.
                .route_layer(from_fn_with_state(
                    (module.clone(), "payments"),
                    obvia::modules::gate::require_module::<A>,
                ))
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module.clone()),
        )
}
