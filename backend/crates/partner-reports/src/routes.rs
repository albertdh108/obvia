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
use axum::routing::get;
use obvia::access::{Action, Module, permission};
use obvia::common::AppStateInterface;
use obvia::manager::auth::middleware::require_auth;
use std::sync::Arc;

/// Under the permissions of the accounting reports: view for the report,
/// export for CSV and PDF.
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let view = || permission(&module, Module::AccountingReports, Action::View);
    let export = || permission(&module, Module::AccountingReports, Action::Export);
    Router::new().nest(
        "/partner_reports",
        Router::new()
            .route("/aged", get(handler::aged::<A>).route_layer(view()))
            .route(
                "/aged/csv",
                get(handler::aged_csv::<A>).route_layer(export()),
            )
            .route(
                "/aged/pdf",
                get(handler::aged_pdf::<A>).route_layer(export()),
            )
            .route(
                "/partner_ledger",
                get(handler::partner_ledger::<A>).route_layer(view()),
            )
            .route(
                "/partner_ledger/csv",
                get(handler::partner_ledger_csv::<A>).route_layer(export()),
            )
            .route(
                "/partner_ledger/pdf",
                get(handler::partner_ledger_pdf::<A>).route_layer(export()),
            )
            // ADR 0017: 404 while the module is not active for the company.
            .route_layer(from_fn_with_state(
                (module.clone(), "partner_reports"),
                obvia::modules::gate::require_module::<A>,
            ))
            .layer(from_fn_with_state(module.clone(), require_auth))
            .with_state(module.clone()),
    )
}
