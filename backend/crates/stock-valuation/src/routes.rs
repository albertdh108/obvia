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

/// Every route needs a permission of the module `stock_valuation`
/// (decision 29, proposed): view, export (CSV, PDF), create and delete
/// (draft landed costs), update (product data, valuing what waits,
/// cancelling a draft), post (opening stock, price difference, validating
/// a landed cost), close (the closing entry), administer (settings,
/// categories).
pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let p = |action| permission(&module, Module::StockValuation, action);
    Router::new()
        .nest(
            "/stock_valuation",
            Router::new()
                .route(
                    "/settings",
                    get(handler::get_settings::<A>)
                        .route_layer(p(Action::View))
                        .merge(put(handler::save_settings::<A>).route_layer(p(Action::Administer))),
                )
                .route(
                    "/categories",
                    get(handler::categories::<A>)
                        .route_layer(p(Action::View))
                        .merge(
                            post(handler::save_category::<A>).route_layer(p(Action::Administer)),
                        ),
                )
                .route(
                    "/categories/delete",
                    post(handler::delete_category::<A>).route_layer(p(Action::Administer)),
                )
                .route(
                    "/products",
                    get(handler::products::<A>)
                        .route_layer(p(Action::View))
                        .merge(put(handler::save_product::<A>).route_layer(p(Action::Update))),
                )
                .route(
                    "/layers",
                    get(handler::layers::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/run",
                    post(handler::run_now::<A>).route_layer(p(Action::Update)),
                )
                .route(
                    "/opening",
                    get(handler::opening_proposal::<A>)
                        .route_layer(p(Action::View))
                        .merge(post(handler::opening::<A>).route_layer(p(Action::Post))),
                )
                .route(
                    "/price_difference",
                    post(handler::price_difference::<A>).route_layer(p(Action::Post)),
                )
                .route(
                    "/report",
                    get(handler::report::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/report_csv",
                    get(handler::report_csv::<A>).route_layer(p(Action::Export)),
                )
                .route(
                    "/report_pdf",
                    get(handler::report_pdf::<A>).route_layer(p(Action::Export)),
                )
                .route(
                    "/closings",
                    get(handler::closings::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/closing",
                    post(handler::closing::<A>).route_layer(p(Action::Close)),
                )
                .route(
                    "/count",
                    get(handler::count::<A>).route_layer(p(Action::View)),
                )
                // ADR 0017: 404 while the module is not active for the company.
                .route_layer(from_fn_with_state(
                    (module.clone(), "stock_valuation"),
                    obvia::modules::gate::require_module::<A>,
                ))
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module.clone()),
        )
        .nest(
            "/landed_costs",
            Router::new()
                .route(
                    "/list",
                    get(handler::landed_costs::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/get",
                    get(handler::landed_cost::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/receipts",
                    get(handler::landed_cost_receipts::<A>).route_layer(p(Action::View)),
                )
                .route(
                    "/save",
                    post(handler::save_landed_cost::<A>).route_layer(p(Action::Create)),
                )
                .route(
                    "/delete",
                    post(handler::delete_landed_cost::<A>).route_layer(p(Action::Delete)),
                )
                .route(
                    "/cancel",
                    post(handler::cancel_landed_cost::<A>).route_layer(p(Action::Update)),
                )
                .route(
                    "/validate",
                    post(handler::validate_landed_cost::<A>).route_layer(p(Action::Post)),
                )
                // ADR 0017: 404 while the module is not active for the company.
                .route_layer(from_fn_with_state(
                    (module.clone(), "stock_valuation"),
                    obvia::modules::gate::require_module::<A>,
                ))
                .layer(from_fn_with_state(module.clone(), require_auth))
                .with_state(module.clone()),
        )
}
