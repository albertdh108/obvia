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

//! The routes of the approvals: the screen Goedkeuringen (list, detail,
//! approve, reject; decision 37 proposed: `approvals:view`, and
//! `approvals:approve` with the permission of the request's operation),
//! the policy in Settings > Integraties (`integrations:view` to read,
//! `integrations:administer` to change), and the status of a key's own
//! request (`GET /api/v1/approvals/get`).

use crate::execute::{self, Executor};
use crate::model::{
    ApprovalStatus, ApprovalView, DecisionInput, IdQuery, ListQuery, PendingCount, Policy,
    PolicyInput,
};
use crate::operations;
use crate::repository::{self as repo, Fail};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use obvia::access::check::{Gate, Refusal};
use obvia::access::{Action, Module, Permission};
use obvia::common::AppStateInterface;
use obvia::common::dto::{EmptyType, SuccessResponseBuilder};
use obvia::common::error::v2::{AppError, AppErrorVisibility};
use obvia::common::handler::{HandlerResult, map_handler_err};
use obvia::manager::auth::dto::claims::Claims;
use obvia::manager::auth::middleware::AuthenticatedUser;
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

fn user_error(status: StatusCode, body: serde_json::Value) -> AppError {
    AppError::new(
        tracing::Level::INFO,
        status,
        AppErrorVisibility::UserFacing,
        body,
    )
}

impl From<Fail> for AppError {
    fn from(fail: Fail) -> Self {
        match fail {
            Fail::NotFound => {
                user_error(StatusCode::NOT_FOUND, json!({"message": repo::NOT_FOUND}))
            }
            Fail::Conflict(message) => user_error(
                StatusCode::CONFLICT,
                json!({"message": message, "code": "approval_decided"}),
            ),
            Fail::Forbidden(message) => user_error(
                StatusCode::FORBIDDEN,
                json!({"message": message, "code": "four_eyes"}),
            ),
            Fail::Invalid(message, value) => user_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": message, "value": value}),
            ),
            Fail::Repo(e) => AppError::new(
                tracing::Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": e.to_string()}),
            ),
        }
    }
}

async fn ok<A: AppStateInterface, D: Serialize + Send + Sync>(
    app: Arc<A>,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(data)
            .build(),
        app,
    )
    .await?
    .into_response())
}

fn tenant_of(claims: &Claims) -> Result<Uuid, AppError> {
    claims
        .active_tenant()
        .ok_or_else(|| AppError::from(Refusal::NoCompany))
}

fn pool_of<A: AppStateInterface>(
    app: &Arc<A>,
    tenant: Uuid,
) -> Result<Arc<sqlx::PgPool>, AppError> {
    app.get_tenant_pool(tenant)
        .map_err(|e| AppError::from(Fail::Repo(sqlx::Error::Protocol(e.to_string()))))
}

fn view_permission() -> Permission {
    Permission::Grant(Module::Approvals, Action::View)
}

#[utoipa::path(
    get, path = "/api/approvals/list", tag = "Approvals",
    summary = "The approval requests of integrations: pending (default), approved, rejected, expired, cancelled or all",
    params(ListQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Requests, newest first, at most 500", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<ApprovalView>>),
        (status = 403, description = "Needs approvals:view")
    )
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Query(query): Query<ListQuery>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let list = repo::list(&pool, query.status.as_deref())
        .await
        .map_err(AppError::from)?;
    ok(app, list).await
}

#[utoipa::path(
    get, path = "/api/approvals/pending_count", tag = "Approvals",
    summary = "How many requests wait for a decision (the dashboard)",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Count", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, PendingCount>),
        (status = 403, description = "Needs approvals:view")
    )
)]
pub async fn pending_count<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let pending = repo::pending_count(&pool).await.map_err(AppError::from)?;
    ok(app, PendingCount { pending }).await
}

#[utoipa::path(
    get, path = "/api/approvals/get", tag = "Approvals",
    summary = "One approval request: for an API key its own request (status and outcome), for a person with approvals:view every detail",
    description = "Version 1 (`/api/v1/approvals/get`): an API key reads the requests it made, answered with 202 approval_required by an operation the company's policy names (docs/approvals.md). The status moves from pending to executed, failed, rejected, expired or cancelled; once executed, result_status and result_body are the operation's own answer. Another integration's request answers 404.",
    params(IdQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The request", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, ApprovalStatus>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "A person needs approvals:view"),
        (status = 404, description = "Not found, another integration's, or the app Goedkeuringen is not active")
    )
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Extension(gate): Extension<Gate>,
    Query(query): Query<IdQuery>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    if let Some(key) = claims.key() {
        let status = repo::status_of(&pool, query.uuid, key.integration_id)
            .await
            .map_err(AppError::from)?;
        return ok(app, status).await;
    }
    gate.check(&claims, view_permission())
        .await
        .map_err(AppError::from)?;
    let view = repo::get(&pool, query.uuid).await.map_err(AppError::from)?;
    ok(app, view).await
}

