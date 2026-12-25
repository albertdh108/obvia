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

//! The routes of Settings > Integrations: integrations, their roles and
//! API keys (decision 32: `integrations:view` to see them,
//! `integrations:administer` to change them; only the bedrijfsbeheerder
//! holds either among the standard roles, and no API key ever does).

use crate::repository::{self as repo, Fail, IntegrationInput, KeyInput};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use obvia::access::check::Access;
use obvia::common::AppStateInterface;
use obvia::common::dto::{EmptyType, SuccessResponseBuilder};
use obvia::common::error::RepositoryError;
use obvia::common::error::v2::{AppError, AppErrorVisibility};
use obvia::common::handler::{HandlerResult, map_handler_err};
use obvia::manager::auth::middleware::AuthenticatedUser;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use utoipa::ToSchema;
use uuid::Uuid;

pub fn repo_error(e: RepositoryError) -> AppError {
    AppError::new(
        tracing::Level::ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        AppErrorVisibility::Internal,
        json!({"message": e.to_string()}),
    )
}

pub fn user_error(status: StatusCode, body: serde_json::Value) -> AppError {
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
            Fail::NotFound(message) => {
                user_error(StatusCode::NOT_FOUND, json!({"message": message}))
            }
            Fail::Invalid(message, Some(value)) => user_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": message, "value": value}),
            ),
            Fail::Invalid(message, None) => user_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": message}),
            ),
            Fail::NotHeld(permission) => user_error(
                StatusCode::FORBIDDEN,
                json!({"message": repo::NOT_HELD, "permission": permission}),
            ),
            Fail::Conflict(message) => {
                user_error(StatusCode::CONFLICT, json!({"message": message}))
            }
            Fail::Repo(e) => repo_error(e),
        }
    }
}

pub async fn ok<A: AppStateInterface, D: Serialize + Send + Sync>(
    app: Arc<A>,
    status: StatusCode,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(status)
            .data(data)
            .build(),
        app,
    )
    .await?
    .into_response())
}

pub fn tenant_of(claims: &obvia::manager::auth::dto::claims::Claims) -> Result<Uuid, AppError> {
    claims
        .active_tenant()
        .ok_or_else(|| AppError::from(obvia::access::check::Refusal::NoCompany))
}

pub fn pool_of<A: AppStateInterface>(
    app: &Arc<A>,
    tenant: Uuid,
) -> Result<Arc<sqlx::PgPool>, AppError> {
    app.get_tenant_pool(tenant).map_err(repo_error)
}

/// Runs a change in one transaction: committed when it succeeds.
macro_rules! in_tx {
    ($pool:expr, |$tx:ident| $body:expr) => {{
        let mut $tx = $pool
            .begin()
            .await
            .map_err(|e| repo_error(RepositoryError::from(e)))?;
        let value = $body.map_err(AppError::from)?;
        $tx.commit()
            .await
            .map_err(|e| repo_error(RepositoryError::from(e)))?;
        value
    }};
}

#[utoipa::path(
    get, path = "/api/integrations/list", tag = "Integrations",
    summary = "The integrations of the company with their roles and API keys (never a secret)",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Integrations", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<repo::IntegrationView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs integrations:view")
    )
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let list = repo::list(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::OK, list).await
}

#[utoipa::path(
    get, path = "/api/integrations/options", tag = "Integrations",
    summary = "The roles an integration may hold and the permissions an API key may have",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Options", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, repo::Options>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs integrations:view")
    )
)]
pub async fn options<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let options = repo::options(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::OK, options).await
}

/// `{ "id": "..." }`
#[derive(Debug, Deserialize, ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

#[utoipa::path(
    post, path = "/api/integrations/create", tag = "Integrations",
    summary = "Create an integration with roles of the company (never the bedrijfsbeheerder)",
    request_body = IntegrationInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "The integrations after the change", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<repo::IntegrationView>>),
        (status = 403, description = "Needs integrations:administer and the permissions of the roles"),
        (status = 409, description = "The name is taken"),
        (status = 422, description = "No role, an unknown role or the bedrijfsbeheerder role")
    )
)]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    Json(input): Json<IntegrationInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    in_tx!(pool, |tx| repo::create(
        &mut tx,
        claims.sub(),
        &access.granted,
        &input
    )
    .await);
    let list = repo::list(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::CREATED, list).await
}

#[utoipa::path(
    put, path = "/api/integrations/update", tag = "Integrations",
    summary = "Change an integration: name, description, active, roles",
    request_body = IntegrationInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The integrations after the change", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<repo::IntegrationView>>),
        (status = 403, description = "Needs integrations:administer and the permissions of new roles"),
        (status = 404, description = "Unknown integration"),
        (status = 422, description = "No role, an unknown role or the bedrijfsbeheerder role")
    )
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    Json(input): Json<IntegrationInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    in_tx!(pool, |tx| repo::update(
        &mut tx,
        claims.sub(),
        &access.granted,
        &input
    )
    .await);
    let list = repo::list(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::OK, list).await
}

