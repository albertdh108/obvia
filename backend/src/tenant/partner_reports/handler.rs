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

//! The routes of the partner reports: the report as JSON, CSV or PDF.

use crate::common::AppStateInterface;
use crate::common::error::RepositoryError;
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::dto::claims::Claims;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::partner_reports::export;
use crate::tenant::partner_reports::model::{AgedReport, PartnerLedger, Side};
use crate::tenant::partner_reports::repository::{self as repo, R};
use crate::tenant::sales::handler::{pdf_response, respond};
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use chrono::{Datelike, NaiveDate, Utc};
use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;
use uuid::Uuid;

#[derive(Debug, Deserialize, IntoParams)]
pub struct AgedQuery {
    /// receivable or payable.
    #[param(value_type = String)]
    pub side: Side,
    /// The report date, YYYY-MM-DD; today when absent.
    pub as_of: Option<NaiveDate>,
    /// Only this partner.
    pub partner_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct LedgerQuery {
    /// receivable or payable.
    #[param(value_type = String)]
    pub side: Side,
    /// First day, YYYY-MM-DD; the first of the year when absent.
    pub date_from: Option<NaiveDate>,
    /// Last day, YYYY-MM-DD; today when absent.
    pub date_to: Option<NaiveDate>,
    /// Only this partner.
    pub partner_id: Option<Uuid>,
}

fn today(claims: &Claims) -> NaiveDate {
    match claims.tz() {
        Ok(tz) => Utc::now().with_timezone(&tz).date_naive(),
        Err(_) => Utc::now().date_naive(),
    }
}

async fn pool<A: AppStateInterface>(claims: &Claims, app: &Arc<A>) -> R<Arc<sqlx::PgPool>> {
    let tenant = claims.active_tenant().ok_or(E::Unauthorized)?;
    Ok(app.get_tenant_pool(tenant)?)
}

async fn aged_report<A: AppStateInterface>(
    claims: &Claims,
    app: &Arc<A>,
    q: &AgedQuery,
) -> R<AgedReport> {
    let pool = pool(claims, app).await?;
    let mut tx = pool.begin().await.map_err(RepositoryError::from)?;
    // One snapshot for the documents and the ledger.
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(RepositoryError::from)?;
    let as_of = q.as_of.unwrap_or_else(|| today(claims));
    repo::aged(&mut tx, q.side, as_of, q.partner_id).await
}

async fn ledger_report<A: AppStateInterface>(
    claims: &Claims,
    app: &Arc<A>,
    q: &LedgerQuery,
) -> R<PartnerLedger> {
    let pool = pool(claims, app).await?;
    let mut tx = pool.begin().await.map_err(RepositoryError::from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(RepositoryError::from)?;
    let to = q.date_to.unwrap_or_else(|| today(claims));
    let from = q
        .date_from
        .or_else(|| NaiveDate::from_ymd_opt(to.year(), 1, 1))
        .unwrap_or(to);
    repo::partner_ledger(&mut tx, q.side, from, to, q.partner_id).await
}

async fn fail<A: AppStateInterface>(app: Arc<A>, e: E) -> HandlerResult {
    Err(map_handler_err(Err::<(), E>(e), app).await.unwrap_err())
}

fn csv_response(text: String, file_name: &str) -> HandlerResult {
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{file_name}\""),
            ),
        ],
        text,
    )
        .into_response())
}

/// The file name of an export, e.g. `aged_receivable_2026-12-23.csv`.
fn file_name(prefix: &str, side: Side, date: NaiveDate, extension: &str) -> String {
    format!("{prefix}_{}_{date}.{extension}", side.key())
}

#[utoipa::path(
    get, path = "/api/partner_reports/aged", tag = "Accounting",
    summary = "Aged receivable or payable: open items per partner by days past due (Not due, 1-30, 31-60, 61-90, 91-120, Older)",
    params(AgedQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, AgedReport>), (status = 401, description = "Authentication required"))
)]
pub async fn aged<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<AgedQuery>,
) -> HandlerResult {
    match aged_report(&claims, &app_state, &q).await {
        Ok(report) => respond(app_state, StatusCode::OK, report).await,
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/partner_reports/aged/csv", tag = "Accounting",
    summary = "The aged receivable or payable as CSV",
    params(AgedQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "CSV", content_type = "text/csv", body = String), (status = 401, description = "Authentication required"))
)]
pub async fn aged_csv<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<AgedQuery>,
) -> HandlerResult {
    match aged_report(&claims, &app_state, &q).await {
        Ok(report) => csv_response(
            export::aged_csv(&report),
            &file_name("aged", report.side, report.as_of, "csv"),
        ),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/partner_reports/aged/pdf", tag = "Accounting",
    summary = "The aged receivable or payable as PDF",
    params(AgedQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf"), (status = 401, description = "Authentication required"))
)]
pub async fn aged_pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<AgedQuery>,
) -> HandlerResult {
    let result = match aged_report(&claims, &app_state, &q).await {
        Ok(report) => export::aged_pdf(&report)
            .map(|pdf| (pdf, file_name("aged", report.side, report.as_of, "pdf")))
            .map_err(|e| E::Internal(e.to_string())),
        Err(e) => Err(e),
    };
    match result {
        Ok((pdf, name)) => pdf_response(pdf, &name),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/partner_reports/partner_ledger", tag = "Accounting",
    summary = "Partner ledger: the movements on the receivable or payable accounts per partner, with running balance",
    params(LedgerQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, PartnerLedger>), (status = 401, description = "Authentication required"), (status = 422, description = "Invalid period"))
)]
pub async fn partner_ledger<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<LedgerQuery>,
) -> HandlerResult {
    match ledger_report(&claims, &app_state, &q).await {
        Ok(ledger) => respond(app_state, StatusCode::OK, ledger).await,
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/partner_reports/partner_ledger/csv", tag = "Accounting",
    summary = "The partner ledger as CSV",
    params(LedgerQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "CSV", content_type = "text/csv", body = String), (status = 401, description = "Authentication required"), (status = 422, description = "Invalid period"))
)]
pub async fn partner_ledger_csv<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<LedgerQuery>,
) -> HandlerResult {
    match ledger_report(&claims, &app_state, &q).await {
        Ok(ledger) => csv_response(
            export::ledger_csv(&ledger),
            &file_name("partner_ledger", ledger.side, ledger.date_to, "csv"),
        ),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/partner_reports/partner_ledger/pdf", tag = "Accounting",
    summary = "The partner ledger as PDF",
    params(LedgerQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf"), (status = 401, description = "Authentication required"), (status = 422, description = "Invalid period"))
)]
pub async fn partner_ledger_pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<LedgerQuery>,
) -> HandlerResult {
    let result = match ledger_report(&claims, &app_state, &q).await {
        Ok(ledger) => export::ledger_pdf(&ledger)
            .map(|pdf| {
                let name = file_name("partner_ledger", ledger.side, ledger.date_to, "pdf");
                (pdf, name)
            })
            .map_err(|e| E::Internal(e.to_string())),
        Err(e) => Err(e),
    };
    match result {
        Ok((pdf, name)) => pdf_response(pdf, &name),
        Err(e) => fail(app_state, e).await,
    }
}
