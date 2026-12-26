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

//! The background task: every 5 minutes the status of sent documents,
//! every 15 minutes the inbox, for each company that switched Peppol on.
//! Each run is safe to repeat (see [`Engine`]).

use crate::common::AppStateInterface;
use crate::common::peppol::provider;
use crate::tenant::peppol::engine::Engine;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};

/// The job lock of the Peppol task (`common::job_lock`).
pub const JOB: &str = "peppol";

pub const STATUS_EVERY: Duration = Duration::from_secs(5 * 60);
/// The inbox is read every this many status runs (15 minutes).
pub const INBOX_EVERY_NTH: u64 = 3;

/// One run over all companies.
pub async fn run_once<A: AppStateInterface>(app_state: &A, with_inbox: bool) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Peppol task: companies not read: {e}");
            return;
        }
    };
    let provider = provider(app_state.config());
    for tenant in tenants {
        // ADR 0017: the job skips a company where Peppol is not active.
        let pool = match app_state.get_tenant_pool(tenant.id) {
            Ok(pool) if crate::modules::repository::is_active(&pool, "peppol").await => pool,
            _ => continue,
        };
        let Ok(repo) = app_state.peppol_repo(tenant.id) else {
            continue;
        };
        let engine = Engine {
            repo: &*repo,
            provider: &*provider,
        };
        // Backlog 20: one process at a time per company.
        let Some(lock) = crate::common::job_lock::JobLock::try_acquire(&pool, JOB)
            .await
            .ok()
            .flatten()
        else {
            continue;
        };
        match engine.refresh().await {
            Ok(r) if r.updated > 0 => {
                tracing::info!(
                    "Peppol task {}: {} status(es) updated",
                    tenant.id,
                    r.updated
                )
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("Peppol task {}: status refresh: {e}", tenant.id),
        }
        if with_inbox {
            match engine.fetch(None).await {
                Ok(r) if r.received > 0 => tracing::info!(
                    "Peppol task {}: {} received, {} imported",
                    tenant.id,
                    r.received,
                    r.imported
                ),
                Ok(_) => {}
                Err(e) => tracing::warn!("Peppol task {}: inbox: {e}", tenant.id),
            }
        }
        lock.release().await;
    }
}

/// Starts the task; the first run is a minute after the start.
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = interval_at(Instant::now() + Duration::from_secs(60), STATUS_EVERY);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut run: u64 = 0;
        loop {
            timer.tick().await;
            run_once(&*app_state, run.is_multiple_of(INBOX_EVERY_NTH)).await;
            run = run.wrapping_add(1);
        }
    });
}
