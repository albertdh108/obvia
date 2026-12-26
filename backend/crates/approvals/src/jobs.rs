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

//! The expiry: every ten minutes, in each company where the app is active,
//! pending requests past their expiry become `expired` and requests left
//! running by a stopped server `unknown` (`repository::expire_due`), under
//! the core job lock.

use obvia::common::AppStateInterface;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};

pub const EVERY: Duration = Duration::from_secs(10 * 60);

/// The job lock (`obvia::common::job_lock`).
pub const JOB: &str = "approvals";

pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Approvals task: companies not read: {e}");
            return;
        }
    };
    for tenant in tenants {
        let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
            continue;
        };
        if !obvia::modules::repository::is_active(&pool, crate::MODULE_ID).await {
            continue;
        }
        match obvia::common::job_lock::run_locked(&pool, JOB, crate::repository::expire_due(&pool))
            .await
        {
            Some(Ok(n)) if n > 0 => {
                tracing::info!("Approvals task {}: {n} requests closed", tenant.id)
            }
            Some(Err(e)) => tracing::warn!("Approvals task {}: {e}", tenant.id),
            _ => {}
        }
    }
}

/// Starts the task; the first run five minutes after the start.
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = interval_at(Instant::now() + Duration::from_secs(300), EVERY);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            run_once(&app_state).await;
        }
    });
}
