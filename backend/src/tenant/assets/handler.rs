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

//! The routes of the fixed assets. Each runs one transaction on the
//! company database (the helpers of the stock valuation).

use crate::common::AppStateInterface;
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::HandlerResult;
use crate::manager::auth::dto::claims::Claims;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::assets::dto::*;
use crate::tenant::assets::export;
use crate::tenant::assets::repository::{self as repo, R};
use crate::tenant::sales::handler::pdf_response;
use crate::tenant::stock_valuation::handler::{begin, conn, ctx, fail, finish};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;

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

#[utoipa::path(
    get, path = "/api/assets/settings", tag = "Assets",
    summary = "The asset settings: threshold, automatic posting, journal, gain and loss accounts",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::AssetSettings>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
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
    put, path = "/api/assets/settings", tag = "Assets",
    summary = "Save the asset settings",
    request_body = SettingsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::AssetSettings>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SettingsInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::save_settings(conn(&mut tx), &input).await
    })
}

#[utoipa::path(
    get, path = "/api/assets/models", tag = "Assets",
    summary = "The asset models (Odoo: asset models)",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::assets::model::AssetModel>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn models<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::models(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/models", tag = "Assets",
    summary = "Create or change an asset model",
    request_body = ModelInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::AssetModel>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_model<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ModelInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::save_model(
        conn(&mut tx),
        &input,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/assets/models/delete", tag = "Assets",
    summary = "Delete an unused asset model",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_model<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::delete_model(conn(&mut tx), input.id).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/models/from_template", tag = "Assets",
    summary = "Create an asset model from a suggestion of the country pack",
    request_body = TemplateInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::AssetModel>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn model_from_template<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<TemplateInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::model_from_template(conn(&mut tx), &input.key, c.sub).await
    })
}

#[utoipa::path(
    get, path = "/api/assets/list", tag = "Assets",
    summary = "The assets, optionally of one status",
    params(ListQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::assets::model::AssetRow>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<ListQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::list(conn(&mut tx), q.status.as_deref().filter(|s| !s.is_empty())).await
    })
}

#[utoipa::path(
    get, path = "/api/assets/get", tag = "Assets",
    summary = "An asset with its depreciation board and history",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::get(conn(&mut tx), q.uuid).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/save", tag = "Assets",
    summary = "Create or change a draft asset",
    request_body = AssetInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<AssetInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::save(
        conn(&mut tx),
        &input,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/assets/delete", tag = "Assets",
    summary = "Delete a draft asset",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::delete(conn(&mut tx), input.id, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/confirm", tag = "Assets",
    summary = "Confirm a draft asset: the board is computed, nothing is posted until lines are due",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn confirm<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::confirm(conn(&mut tx), input.id).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/pause", tag = "Assets",
    summary = "Pause an asset: the depreciation up to the day is posted",
    request_body = DateInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn pause<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<DateInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::pause(
        conn(&mut tx),
        input.id,
        input.date,
        c.today,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/assets/resume", tag = "Assets",
    summary = "Resume a paused asset",
    request_body = DateInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn resume<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<DateInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::resume(
        conn(&mut tx),
        input.id,
        input.date,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/assets/post_until", tag = "Assets",
    summary = "Post the depreciation lines due up to a date",
    request_body = PostUntilInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::PostResult>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn post_until<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<PostUntilInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::post_until(
        conn(&mut tx),
        input.id,
        input.date,
        c.today,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/assets/modify", tag = "Assets",
    summary = "Modify the depreciation: a new value and duration from a date",
    request_body = ModifyInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn modify<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ModifyInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::modify(
        conn(&mut tx),
        &input,
        c.today,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/assets/dispose", tag = "Assets",
    summary = "Sell or dispose of an asset",
    request_body = DisposeInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn dispose<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<DisposeInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::dispose(
        conn(&mut tx),
        &input,
        c.today,
        c.sub
    )
    .await)
}

#[utoipa::path(
    get, path = "/api/assets/purchase_lines", tag = "Assets",
    summary = "Purchase invoice lines on an asset account without an asset",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::assets::model::PurchaseCandidate>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn purchase_lines<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::purchase_candidates(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/purchase_lines/dismiss", tag = "Assets",
    summary = "Dismiss a purchase invoice line: it does not become an asset (also not automatically)",
    request_body = LineInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn dismiss_purchase_line<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<LineInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::dismiss_purchase_line(conn(&mut tx), input.line_id, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/assets/from_purchase", tag = "Assets",
    summary = "Create a draft asset from a purchase invoice line",
    request_body = FromPurchaseInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Asset>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn from_purchase<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<FromPurchaseInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::from_purchase(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    get, path = "/api/assets/register", tag = "Assets",
    summary = "The asset register of a period",
    params(RegisterQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::Register>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn register<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<RegisterQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::register(conn(&mut tx), q.date_from, q.date_to).await
    })
}

#[utoipa::path(
    get, path = "/api/assets/count", tag = "Assets",
    summary = "Drafts to confirm, depreciation lines due, purchase lines for the start page",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::assets::model::AssetTodo>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn count<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::todo(
        conn(&mut tx),
        c.today
    )
    .await)
}

async fn register_of<A: AppStateInterface>(
    claims: &Claims,
    app: &Arc<A>,
    q: &RegisterQuery,
) -> R<crate::tenant::assets::model::Register> {
    let c = ctx(claims, app)?;
    let mut tx = begin(&c).await?;
    repo::register(conn(&mut tx), q.date_from, q.date_to).await
}

#[utoipa::path(
    get, path = "/api/assets/register_csv", tag = "Assets",
    summary = "The asset register as CSV",
    params(RegisterQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "CSV", content_type = "text/csv", body = String), (status = 401, description = "Authentication required"))
)]
pub async fn register_csv<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<RegisterQuery>,
) -> HandlerResult {
    match register_of(&claims, &app_state, &q).await {
        Ok(register) => Ok((
            StatusCode::OK,
            [
                (
                    axum::http::header::CONTENT_TYPE,
                    "text/csv; charset=utf-8".to_string(),
                ),
                (
                    axum::http::header::CONTENT_DISPOSITION,
                    format!(
                        "attachment; filename=\"asset-register-{}.csv\"",
                        register.date_to
                    ),
                ),
            ],
            export::table(&register, true).csv().into_bytes(),
        )
            .into_response()),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/assets/register_pdf", tag = "Assets",
    summary = "The asset register as PDF",
    params(RegisterQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf"), (status = 401, description = "Authentication required"))
)]
pub async fn register_pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<RegisterQuery>,
) -> HandlerResult {
    let result = async {
        let register = register_of(&claims, &app_state, &q).await?;
        let pdf = export::table(&register, false)
            .pdf()
            .map_err(|e| E::Internal(e.to_string()))?;
        Ok::<_, E>((pdf, register.date_to))
    }
    .await;
    match result {
        Ok((pdf, to)) => pdf_response(pdf, &format!("asset-register-{to}.pdf")),
        Err(e) => fail(app_state, e).await,
    }
}
