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

//! The background valuation: every ten minutes, in each company that
//! started the valuation, the movements not valued yet get their layers
//! and the entries that wait (no open fiscal year at the time) are posted.
//! The screens that move stock call [`after_movement`] right after their
//! own commit, so the job only catches up. Safe to repeat
//! (`repository::run`).

use crate::repository;
use obvia::common::AppStateInterface;
use obvia::manager::auth::dto::claims::Claims;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use uuid::Uuid;

pub const EVERY: Duration = Duration::from_secs(10 * 60);

/// The job lock of the background valuation (`obvia::common::job_lock`).
pub const JOB: &str = "stock_valuation";

/// The language of the company's documents, for the entry descriptions.
pub async fn company_lang(pool: &PgPool) -> obvia::common::i18n::Lang {
    let lang: Option<String> =
        sqlx::query_scalar("SELECT language FROM invoicing_settings ORDER BY id LIMIT 1")
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    obvia::tenant::sales::print::document_lang(lang.as_deref().unwrap_or("nl"))
}

/// Values what waits in one company, as user `sub`.
pub async fn run_company(pool: &PgPool, sub: Uuid) -> Result<crate::model::RunResult, String> {
    let lang = company_lang(pool).await;
    obvia::common::i18n::scope(lang, async {
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        let result = repository::run(&mut tx, sub)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(result)
    })
    .await
}

/// Called by the stock screens after a movement is committed; an error is
/// logged (the job tries again).
pub async fn after_movement<A: AppStateInterface>(app_state: &Arc<A>, claims: &Claims) {
    // The handler tests run on a mocked state without databases; the
    // database tests call `repository::run` themselves.
    if cfg!(test) {
        return;
    }
    let Some(tenant) = claims.active_tenant() else {
        return;
    };
    let Ok(pool) = app_state.get_tenant_pool(tenant) else {
        return;
    };
    if let Err(e) = run_company(&pool, claims.sub()).await {
        tracing::warn!("Stock valuation {tenant}: {e}");
    }
}

/// The user the job acts as: the one who set the valuation up.
async fn job_user(pool: &PgPool) -> Option<Uuid> {
    sqlx::query_scalar(
        "SELECT created_by_id FROM stock_valuation_categories ORDER BY created_at LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Stock valuation task: companies not read: {e}");
            return;
        }
    };
    for tenant in tenants {
        let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
            continue;
        };
        // ADR 0017: the job skips a company where the module is not active.
        if !obvia::modules::repository::is_active(&pool, "stock_valuation").await {
            continue;
        }
        let Some(sub) = job_user(&pool).await else {
            continue;
        };
        // Backlog 20: one process at a time per company (the valuation
        // itself is serialised by its transaction lock too).
        let Some(outcome) =
            obvia::common::job_lock::run_locked(&pool, JOB, run_company(&pool, sub)).await
        else {
            continue;
        };
        match outcome {
            Ok(r) if r.valued + r.posted > 0 => tracing::info!(
                "Stock valuation task {}: {} valued, {} posted, {} waiting",
                tenant.id,
                r.valued,
                r.posted,
                r.waiting
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("Stock valuation task {}: {e}", tenant.id),
        }
    }
}

/// Starts the task; the first run is seven minutes after the start.
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = interval_at(Instant::now() + Duration::from_secs(420), EVERY);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            run_once(&app_state).await;
        }
    });
}
