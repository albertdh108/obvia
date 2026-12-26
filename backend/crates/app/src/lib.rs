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

//! The Obvia server as it is built: the core (`obvia`) and the crates of
//! the modules chosen with the Cargo features of this package (ADR 0017).
//! This crate only wires them together: the route list, the API document,
//! the jobs and the module registry.

#![forbid(unsafe_code)]

use axum::Router;
use lettre::{AsyncSmtpTransport, Tokio1Executor};
use obvia::common::AppState;
use obvia::common::AppStateInterface;
use obvia::common::database::PgPoolManager;
use std::sync::Arc;
#[allow(unused_imports)]
use utoipa::OpenApi;

#[cfg(test)]
mod tests;

/// Every route of the API, without the `/api` prefix and the API docs.
pub fn api_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    obvia::common::init::with_layers(obvia::integrations::internal_layers(module_routes(
        app_state,
    )))
}

/// The public routes of version 1 (ADR 0018), without the `/api/v1`
/// prefix: the same handlers and layers, limited to
/// `obvia::integrations::v1::PUBLIC_V1`.
pub fn v1_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    let routes = obvia::integrations::v1::only_v1(module_routes(app_state.clone()));
    // The approval of a key's sensitive request (docs/approvals.md): inside
    // the key and idempotency layers, so it sees the key and a replay
    // passes it.
    #[cfg(feature = "approvals")]
    let routes = obvia_approvals::gate::layer(routes, app_state.clone());
    obvia::common::init::with_layers(obvia::integrations::v1_layers(routes, app_state))
}

/// The routes of the core and of every module crate built in, without
/// layers.
fn module_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    #[allow(unused_mut)]
    let mut router = obvia::common::init::core_routes(app_state.clone());
    #[cfg(feature = "partner-reports")]
    {
        router = router.merge(obvia_partner_reports::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "followup")]
    {
        router = router.merge(obvia_followup::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "payments")]
    {
        router = router.merge(obvia_payments::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "stock-valuation")]
    {
        router = router.merge(obvia_stock_valuation::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "assets")]
    {
        router = router.merge(obvia_assets::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "sales-orders")]
    {
        router = router
            .merge(obvia_sales_orders::sales_orders::routes::routes(
                app_state.clone(),
            ))
            .merge(obvia_sales_orders::delivery_notes::routes::routes(
                app_state.clone(),
            ));
    }
    #[cfg(feature = "vat-regimes")]
    {
        router = router.merge(obvia_vat_regimes::imports::routes::routes(
            app_state.clone(),
        ));
    }
    #[cfg(feature = "purchase-orders")]
    {
        router = router.merge(obvia_purchase_orders::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "integrations")]
    {
        router = router.merge(obvia_integrations::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "migration")]
    {
        router = router.merge(obvia_migration::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "mcp")]
    {
        router = router.merge(obvia_mcp::routes::routes(app_state.clone()));
    }
    #[cfg(feature = "approvals")]
    {
        // An approved request runs through the routes of version 1, made
        // when the first one is approved.
        let state = app_state.clone();
        let executor = obvia_approvals::execute::Executor::new(move || v1_routes(state.clone()));
        router = router.merge(obvia_approvals::routes::routes(app_state.clone(), executor));
    }
    let _ = app_state;
    router
}

/// The OpenAPI document of the core and of every module crate built in.
pub fn api_doc() -> utoipa::openapi::OpenApi {
    #[allow(unused_mut)]
    let mut doc = obvia::common::api_docs::document();
    #[cfg(feature = "partner-reports")]
    doc.merge(obvia_partner_reports::ApiDoc::openapi());
    #[cfg(feature = "followup")]
    doc.merge(obvia_followup::ApiDoc::openapi());
    #[cfg(feature = "payments")]
    doc.merge(obvia_payments::ApiDoc::openapi());
    #[cfg(feature = "stock-valuation")]
    doc.merge(obvia_stock_valuation::ApiDoc::openapi());
    #[cfg(feature = "assets")]
    doc.merge(obvia_assets::ApiDoc::openapi());
    #[cfg(feature = "sales-orders")]
    doc.merge(obvia_sales_orders::ApiDoc::openapi());
    #[cfg(feature = "vat-regimes")]
    doc.merge(obvia_vat_regimes::ApiDoc::openapi());
    #[cfg(feature = "purchase-orders")]
    doc.merge(obvia_purchase_orders::ApiDoc::openapi());
    #[cfg(feature = "integrations")]
    doc.merge(obvia_integrations::ApiDoc::openapi());
    #[cfg(feature = "migration")]
    doc.merge(obvia_migration::ApiDoc::openapi());
    #[cfg(feature = "mcp")]
    doc.merge(obvia_mcp::ApiDoc::openapi());
    #[cfg(feature = "approvals")]
    doc.merge(obvia_approvals::ApiDoc::openapi());
    obvia::common::api_docs::finish(&mut doc);
    doc
}

