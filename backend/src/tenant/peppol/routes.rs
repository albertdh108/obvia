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
use crate::access::{Action, Module, Permission, permission, requires};
use crate::common::AppStateInterface;
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    Router::new().nest(
        "/peppol",
        Router::new()
            .route(
                "/status",
                get(handler::status::<A>).route_layer(permission(
                    &module,
                    Module::Peppol,
                    Action::View,
                )),
            )
            .route(
                "/register_company",
                post(handler::register_company::<A>).route_layer(permission(
                    &module,
                    Module::Peppol,
                    Action::Administer,
                )),
            )
            .route(
                "/verify_customer",
                post(handler::verify_customer::<A>).route_layer(permission(
                    &module,
                    Module::Contacts,
                    Action::Update,
                )),
            )
            .route(
                "/send",
                post(handler::send::<A>).route_layer(permission(
                    &module,
                    Module::SalesInvoices,
                    Action::Post,
                )),
            )
            .route(
                "/refresh",
                // Only sent documents: their transmission and state.
                post(handler::refresh::<A>).route_layer(permission(
                    &module,
                    Module::SalesInvoices,
                    Action::Update,
                )),
            )
            .route(
                "/fetch",
                post(handler::fetch::<A>).route_layer(permission(
                    &module,
                    Module::PurchaseInvoices,
                    Action::Create,
                )),
            )
            .route(
                "/inbox",
                get(handler::inbox::<A>).route_layer(permission(
                    &module,
                    Module::PurchaseInvoices,
                    Action::View,
                )),
            )
            .route(
                "/retry_import",
                post(handler::retry_import::<A>).route_layer(permission(
                    &module,
                    Module::PurchaseInvoices,
                    Action::Create,
                )),
            )
            .route(
                "/xml",
                // View on sales or purchase invoices, after the document.
                get(handler::xml::<A>).route_layer(requires(&module, Permission::Derived)),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), "peppol"),
                crate::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module),
    )
}
