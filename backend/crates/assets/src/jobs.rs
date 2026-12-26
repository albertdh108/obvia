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

//! The background depreciation (Odoo: the cron that posts the
//! depreciation entries): once an hour, in each company with running
//! assets and automatic posting on, the lines due up to today are posted
//! and assets are made from new purchase lines of automatic models. Safe
//! to repeat: a posted line is never posted again; a line in a closed VAT
//! period or without an open fiscal year waits (`repository::post_until`).

use crate::repository;
use obvia::common::AppStateInterface;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use uuid::Uuid;

pub const EVERY: Duration = Duration::from_secs(60 * 60);

/// The job lock of the depreciation (`obvia::common::job_lock`).
pub const JOB: &str = "assets";

/// The user the job acts as: the one who made the first model or asset.
async fn job_user(pool: &PgPool) -> Option<Uuid> {
    sqlx::query_scalar(
        "SELECT created_by_id FROM (
             SELECT created_by_id, created_at FROM asset_models
             UNION ALL SELECT created_by_id, created_at FROM assets) x
         ORDER BY created_at LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

/// One company: posts what is due up to today (in the company's time
/// zone). Returns the lines posted, the assets made and the assets that
/// wait.
pub async fn run_company(pool: &PgPool, sub: Uuid) -> Result<(usize, usize, usize), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let today = obvia::countries::company_today(&mut tx)
        .await
        .map_err(|e| e.to_string())?;
    let auto: bool = sqlx::query_scalar("SELECT auto_post FROM asset_settings")
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if !auto {
        return Ok((0, 0, 0));
    }
    let made = repository::auto_create(&mut tx, sub)
        .await
        .map_err(|e| e.to_string())?;
    let result = repository::post_until(&mut tx, None, today, today, sub)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok((result.posted, made, result.blocked.len()))
}

pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Depreciation task: companies not read: {e}");
            return;
        }
    };
    for tenant in tenants {
        let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
            continue;
        };
        // ADR 0017: the job skips a company where the module is not active.
        if !obvia::modules::repository::is_active(&pool, "assets").await {
            continue;
        }
        let Some(sub) = job_user(&pool).await else {
            continue;
        };
        let lang = obvia_stock_valuation::jobs::company_lang(&pool).await;
        // Backlog 20: one process at a time per company.
        let Some(outcome) = obvia::common::job_lock::run_locked(
            &pool,
            JOB,
            obvia::common::i18n::scope(lang, run_company(&pool, sub)),
        )
        .await
        else {
            continue;
        };
        match outcome {
            Ok((posted, made, waiting)) if posted + made + waiting > 0 => tracing::info!(
                "Depreciation task {}: {posted} posted, {made} assets made, {waiting} waiting",
                tenant.id
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("Depreciation task {}: {e}", tenant.id),
        }
    }
}

/// Starts the task; the first run is nine minutes after the start.
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = interval_at(Instant::now() + Duration::from_secs(540), EVERY);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            run_once(&app_state).await;
        }
    });
}