/// Registers the module crates in the core (ADR 0017), in this order:
/// first which modules are built in, then their install steps, then their
/// hooks. The `register_hooks` of a crate marks its own module as built as
/// well (the database tests call it without this function), so the order
/// does not change the outcome; each registration is idempotent. Both
/// binaries call it before anything else, before a request or a job can
/// ask whether a module is built or reach a hook.
pub fn register_hooks() {
    obvia::modules::register_built(&[
        #[cfg(feature = "partner-reports")]
        "partner_reports",
        #[cfg(feature = "followup")]
        "followup",
        #[cfg(feature = "payments")]
        "payments",
        #[cfg(feature = "stock-valuation")]
        "stock_valuation",
        #[cfg(feature = "assets")]
        "assets",
        #[cfg(feature = "sales-orders")]
        "sales_orders",
        #[cfg(feature = "vat-regimes")]
        "vat_regimes",
        #[cfg(feature = "purchase-orders")]
        "purchase_orders",
        #[cfg(feature = "integrations")]
        "integrations",
        #[cfg(feature = "migration")]
        "data_import",
        #[cfg(feature = "mcp")]
        "mcp",
        #[cfg(feature = "approvals")]
        "approvals",
    ]);
    #[cfg(feature = "followup")]
    obvia::modules::register_install("followup", obvia_followup::install);
    #[cfg(feature = "payments")]
    obvia_payments::register_hooks();
    #[cfg(feature = "stock-valuation")]
    obvia_stock_valuation::register_hooks();
    #[cfg(feature = "purchase-orders")]
    obvia_purchase_orders::register_hooks();
    #[cfg(feature = "migration")]
    obvia_migration::register_hooks();
    #[cfg(feature = "integrations")]
    obvia_integrations::register_hooks();
    #[cfg(feature = "approvals")]
    obvia_approvals::register_hooks();
}

/// Starts the background jobs of the core and of the module crates.
pub fn spawn_jobs<A: AppStateInterface>(app_state: Arc<A>) {
    obvia::common::init::spawn_core_jobs(app_state.clone());
    #[cfg(feature = "followup")]
    obvia_followup::jobs::spawn(app_state.clone());
    #[cfg(feature = "stock-valuation")]
    obvia_stock_valuation::jobs::spawn(app_state.clone());
    #[cfg(feature = "assets")]
    obvia_assets::jobs::spawn(app_state.clone());
    #[cfg(feature = "purchase-orders")]
    obvia_purchase_orders::jobs::spawn(app_state.clone());
    #[cfg(feature = "integrations")]
    obvia_integrations::jobs::spawn(app_state.clone());
    #[cfg(feature = "migration")]
    obvia_migration::jobs::spawn(app_state.clone());
    #[cfg(feature = "approvals")]
    obvia_approvals::jobs::spawn(app_state.clone());
    let _ = app_state;
}

/// The OpenAPI document of version 1 (ADR 0018).
pub fn api_doc_v1() -> utoipa::openapi::OpenApi {
    #[allow(unused_mut)]
    let mut doc = obvia::integrations::v1::document(&api_doc());
    #[cfg(feature = "approvals")]
    obvia_approvals::document::extend(&mut doc);
    doc
}

/// Swagger UI and the JSON documents, outside the `/api` router: the whole
/// API, and version 1 at `/api/v1/openapi.json` (public, as the other).
pub fn docs_routes() -> Router {
    obvia::common::api_docs::routes_with_v1(api_doc(), api_doc_v1())
}

/// The MCP endpoint `/mcp` (ADR 0020): its tools call the routes of
/// version 1, with their layers.
#[cfg(feature = "mcp")]
pub fn mcp_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    let doc = serde_json::to_value(api_doc_v1()).unwrap_or_default();
    obvia_mcp::transport::endpoint(app_state.clone(), v1_routes(app_state), &doc)
}

/// Starts the jobs and returns the application.
pub async fn init_default_app(
    app_state: AppState<PgPoolManager, AsyncSmtpTransport<Tokio1Executor>>,
) -> anyhow::Result<Router> {
    register_hooks();
    let app_state = Arc::new(app_state);
    spawn_jobs(app_state.clone());
    #[allow(unused_mut)]
    let mut app = Router::new()
        .merge(docs_routes())
        .nest("/api/v1", v1_routes(app_state.clone()))
        .nest("/api", api_routes(app_state.clone()));
    #[cfg(feature = "mcp")]
    {
        app = app.merge(mcp_routes(app_state.clone()));
    }
    let _ = app_state;
    Ok(app)
}
