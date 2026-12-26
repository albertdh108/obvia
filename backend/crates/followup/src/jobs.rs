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
//! get their follow-up report. Off by default. Safe to repeat: everything
//! is checked again under the follow-up lock (automatic on, customer not
//! excluded nor postponed, the level automatic by e-mail) and a level is
//! recorded per item once (unique index). It is an outbox: the follow-up
//! is committed as `sending`, the e-mail goes out after the commit
//! without any lock, then it is marked `sent` or `failed`. A failed one is
//! tried again the next day; one left `sending` never by itself. Every
//! send is in the history as sent by the system; a customer without
//! e-mail address or with credits on his account is noted once a day.
//! One customer's error does not stop the run for the others.

use crate::report;
use crate::repository::{self as repo, Actor, Channel, Mode, Outcome};
use chrono::NaiveDate;
use obvia::common::AppStateInterface;
use obvia::common::error::RepositoryError;
use obvia::common::i18n;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::sales::print::document_lang;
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

enum Done {
    Sent,
    Skipped,
    Failed,
    Nothing,
}

/// Notes once per day (`today`, the date of the run) that a customer was
/// skipped.
async fn note_skip(
    conn: &mut sqlx::PgConnection,
    customer: Uuid,
    reason: &str,
    today: NaiveDate,
) -> Result<(), E> {
    let noted: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM followup_events WHERE customer_id = $1 AND event = 'auto_skipped'
           AND detail->>'on' = $2 AND detail->>'reason' = $3 LIMIT 1",
    )
    .bind(customer)
    .bind(today.to_string())
    .bind(reason)
    .fetch_optional(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    if noted.is_none() {
        repo::event(
            conn,
            Actor::System,
            Some(customer),
            "auto_skipped",
            json!({ "reason": reason, "on": today }),
        )
        .await?;
    }
    Ok(())
}

async fn one<F, Fut>(pool: &PgPool, customer: Uuid, today: NaiveDate, send: &F) -> Result<Done, E>
where
    F: Fn(String, repo::Prepared) -> Fut,
    Fut: Future<Output = Result<(), E>>,
{
    let mut tx = pool.begin().await.map_err(RepositoryError::from)?;
    let outcome = repo::prepare(
        &mut tx,
        customer,
        Channel::Email,
        None,
        Actor::System,
        today,
        Mode::Automatic,
    )
    .await?;
    match outcome {
        Outcome::Nothing => Ok(Done::Nothing),
        Outcome::Skipped(reason) => {
            note_skip(&mut tx, customer, reason, today).await?;
            tx.commit().await.map_err(RepositoryError::from)?;
            Ok(Done::Skipped)
        }
        Outcome::Ready(prepared) => {
            tx.commit().await.map_err(RepositoryError::from)?;
            let id = prepared.communication_id;
            let to = prepared.email_to.clone().unwrap_or_default();
            let sent = send(to, *prepared).await;
            crate::handler::settle(pool, id, sent.is_ok()).await;
            match sent {
                Ok(()) => Ok(Done::Sent),
                Err(e) => {
                    tracing::warn!("Automatic follow-up {customer}: not sent: {e}");
                    Ok(Done::Failed)
                }
            }
        }
    }
}

/// Sends what is due in one company on `today`. `send` delivers the
/// message after the commit (the mail transport; tests pass their own).
pub async fn run_company<F, Fut>(pool: &PgPool, today: NaiveDate, send: F) -> Result<RunResult, E>
where
    F: Fn(String, repo::Prepared) -> Fut,
    Fut: Future<Output = Result<(), E>>,
{
    let mut result = RunResult::default();
    let candidates = {
        let mut conn = pool.acquire().await.map_err(RepositoryError::from)?;
        repo::automatic_candidates(&mut conn, today).await?
    };
    for customer in candidates {
        match one(pool, customer, today, &send).await {
            Ok(Done::Sent) => result.sent += 1,
            Ok(Done::Skipped) => result.skipped += 1,
            Ok(Done::Failed) => result.failed += 1,
            Ok(Done::Nothing) => {}
            Err(e) => {
                tracing::warn!("Automatic follow-up {customer}: {e}");
                result.failed += 1;
            }
        }
    }
    Ok(result)
}

/// The module of this crate (ADR 0017).
pub const MODULE: &str = "followup";

/// [`run_company`] for a company where the follow-up is active, under its
/// job lock; `None` (nothing done) where it is not active or another
/// process runs it.
pub async fn run_company_if_active<F, Fut>(
    pool: &PgPool,
    today: NaiveDate,
    send: F,
) -> Result<Option<RunResult>, E>
where
    F: Fn(String, repo::Prepared) -> Fut,
    Fut: std::future::Future<Output = Result<(), E>>,
{
    if !obvia::modules::repository::is_active(pool, MODULE).await {
        return Ok(None);
    }
    // Backlog 20: one process at a time per company; another that holds
    // the lock does the run (`None`, nothing done here).
    obvia::common::job_lock::run_locked(pool, JOB, run_company(pool, today, send))
        .await
        .transpose()
}

/// The job lock of the automatic follow-up (`obvia::common::job_lock`).
pub const JOB: &str = "followup";

/// One run over all companies.
pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Follow-up task: companies not read: {e}");
            return;
        }
    };
    let today = obvia::countries::eu::today();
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
        match run_company_if_active(&pool, today, send).await {
            Ok(Some(r)) if r.sent + r.failed > 0 => tracing::info!(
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
