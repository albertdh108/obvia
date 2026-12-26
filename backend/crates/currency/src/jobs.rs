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

//! The automatic currency rates (Odoo: the scheduled action of the
//! currency rate providers): every three hours, in each company with the
//! module active, the ECB as source and the automatic fetch on, the daily
//! file is fetched once its day is not stored yet. The ECB publishes
//! around 16:00 CET on TARGET working days; a day without a file keeps
//! the last known rate (documents then show its older date).

use crate::model::FetchResult;
use crate::{ecb, repository};
use obvia::common::AppStateInterface;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};

pub const EVERY: Duration = Duration::from_secs(3 * 60 * 60);

/// The job lock (`obvia::common::job_lock`).
pub const JOB: &str = "currency_rates";

/// Fetches `url` and stores its rates; the outcome is noted in the
/// settings either way.
pub async fn fetch_now(pool: &PgPool, url: &'static str) -> Result<FetchResult, E> {
    let outcome = match ecb::fetch(url).await.and_then(|xml| ecb::parse(&xml)) {
        Ok(days) => {
            let mut tx = pool.begin().await?;
            let stored = repository::store_ecb(&mut tx, &days).await;
            match stored {
                Ok(result) => {
                    tx.commit().await?;
                    Ok(result)
                }
                Err(E::Rule(message)) => Err(message.to_string()),
                Err(e) => return Err(e),
            }
        }
        Err(e) => Err(e),
    };
    let mut conn = pool.acquire().await?;
    repository::note_fetch(&mut conn, &outcome).await?;
    outcome.map_err(|e| {
        E::Messages(vec![
            obvia::common::i18n::tr(repository::ECB_FAILED).replace("{0}", &e),
        ])
    })
}

/// Whether the company wants the automatic fetch and has no rate of
/// `today` yet.
async fn due(pool: &PgPool) -> bool {
    let due: Option<bool> = sqlx::query_scalar(
        "SELECT rate_source = 'ecb' AND auto_fetch
             AND EXISTS (SELECT 1 FROM company_currencies)
             AND (last_fetch_at IS NULL OR last_fetch_at < now() - interval '2 hours')
             AND (last_rate_date IS NULL OR last_rate_date < current_date)
         FROM currency_settings",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();
    due == Some(true)
}

pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Currency rates task: companies not read: {e}");
            return;
        }
    };
    for tenant in tenants {
        let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
            continue;
        };
        // ADR 0017: the job skips a company where the module is not active.
        if !obvia::modules::repository::is_active(&pool, crate::MODULE).await || !due(&pool).await {
            continue;
        }
        // Backlog 20: one process at a time per company.
        let Some(outcome) =
            obvia::common::job_lock::run_locked(&pool, JOB, fetch_now(&pool, ecb::DAILY_URL)).await
        else {
            continue;
        };
        match outcome {
            Ok(result) => tracing::info!(
                "Currency rates task {}: {} rates of {}",
                tenant.id,
                result.written,
                result.rate_date
            ),
            Err(e) => tracing::warn!("Currency rates task {}: {e}", tenant.id),
        }
    }
}

/// Starts the task; the first run is eleven minutes after the start.
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut tick = interval_at(Instant::now() + Duration::from_secs(11 * 60), EVERY);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            run_once(&app_state).await;
        }
    });
}
