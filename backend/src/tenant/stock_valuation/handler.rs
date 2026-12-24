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

//! The routes of the stock valuation. Each runs one transaction on the
//! company database: committed when the step succeeds, rolled back
//! otherwise.

use crate::common::AppStateInterface;
use crate::common::error::RepositoryError;
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::dto::claims::Claims;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::sales::handler::{pdf_response, respond};
use crate::tenant::stock_valuation::dto::*;
use crate::tenant::stock_valuation::export;
use crate::tenant::stock_valuation::repository::{self as repo, R};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{NaiveDate, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::sync::Arc;
use uuid::Uuid;

pub(crate) struct Ctx {
    pub pool: Arc<PgPool>,
    pub sub: Uuid,
    pub today: NaiveDate,
}

pub(crate) fn ctx<A: AppStateInterface>(claims: &Claims, app: &Arc<A>) -> R<Ctx> {
    let tenant = claims.active_tenant().ok_or(E::Unauthorized)?;
    let today = match claims.tz() {
        Ok(tz) => Utc::now().with_timezone(&tz).date_naive(),
        Err(_) => Utc::now().date_naive(),
    };
    Ok(Ctx {
        pool: app.get_tenant_pool(tenant)?,
        sub: claims.sub(),
        today,
    })
}

pub(crate) async fn begin(ctx: &Ctx) -> R<Transaction<'static, Postgres>> {
    Ok(ctx.pool.begin().await.map_err(RepositoryError::from)?)
}

pub(crate) async fn fail<A: AppStateInterface>(app: Arc<A>, e: E) -> HandlerResult {
    Err(map_handler_err(Err::<(), E>(e), app).await.unwrap_err())
}

/// Commits on success and answers with `data`; rolls back otherwise.
pub(crate) async fn finish<A: AppStateInterface, T: Serialize + Send + Sync>(
    app: Arc<A>,
    tx: Transaction<'static, Postgres>,
    result: R<T>,
    status: StatusCode,
) -> HandlerResult {
    match result {
        Ok(data) => {
            if let Err(e) = tx.commit().await {
                return fail(app, E::Repository(e.into())).await;
            }
            respond(app, status, data).await
        }
        Err(e) => {
            drop(tx);
            fail(app, e).await
        }
    }
}

pub(crate) fn conn<'a>(tx: &'a mut Transaction<'static, Postgres>) -> &'a mut PgConnection {
    tx
}

/// Runs `$body` (an expression using `tx`, `c`) in a transaction.
macro_rules! run {
    ($app:expr, $claims:expr, $status:expr, |$tx:ident, $c:ident| $body:expr) => {{
        let $c = match ctx(&$claims, &$app) {
            Ok(c) => c,
            Err(e) => return fail($app, e).await,
        };
        let mut $tx = match begin(&$c).await {
            Ok(tx) => tx,
            Err(e) => return fail($app, e).await,
        };
        let result = $body;
        finish($app, $tx, result, $status).await
    }};
}

fn download(body: Vec<u8>, content_type: &'static str, file_name: &str) -> HandlerResult {
    Ok((
        StatusCode::OK,
        [
            (axum::http::header::CONTENT_TYPE, content_type.to_string()),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{file_name}\""),
            ),
        ],
        body,
    )
        .into_response())
}

#[utoipa::path(
    get, path = "/api/stock_valuation/settings", tag = "Stock valuation",
    summary = "The valuation settings: start date, journal, what waits",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::Settings>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::settings(conn(&mut tx)).await
    })
}

#[utoipa::path(
    put, path = "/api/stock_valuation/settings", tag = "Stock valuation",
    summary = "Save the start date and the journal of the valuation",
    request_body = SettingsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::Settings>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SettingsInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::save_settings(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    get, path = "/api/stock_valuation/categories", tag = "Stock valuation",
    summary = "The product categories of the valuation (cost method, automated or manual, accounts)",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::Category>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn categories<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::categories(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/stock_valuation/categories", tag = "Stock valuation",
    summary = "Create or change a product category of the valuation",
    request_body = CategoryInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::Category>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_category<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<CategoryInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::save_category(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/stock_valuation/categories/delete", tag = "Stock valuation",
    summary = "Delete an unused product category",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_category<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::delete_category(conn(&mut tx), input.id).await
    })
}

#[utoipa::path(
    get, path = "/api/stock_valuation/products", tag = "Stock valuation",
    summary = "The products with their category, cost, weight, volume and value",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::ProductValuation>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn products<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::products(conn(&mut tx)).await
    })
}

#[utoipa::path(
    put, path = "/api/stock_valuation/products", tag = "Stock valuation",
    summary = "Save the valuation data of a product",
    request_body = ProductInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::ProductValuation>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_product<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ProductInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::save_product(conn(&mut tx), &input).await
    })
}

#[utoipa::path(
    get, path = "/api/stock_valuation/layers", tag = "Stock valuation",
    summary = "The valuation layers (all products or one)",
    params(LayersQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::LayerRow>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn layers<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<LayersQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::layers(conn(&mut tx), q.product_id).await
    })
}

#[utoipa::path(
    post, path = "/api/stock_valuation/run", tag = "Stock valuation",
    summary = "Value the movements not valued yet and post the entries that wait",
    request_body = crate::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::RunResult>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn run_now<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::run(
        conn(&mut tx),
        c.sub
    )
    .await)
}

