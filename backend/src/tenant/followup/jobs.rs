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

//! The automatic follow-up: once an hour, for each company that switched
//! it on, the customers whose due level is automatic and sent by e-mail
//! get their follow-up report. Off by default. Safe to repeat: a level is
//! recorded per item once (unique index) under a transaction lock, and the
//! e-mail goes out before the transaction commits. Every send is in the
//! history as sent by the system; a customer without e-mail address is
//! noted once a day.

use crate::common::AppStateInterface;
use crate::common::i18n;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::followup::report;
use crate::tenant::followup::repository::{self as repo, Actor, Channel};
use crate::tenant::sales::print::document_lang;
use chrono::NaiveDate;
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use uuid::Uuid;

pub const EVERY: Duration = Duration::from_secs(60 * 60);

/// What one run did in a company.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunResult {
    pub sent: usize,
    pub skipped: usize,
    pub failed: usize,
}

/// Sends what is due in one company on `today`. `send` delivers the
/// message (the mail transport; tests pass their own); an error rolls
/// that customer back.
pub async fn run_company<F, Fut>(pool: &PgPool, today: NaiveDate, send: F) -> Result<RunResult, E>
where
    F: Fn(String, repo::Prepared) -> Fut,
    Fut: Future<Output = Result<(), E>>,
{
    let mut result = RunResult::default();
    let candidates = {
        let mut conn = pool
            .acquire()
            .await
            .map_err(crate::common::error::RepositoryError::from)?;
        repo::automatic_candidates(&mut conn, today).await?
    };
    for (customer, email) in candidates {
        let mut tx = pool
            .begin()
            .await
            .map_err(crate::common::error::RepositoryError::from)?;
        let Some(to) = email else {
            let noted: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM followup_events WHERE customer_id = $1 AND event = 'auto_skipped'
                   AND at::date = $2 LIMIT 1",
            )
            .bind(customer)
            .bind(today)
            .fetch_optional(&mut *tx)
            .await
            .map_err(crate::common::error::RepositoryError::from)?;
            if noted.is_none() {
                repo::event(
                    &mut tx,
                    Actor::System,
                    Some(customer),
                    "auto_skipped",
                    json!({ "reason": "no_email" }),
                )
                .await?;
                tx.commit()
                    .await
                    .map_err(crate::common::error::RepositoryError::from)?;
            }
            result.skipped += 1;
            continue;
        };
        let prepared = match repo::prepare(
            &mut tx,
            customer,
            Channel::Email,
            Some(to.clone()),
            Actor::System,
            today,
            true,
        )
        .await
        {
            Ok(Some(p)) => p,
            Ok(None) => {
                result.skipped += 1;
                continue;
            }
            Err(e) => {
                tracing::warn!("Automatic follow-up {customer}: {e}");
                result.failed += 1;
                continue;
            }
        };
        match send(to, prepared).await {
            Ok(()) => {
                tx.commit()
                    .await
                    .map_err(crate::common::error::RepositoryError::from)?;
                result.sent += 1;
            }
            Err(e) => {
                tracing::warn!("Automatic follow-up {customer}: not sent: {e}");
                result.failed += 1;
            }
        }
    }
    Ok(result)
}

/// One run over all companies.
pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Follow-up task: companies not read: {e}");
            return;
        }
    };
    let today = crate::countries::eu::today();
    for tenant in tenants {
        let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
            continue;
        };
        let app = app_state.clone();
        let send = move |to: String, prepared: repo::Prepared| {
            let app = app.clone();
            async move {
                let letter = prepared.letter;
                let message = i18n::scope(document_lang(&letter.language), async {
                    let pdf = report::render(&letter).map_err(|e| E::Internal(e.to_string()))?;
                    report::message(app.config(), &to, &letter, pdf)
                        .ok_or(E::Internal("address".into()))
                })
                .await?;
                if !app.config().mail().mail_enabled() {
                    return Err(E::Internal("mail is off".into()));
                }
                app.send(message)
                    .await
                    .map(|_| ())
                    .map_err(|e| E::Internal(e.to_string()))
            }
        };
        match run_company(&pool, today, send).await {
            Ok(r) if r.sent + r.failed > 0 => tracing::info!(
                "Follow-up task {}: {} sent, {} failed, {} skipped",
                tenant.id,
                r.sent,
                r.failed,
                r.skipped
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("Follow-up task {}: {e}", tenant.id),
        }
    }
}

/// Starts the task; the first run is five minutes after the start.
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
