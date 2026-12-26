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

//! The background matching: every ten minutes, in each company with
//! purchase orders and a running stock valuation, the receipts not
//! valued yet get their layers and the final bills linked to orders get
//! their price differences ([`crate::matching::run`]). Receipts and bills
//! trigger it right after their own commit, so the job only catches up.

use crate::matching;
use obvia::common::AppStateInterface;
use obvia::manager::auth::dto::claims::Claims;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use uuid::Uuid;

pub const EVERY: Duration = Duration::from_secs(10 * 60);

/// The job lock of the matching (`obvia::common::job_lock`).
pub const JOB: &str = "purchase_orders";

/// Matches what waits in one company, as user `sub`.
pub async fn run_company(pool: &PgPool, sub: Uuid) -> Result<crate::model::MatchResult, String> {
    let lang = obvia_stock_valuation::jobs::company_lang(pool).await;
    obvia::common::i18n::scope(lang, async {
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        let result = matching::run(&mut tx, sub)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(result)
    })
    .await
}

/// After a receipt or a bill is committed; an error is logged (the job
/// tries again).
pub async fn after_change<A: AppStateInterface>(app_state: &Arc<A>, claims: &Claims) {
    // The handler tests run on a mocked state without databases; the
    // database tests call `matching::run` themselves.
    if cfg!(test) {
        return;
    }
    let Some(tenant) = claims.active_tenant() else {
        return;
    };
    let Ok(pool) = app_state.get_tenant_pool(tenant) else {
        return;
    };
    after_change_in(&pool, claims.sub()).await;
}

pub async fn after_change_in(pool: &PgPool, sub: Uuid) {
    if !obvia::modules::repository::is_active(pool, "purchase_orders").await {
        return;
    }
    if let Err(e) = run_company(pool, sub).await {
        tracing::warn!("Purchase order matching: {e}");
    }
}

/// The user the job acts as: the one who made the last purchase order.
async fn job_user(pool: &PgPool) -> Option<Uuid> {
    sqlx::query_scalar("SELECT created_by_id FROM purchase_orders ORDER BY created_at DESC LIMIT 1")
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
}

pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Purchase order matching task: companies not read: {e}");
            return;
        }
    };
    for tenant in tenants {
        let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
            continue;
        };
        // ADR 0017: the job skips a company where the module is not active.
        if !obvia::modules::repository::is_active(&pool, "purchase_orders").await {
            continue;
        }
        let Some(sub) = job_user(&pool).await else {
            continue;
        };
        // Backlog 20: one process at a time per company.
        let Some(outcome) =
            obvia::common::job_lock::run_locked(&pool, JOB, run_company(&pool, sub)).await
        else {
            continue;
        };
        match outcome {
            Ok(r) if r.matched + r.booked > 0 => tracing::info!(
                "Purchase order matching task {}: {} bill lines matched, {} differences booked",
                tenant.id,
                r.matched,
                r.booked
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("Purchase order matching task {}: {e}", tenant.id),
        }
    }
}

/// Starts the task; the first run is eight minutes after the start (one
/// after the stock valuation's).
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = interval_at(Instant::now() + Duration::from_secs(480), EVERY);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            run_once(&app_state).await;
        }
    });
}
