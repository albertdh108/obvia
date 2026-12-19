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
use axum::routing::get;
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new()
        .nest(
            "/icp",
            Router::new()
                .route(
                    "/view",
                    get(handler::icp::<A>)
                        .route_layer(from_fn_with_state(
                            (module.clone(), Feature::Report(super::icp::REPORT)),
                            require_feature::<A>,
                        ))
                        .route_layer(permission(&module, Module::VatListings, Action::View)),
                )
                .route(
                    "/pdf",
                    get(handler::icp_pdf::<A>)
                        .route_layer(from_fn_with_state(
                            (module.clone(), Feature::Report(super::icp::REPORT)),
                            require_feature::<A>,
                        ))
                        .route_layer(permission(&module, Module::VatListings, Action::Export)),
                )
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module.clone()),
        )
        .nest(
            "/vat_listings",
            Router::new()
                .route(
                    "/clients",
                    get(handler::clients::<A>)
                        .route_layer(from_fn_with_state(
                            (module.clone(), Feature::Report("vat_listings")),
                            require_feature::<A>,
                        ))
                        .route_layer(permission(&module, Module::VatListings, Action::View)),
                )
                .route(
                    "/clients_xml",
                    get(handler::clients_xml::<A>)
                        .route_layer(from_fn_with_state(
                            (module.clone(), Feature::Report("vat_listings")),
                            require_feature::<A>,
                        ))
                        .route_layer(permission(&module, Module::VatListings, Action::File)),
                )
                .route(
                    "/intra",
                    get(handler::intra::<A>)
                        .route_layer(from_fn_with_state(
                            (module.clone(), Feature::Report("vat_listings")),
                            require_feature::<A>,
                        ))
                        .route_layer(permission(&module, Module::VatListings, Action::View)),
                )
                .route(
                    "/intra_xml",
                    get(handler::intra_xml::<A>)
                        .route_layer(from_fn_with_state(
                            (module.clone(), Feature::Report("vat_listings")),
                            require_feature::<A>,
                        ))
                        .route_layer(permission(&module, Module::VatListings, Action::File)),
                )
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module),
        )
}