/// The operation of a request, and the check that the person holds its
/// permission (decision 37: approve with the right to do it oneself).
async fn may_decide(gate: &Gate, claims: &Claims, view: &ApprovalView) -> Result<(), AppError> {
    let op = operations::by_key(&view.operation)
        .ok_or_else(|| AppError::from(Fail::Invalid(repo::UNKNOWN_OPERATION, None)))?;
    if claims.key().is_some() {
        return Err(AppError::from(Fail::Forbidden(repo::PERSON_ONLY)));
    }
    gate.check(claims, op.permission())
        .await
        .map(|_| ())
        .map_err(AppError::from)
}

#[utoipa::path(
    post, path = "/api/approvals/approve", tag = "Approvals",
    summary = "Approve a pending request: it runs now, as the integration with its key's current rights; the answer is the request with its outcome",
    request_body = DecisionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Approved and run (status executed or failed)", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, ApprovalView>),
        (status = 403, description = "Needs approvals:approve and the permission of the operation; never the integration itself"),
        (status = 404, description = "Not found"),
        (status = 409, description = "Already decided, or expired")
    )
)]
pub async fn approve<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Extension(gate): Extension<Gate>,
    Extension(executor): Extension<Executor>,
    parts: Parts,
    Json(input): Json<DecisionInput>,
) -> HandlerResult {
    let tenant = tenant_of(&claims)?;
    let pool = pool_of(&app, tenant)?;
    let view = repo::get(&pool, input.id).await.map_err(AppError::from)?;
    may_decide(&gate, &claims, &view).await?;
    let approved = repo::approve(&pool, input.id, claims.sub(), input.note.trim())
        .await
        .map_err(AppError::from)?;
    let (status, body) =
        execute::run(&app, &executor, &pool, tenant, &approved, &parts.extensions).await;
    repo::finish(&pool, &approved, status, &body)
        .await
        .map_err(AppError::from)?;
    let view = repo::get(&pool, input.id).await.map_err(AppError::from)?;
    ok(app, view).await
}

#[utoipa::path(
    post, path = "/api/approvals/reject", tag = "Approvals",
    summary = "Reject a pending request: nothing runs",
    request_body = DecisionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Rejected", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, ApprovalView>),
        (status = 403, description = "Needs approvals:approve and the permission of the operation"),
        (status = 404, description = "Not found"),
        (status = 409, description = "Already decided, or expired")
    )
)]
pub async fn reject<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Extension(gate): Extension<Gate>,
    Json(input): Json<DecisionInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let view = repo::get(&pool, input.id).await.map_err(AppError::from)?;
    may_decide(&gate, &claims, &view).await?;
    repo::reject(&pool, input.id, claims.sub(), input.note.trim())
        .await
        .map_err(AppError::from)?;
    let view = repo::get(&pool, input.id).await.map_err(AppError::from)?;
    ok(app, view).await
}

#[utoipa::path(
    get, path = "/api/approvals/policy", tag = "Approvals",
    summary = "The approval policy: per operation of version 1 and per integration, and the expiry",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Policy", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Policy>),
        (status = 403, description = "Needs integrations:view")
    )
)]
pub async fn policy<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let policy = repo::policy(&pool).await.map_err(AppError::from)?;
    ok(app, policy).await
}

#[utoipa::path(
    put, path = "/api/approvals/policy/update", tag = "Approvals",
    summary = "Change the approval policy (the bedrijfsbeheerder); audited with the old and new values",
    request_body = PolicyInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The policy after the change", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Policy>),
        (status = 403, description = "Needs integrations:administer"),
        (status = 422, description = "Unknown operation or mode, a threshold on an operation without amount, expiry outside 1 to 30 days")
    )
)]
pub async fn update_policy<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Json(input): Json<PolicyInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| AppError::from(Fail::Repo(e)))?;
    repo::save_policy(&mut tx, claims.sub(), &input)
        .await
        .map_err(AppError::from)?;
    tx.commit()
        .await
        .map_err(|e| AppError::from(Fail::Repo(e)))?;
    let policy = repo::policy(&pool).await.map_err(AppError::from)?;
    ok(app, policy).await
}
