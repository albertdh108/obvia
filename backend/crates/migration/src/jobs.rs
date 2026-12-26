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

//! The background work of the data import that is not a request: every
//! hour, in every company, interrupted jobs are marked and old files
//! deleted.

use obvia::common::AppStateInterface;
use std::sync::Arc;
use std::time::Duration;

/// The job lock of the clean-up (`obvia::common::job_lock`).
pub const JOB: &str = "data_import_clean_up";

pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(3600));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            let Ok(tenants) = app_state.tenants_repo().get_all().await else {
                continue;
            };
            let config = app_state.config().migration().clone();
            for tenant in tenants {
                let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
                    continue;
                };
                if !obvia::modules::repository::is_active(&pool, crate::MODULE_ID).await {
                    continue;
                }
                // Backlog 20: one process at a time per company.
                let cleaned = obvia::common::job_lock::run_locked(
                    &pool,
                    JOB,
                    crate::repository::clean_up(
                        &pool,
                        &config.upload_dir,
                        tenant.id,
                        config.keep_days,
                    ),
                )
                .await;
                if let Some(Err(e)) = cleaned {
                    tracing::warn!(tenant = %tenant.id, "imports not cleaned up: {e}");
                }
            }
        }
    });
}