#[utoipa::path(
    post, path = "/api/integrations/keys/create", tag = "Integrations",
    summary = "Create an API key; the whole key is in this answer only",
    request_body = KeyInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "The key, shown once", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, repo::CreatedKey>),
        (status = 403, description = "Needs integrations:administer and the permissions of the scopes"),
        (status = 404, description = "Unknown integration"),
        (status = 422, description = "No scope, a scope the integration's roles lack or keys never hold, an expiry in the past, a wrong address")
    )
)]
pub async fn create_key<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    Json(input): Json<KeyInput>,
) -> HandlerResult {
    let tenant = tenant_of(&claims)?;
    let pool = pool_of(&app, tenant)?;
    let created = in_tx!(pool, |tx| repo::create_key(
        &mut tx,
        tenant,
        claims.sub(),
        &access.granted,
        &input
    )
    .await);
    ok(app, StatusCode::CREATED, created).await
}

#[utoipa::path(
    post, path = "/api/integrations/keys/revoke", tag = "Integrations",
    summary = "Revoke an API key at once; it never works again",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The integrations after the change", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<repo::IntegrationView>>),
        (status = 403, description = "Needs integrations:administer"),
        (status = 404, description = "Unknown key")
    )
)]
pub async fn revoke_key<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Json(input): Json<IdInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    in_tx!(pool, |tx| repo::revoke_key(&mut tx, claims.sub(), input.id)
        .await);
    let list = repo::list(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::OK, list).await
}

// ---------------------------------------------------------------------------
// Webhooks (docs/webhooks.md)
// ---------------------------------------------------------------------------

use crate::webhooks::{self, WebhookInput};

#[utoipa::path(
    get, path = "/api/integrations/webhooks/list", tag = "Integrations",
    summary = "The webhooks of the company (never a secret)",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Webhooks", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<webhooks::WebhookView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs integrations:view")
    )
)]
pub async fn list_webhooks<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let list = webhooks::list(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::OK, list).await
}

/// `?uuid=<webhook id>`
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
pub struct UuidQuery {
    pub uuid: Uuid,
}

#[utoipa::path(
    get, path = "/api/integrations/webhooks/deliveries", tag = "Integrations",
    summary = "The last 100 deliveries of a webhook, newest first",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deliveries", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<webhooks::DeliveryView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs integrations:view")
    )
)]
pub async fn deliveries<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::extract::Query(query): axum::extract::Query<UuidQuery>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let list = webhooks::deliveries(&pool, query.uuid)
        .await
        .map_err(AppError::from)?;
    ok(app, StatusCode::OK, list).await
}

#[utoipa::path(
    post, path = "/api/integrations/webhooks/create", tag = "Integrations",
    summary = "Create a webhook of an integration; its signing secret is in this answer only",
    request_body = WebhookInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "The webhook and its secret, shown once", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, webhooks::SavedWebhook>),
        (status = 403, description = "Needs integrations:administer and the view permission of the events"),
        (status = 404, description = "Unknown integration"),
        (status = 422, description = "A wrong or internal URL, no event, an unknown event or one the integration may not see")
    )
)]
pub async fn create_webhook<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    Json(input): Json<WebhookInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let local = app.config().integrations().allow_local_webhooks;
    let saved = in_tx!(pool, |tx| webhooks::create(
        &mut tx,
        claims.sub(),
        &access.granted,
        &input,
        local
    )
    .await);
    ok(app, StatusCode::CREATED, saved).await
}

#[utoipa::path(
    put, path = "/api/integrations/webhooks/update", tag = "Integrations",
    summary = "Change a webhook: name, URL, events, active, a new secret (shown once)",
    request_body = WebhookInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The webhook, and its new secret if asked", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, webhooks::SavedWebhook>),
        (status = 403, description = "Needs integrations:administer and the view permission of the events"),
        (status = 404, description = "Unknown webhook"),
        (status = 422, description = "A wrong or internal URL, no event, an unknown event or one the integration may not see")
    )
)]
pub async fn update_webhook<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    Json(input): Json<WebhookInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let local = app.config().integrations().allow_local_webhooks;
    let saved = in_tx!(pool, |tx| webhooks::update(
        &mut tx,
        claims.sub(),
        &access.granted,
        &input,
        local
    )
    .await);
    ok(app, StatusCode::OK, saved).await
}

#[utoipa::path(
    post, path = "/api/integrations/webhooks/delete", tag = "Integrations",
    summary = "Delete a webhook; what was still to be sent is not sent",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The webhooks after the change", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<webhooks::WebhookView>>),
        (status = 403, description = "Needs integrations:administer"),
        (status = 404, description = "Unknown webhook")
    )
)]
pub async fn delete_webhook<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Json(input): Json<IdInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    in_tx!(pool, |tx| webhooks::delete(&mut tx, claims.sub(), input.id)
        .await);
    let list = webhooks::list(&pool).await.map_err(AppError::from)?;
    ok(app, StatusCode::OK, list).await
}

#[utoipa::path(
    post, path = "/api/integrations/webhooks/resend", tag = "Integrations",
    summary = "Send a delivered or dead delivery again",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The delivery, pending again", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, webhooks::DeliveryView>),
        (status = 403, description = "Needs integrations:administer"),
        (status = 404, description = "Unknown delivery"),
        (status = 409, description = "The delivery is still pending")
    )
)]
pub async fn resend<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Json(input): Json<IdInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let delivery = in_tx!(pool, |tx| webhooks::resend(&mut tx, claims.sub(), input.id)
        .await);
    ok(app, StatusCode::OK, delivery).await
}