#[utoipa::path(
    get, path = "/api/stock_valuation/opening", tag = "Stock valuation",
    summary = "The opening stock to enter: per product the quantity on the start date",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::OpeningProposal>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn opening_proposal<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::opening_proposal(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/stock_valuation/opening", tag = "Stock valuation",
    summary = "Enter the opening stock with a unit cost per product",
    request_body = OpeningInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::RunResult>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn opening<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<OpeningInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| {
        repo::opening(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/stock_valuation/price_difference", tag = "Stock valuation",
    summary = "Book the price difference between the vendor bill and a receipt",
    request_body = PriceDifferenceInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::Created>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn price_difference<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<PriceDifferenceInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| {
        repo::price_difference(conn(&mut tx), &input, c.sub)
            .await
            .map(|id| crate::tenant::stock_valuation::model::Created { id })
    })
}

#[utoipa::path(
    get, path = "/api/stock_valuation/report", tag = "Stock valuation",
    summary = "The Stock Valuation report on a date, with the stock accounts against the books",
    params(AsOfQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::ValuationReport>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn report<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<AsOfQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::report(
        conn(&mut tx),
        q.date.unwrap_or(c.today)
    )
    .await)
}

#[utoipa::path(
    get, path = "/api/stock_valuation/closings", tag = "Stock valuation",
    summary = "The closing entries of the manual valuation",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::Closing>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn closings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::closings(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/stock_valuation/closing", tag = "Stock valuation",
    summary = "Book the stock variation of the manual valuation on a date",
    request_body = ClosingInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::Closing>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn closing<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ClosingInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| {
        repo::closing(conn(&mut tx), input.date, c.sub).await
    })
}

#[utoipa::path(
    get, path = "/api/stock_valuation/count", tag = "Stock valuation",
    summary = "Movements not valued and entries waiting (start page)",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::TodoCount>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn count<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::todo(conn(&mut tx))
            .await
            .map(|(pending_movements, waiting_entries, failed)| {
                crate::tenant::stock_valuation::model::TodoCount {
                    pending_movements,
                    waiting_entries,
                    failed,
                }
            })
    })
}

#[utoipa::path(
    get, path = "/api/landed_costs/list", tag = "Stock valuation",
    summary = "The landed costs",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::LandedCostHead>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn landed_costs<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::landed_costs(conn(&mut tx)).await
    })
}

#[utoipa::path(
    get, path = "/api/landed_costs/get", tag = "Stock valuation",
    summary = "A landed cost with its lines, receipts and split",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::LandedCost>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn landed_cost<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::landed_cost(conn(&mut tx), q.uuid).await
    })
}

#[utoipa::path(
    get, path = "/api/landed_costs/receipts", tag = "Stock valuation",
    summary = "The receipts (incoming layers) a landed cost can go to",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::stock_valuation::model::Receipt>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn landed_cost_receipts<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::receipts(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/landed_costs/save", tag = "Stock valuation",
    summary = "Create or change a draft landed cost",
    request_body = LandedCostInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::LandedCost>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_landed_cost<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<LandedCostInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::save_landed_cost(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/landed_costs/delete", tag = "Stock valuation",
    summary = "Delete a draft landed cost",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_landed_cost<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::delete_landed_cost(conn(&mut tx), input.id).await
    })
}

#[utoipa::path(
    post, path = "/api/landed_costs/cancel", tag = "Stock valuation",
    summary = "Cancel a draft landed cost",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::LandedCost>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn cancel_landed_cost<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::cancel_landed_cost(conn(&mut tx), input.id).await
    })
}

#[utoipa::path(
    post, path = "/api/landed_costs/validate", tag = "Stock valuation",
    summary = "Validate a landed cost: the costs go to the layers and the entry is posted",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::stock_valuation::model::LandedCost>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn validate_landed_cost<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::validate_landed_cost(conn(&mut tx), input.id, c.sub).await
    })
}

async fn report_of<A: AppStateInterface>(
    claims: &Claims,
    app: &Arc<A>,
    date: Option<NaiveDate>,
) -> R<crate::tenant::stock_valuation::model::ValuationReport> {
    let c = ctx(claims, app)?;
    let mut tx = begin(&c).await?;
    repo::report(conn(&mut tx), date.unwrap_or(c.today)).await
}

#[utoipa::path(
    get, path = "/api/stock_valuation/report_csv", tag = "Stock valuation",
    summary = "The Stock Valuation report as CSV",
    params(AsOfQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "CSV", content_type = "text/csv", body = String), (status = 401, description = "Authentication required"))
)]
pub async fn report_csv<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<AsOfQuery>,
) -> HandlerResult {
    match report_of(&claims, &app_state, q.date).await {
        Ok(report) => download(
            export::table(&report, true).csv().into_bytes(),
            "text/csv; charset=utf-8",
            &format!("stock-valuation-{}.csv", report.as_of),
        ),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/stock_valuation/report_pdf", tag = "Stock valuation",
    summary = "The Stock Valuation report as PDF",
    params(AsOfQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf"), (status = 401, description = "Authentication required"))
)]
pub async fn report_pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<AsOfQuery>,
) -> HandlerResult {
    let result = async {
        let report = report_of(&claims, &app_state, q.date).await?;
        let pdf = export::table(&report, false)
            .pdf()
            .map_err(|e| E::Internal(e.to_string()))?;
        Ok::<_, E>((pdf, report.as_of))
    }
    .await;
    match result {
        Ok((pdf, as_of)) => pdf_response(pdf, &format!("stock-valuation-{as_of}.pdf")),
        Err(e) => fail(app_state, e).await,
    }
}
