/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use std::sync::Arc;

use crate::common::config::AppConfig;
use crate::common::database::{DatabaseMigrator, PgPoolManager, PoolManager};
use crate::common::{AppState, AppStateInterface};
use crate::manager::tenants::repository::TenantsRepository;
use anyhow::Result;
use axum::Router;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, Tokio1Executor};
use tower_http::trace::TraceLayer;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::FmtSubscriber;
use tracing_subscriber::fmt::writer::MakeWriterExt;

pub fn init_subscriber(config: &AppConfig) -> WorkerGuard {
    let file_appender =
        tracing_appender::rolling::weekly(config.server().log_directory(), "obvia_server.log");
    let (file_writer, guard) = tracing_appender::non_blocking(file_appender);

    let stdout = std::io::stdout;
    let file = file_writer;

    tracing::subscriber::set_global_default(
        FmtSubscriber::builder()
            .with_max_level(config.server().log_level())
            .with_writer(stdout.and(file))
            .finish(),
    )
    .expect("setting default subscriber failed");

    guard
}

pub async fn init_default_app_state(
    config: AppConfig,
) -> Result<AppState<PgPoolManager, AsyncSmtpTransport<Tokio1Executor>>> {
    crate::common::security::install(&config);
    crate::common::secrets::install(config.secrets())?;
    let pg_pool_manager = PgPoolManager::new(config.main_database()).await?;
    let smtp_transport =
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(config.mail().smtp_host())?
            .credentials(Credentials::new(
                config.mail().smtp_user().to_owned(),
                config.mail().smtp_passwd().to_owned(),
            ))
            .build();
    let app_state = AppState::new(config, pg_pool_manager, smtp_transport).await?;

    app_state.pool_manager().migrate_main_db().await?;
    // Company passwords sealed with a key this configuration lacks: the
    // server could not reach those companies, so it does not start.
    let unknown = crate::common::secrets::unknown_key_ids(
        &app_state.pool_manager().get_main_pool(),
        crate::common::secrets::installed(),
    )
    .await?;
    if !unknown.is_empty() {
        anyhow::bail!(
            "company database passwords are sealed with key id(s) {} that [secrets] does not \
             configure (key_id or [[secrets.previous]]); docs/security.md, \"Rotating secrets\"",
            unknown.join(", ")
        );
    }
    let tenants = TenantsRepository::get_all(&*app_state.pool_manager().get_main_pool()).await?;
    app_state.pool_manager().init_tenant_pools(&tenants).await?;
    app_state
        .pool_manager()
        .migrate_all_tenant_dbs(&tenants)
        .await?;

    Ok(app_state)
}

/// The jobs of the core; the application starts those of the other crates
/// (ADR 0017).
pub fn spawn_core_jobs<A: AppStateInterface>(app_state: Arc<A>) {
    #[cfg(feature = "peppol")]
    crate::tenant::peppol::jobs::spawn(app_state.clone());
    crate::data_export::spawn_clean_up(app_state.clone());
    // Once at startup: the companies whose pack is not in this build.
    tokio::spawn(async move { crate::countries::warn_left_out_packs(&*app_state).await });
}

/// The routes of the core and its layers, without the `/api` prefix and
/// the API docs: what the core's own tests call. The application merges
/// the routes of the other crates into [`core_routes`] before the layers
/// (ADR 0017).
pub fn api_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    with_layers(crate::integrations::layers(
        core_routes(app_state.clone()),
        app_state,
    ))
}

/// The layers every route of the API gets: translation of messages, the
/// security headers (no referrer among them), tracing.
pub fn with_layers(router: Router) -> Router {
    router
        .layer(axum::middleware::from_fn(crate::common::i18n::middleware))
        .layer(axum::middleware::map_response(
            crate::common::security::headers,
        ))
        // The span names the path only: a query string can carry a token
        // (e-mail verification), which stays out of the log.
        .layer(TraceLayer::new_for_http().make_span_with(
            |request: &axum::http::Request<axum::body::Body>| {
                tracing::debug_span!(
                    "request",
                    method = %request.method(),
                    path = %request.uri().path(),
                )
            },
        ))
}

/// The routes of the modules in the core, without layers.
pub fn core_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    optional_routes(app_state.clone(), base_routes(app_state))
}

/// The routes of the optional parts of the core (Cargo features).
fn optional_routes<A: AppStateInterface>(app_state: Arc<A>, router: Router) -> Router {
    #[cfg(feature = "peppol")]
    let router = router.merge(crate::tenant::peppol::routes::routes(app_state.clone()));
    #[cfg(feature = "be")]
    let router = router
        .merge(crate::tenant::vat_listings::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::fiches_28150::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::annual_accounts::routes::routes(
            app_state.clone(),
        ));
    let _ = app_state;
    router
}

/// The routes of the modules always in the core.
fn base_routes<A: AppStateInterface>(app_state: Arc<A>) -> Router {
    Router::new()
        .merge(crate::manager::auth::routes::routes(app_state.clone()))
        .merge(crate::countries::routes::routes(app_state.clone()))
        .merge(crate::manager::users::routes::routes(app_state.clone()))
        .merge(crate::access::routes::routes(app_state.clone()))
        .merge(crate::data_export::routes::routes(app_state.clone()))
        .merge(crate::modules::routes::routes(app_state.clone()))
        .merge(crate::manager::tenants::routes::routes(app_state.clone()))
        .merge(crate::tenant::accounts::routes::routes(app_state.clone()))
        .merge(crate::tenant::fiscal_years::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::journals::routes::routes(app_state.clone()))
        .merge(crate::tenant::journal_entries::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::accounting_reports::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::invoicing_settings::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::vat_returns::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::year_end::routes::routes(app_state.clone()))
        .merge(crate::tenant::opening_balances::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::quotes::routes::routes(app_state.clone()))
        .merge(crate::tenant::invoices::routes::routes(app_state.clone()))
        .merge(crate::tenant::purchase_invoices::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::bank_statements::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::activity_feed::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::address::routes::routes(app_state.clone()))
        .merge(crate::tenant::comments::routes::routes(app_state.clone()))
        .merge(crate::tenant::customers::routes::routes(app_state.clone()))
        .merge(crate::tenant::handover_and_acceptance::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::inventory::routes::routes(app_state.clone()))
        .merge(crate::tenant::inventory_movements::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::inventory_reservations::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::owner_profile::routes::routes(
            app_state.clone(),
        ))
        .merge(crate::tenant::products::routes::routes(app_state.clone()))
        .merge(crate::tenant::services::routes::routes(app_state.clone()))
        .merge(crate::tenant::tasks::routes::routes(app_state.clone()))
        .merge(crate::tenant::taxes::routes::routes(app_state.clone()))
        .merge(crate::tenant::warehouses::routes::routes(app_state.clone()))
        .merge(crate::tenant::worksheets::routes::routes(app_state.clone()))
}
