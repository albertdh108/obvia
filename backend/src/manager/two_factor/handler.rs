/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

//! The routes of the second factor (R4c), under `/api/users/two_factor`.
//! All are open before the second factor is passed
//! (`Permission::TwoFactorSetup`): a user whose role requires it reaches
//! only these, `GET /api/access` and `GET /api/users/get_claims`.

use super::TwoFactorKey;
use super::service::{self, TwoFactorError};
use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SimpleMessageResponse, SuccessResponseBuilder};
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::manager::auth::model::{AccountEventStatus, AccountEventType};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tracing::instrument;
use utoipa::ToSchema;
use uuid::Uuid;

pub const ENABLED: &str = "A kétlépcsős azonosítás aktiválása megtörtént!";
pub const DISABLED: &str = "A kétlépcsős azonosítás kikapcsolása megtörtént!";

/// The user's second factor, for the screens.
#[derive(Debug, Serialize, ToSchema, PartialEq, Eq)]
pub struct TwoFactorStatus {
    /// The second factor is on.
    pub on: bool,
    /// A role requires it (bedrijfsbeheerder somewhere, or systeembeheerder).
    pub required: bool,
    /// This login passed it.
    pub passed: bool,
    /// Recovery codes not used yet.
    pub recovery_codes_left: i64,
}

/// A secret being set up.
#[derive(Debug, Serialize, ToSchema)]
pub struct TwoFactorSetup {
    /// Base32, to type into the app.
    pub secret: String,
    /// `otpauth://` address, for the QR code.
    pub uri: String,
}

/// The recovery codes, shown once.
#[derive(Debug, Serialize, ToSchema)]
pub struct RecoveryCodes {
    pub recovery_codes: Vec<String>,
}

/// A code of the authenticator app.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CodeRequest {
    pub code: String,
}

fn key_of<A: AppStateInterface>(app_state: &Arc<A>) -> Result<TwoFactorKey, TwoFactorError> {
    TwoFactorKey::from_config(app_state.config().auth()).map_err(TwoFactorError::Internal)
}

/// Whether a role still requires the user's second factor: systeembeheerder,
/// or bedrijfsbeheerder (every permission) in a company he is an active
/// member of. A company whose roles cannot be read counts as requiring it.
pub async fn still_required<A: AppStateInterface>(
    app_state: &Arc<A>,
    user: Uuid,
    instance_admin: bool,
) -> Result<bool, TwoFactorError> {
    if instance_admin {
        return Ok(true);
    }
    for tenant in app_state.two_factor_repo().active_companies(user).await? {
        let all = match app_state.access_repo(tenant) {
            Ok(repo) => repo.check(user).await.map(|(granted, _)| granted.all),
            Err(e) => Err(e),
        };
        match all {
            Ok(false) => {}
            Ok(true) => return Ok(true),
            Err(e) => {
                tracing::warn!(%tenant, "roles not read for the two-factor requirement: {e}");
                return Ok(true);
            }
        }
    }
    Ok(false)
}

async fn log_event<A: AppStateInterface>(
    app_state: &Arc<A>,
    user: Uuid,
    client: &ClientContext,
    event: AccountEventType,
    status: AccountEventStatus,
    metadata: serde_json::Value,
) {
    if let Err(e) = app_state
        .auth_repo()
        .insert_account_event_log(
            Some(user),
            Some(user.to_string()),
            event,
            status,
            Some(client.ip),
            client.user_agent.clone(),
            Some(metadata),
        )
        .await
    {
        tracing::error!("account event not logged: {e}");
    }
}

fn ok<T: Serialize>(
    data: T,
) -> crate::common::error::BuilderResult<crate::common::dto::SuccessResponse<EmptyType, T>> {
    SuccessResponseBuilder::<EmptyType, _>::new()
        .status_code(StatusCode::OK)
        .data(data)
        .build()
}

#[utoipa::path(
    get, path = "/api/users/two_factor/status", tag = "Users",
    summary = "The user's second factor",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Status", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, TwoFactorStatus>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::manager::two_factor::handler::status", skip(app_state))]
pub async fn status<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
) -> HandlerResult {
    let user = claims.sub();
    let repo = app_state.two_factor_repo();
    let row = map_handler_err(
        repo.row(user)
            .await
            .map_err(TwoFactorError::from)
            .and_then(|row| row.ok_or(TwoFactorError::UserGone)),
        app_state.clone(),
    )
    .await?;
    let mut required = row.instance_admin || row.required_at.is_some();
    // A role that required it may be gone: look again, so a user who is no
    // bedrijfsbeheerder any more is not held at the setup.
    if required && !row.instance_admin && !row.enabled {
        required = map_handler_err(
            still_required(&app_state, user, false).await,
            app_state.clone(),
        )
        .await?;
        if !required {
            map_handler_err(
                repo.clear_required(user)
                    .await
                    .map_err(TwoFactorError::from),
                app_state.clone(),
            )
            .await?;
        }
    }
    let view = TwoFactorStatus {
        on: row.enabled,
        required,
        passed: claims.mfa() && row.enabled,
        recovery_codes_left: row.recovery_left,
    };
    Ok(map_handler_err(ok(view), app_state).await?.into_response())
}

#[utoipa::path(
    post, path = "/api/users/two_factor/setup", tag = "Users",
    summary = "Start the setup of the second factor: a new secret",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The secret, for the QR code and by hand", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, TwoFactorSetup>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "The second factor is already on")
    )
)]
#[instrument(name = "obvia::manager::two_factor::handler::setup", skip(app_state))]
pub async fn setup<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
) -> HandlerResult {
    let result = match key_of(&app_state) {
        Ok(key) => service::begin_setup(&*app_state.two_factor_repo(), &key, claims.sub()).await,
        Err(e) => Err(e),
    };
    let setup = map_handler_err(result, app_state.clone()).await?;
    Ok(map_handler_err(
        ok(TwoFactorSetup {
            secret: setup.secret,
            uri: setup.uri,
        }),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    post, path = "/api/users/two_factor/confirm", tag = "Users",
    summary = "Confirm the new secret with a code: the second factor is on",
    request_body = CodeRequest,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The recovery codes, shown once", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, RecoveryCodes>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "No setup in progress, or already on"),
        (status = 422, description = "Wrong code"),
        (status = 429, description = "Too many wrong codes")
    )
)]
#[instrument(
    name = "obvia::manager::two_factor::handler::confirm",
    skip(app_state, payload)
)]
pub async fn confirm<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    client: ClientContext,
    ValidJson(payload): ValidJson<CodeRequest>,
) -> HandlerResult {
    let user = claims.sub();
    let result = match key_of(&app_state) {
        Ok(key) => {
            service::confirm_setup(
                &*app_state.two_factor_repo(),
                &key,
                user,
                &payload.code,
                chrono::Utc::now(),
            )
            .await
        }
        Err(e) => Err(e),
    };
    let status = if result.is_ok() {
        AccountEventStatus::Success
    } else {
        AccountEventStatus::Failure
    };
    log_event(
        &app_state,
        user,
        &client,
        AccountEventType::MfaEnable,
        status,
        json!({"step": "confirm"}),
    )
    .await;
    let codes = map_handler_err(result, app_state.clone()).await?;
    Ok(map_handler_err(
        ok(RecoveryCodes {
            recovery_codes: codes,
        }),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    post, path = "/api/users/two_factor/recovery_codes", tag = "Users",
    summary = "New recovery codes, after a code; the old ones stop working",
    request_body = CodeRequest,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The recovery codes, shown once", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, RecoveryCodes>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "The second factor is not on"),
        (status = 422, description = "Wrong code"),
        (status = 429, description = "Too many wrong codes")
    )
)]
#[instrument(
    name = "obvia::manager::two_factor::handler::recovery_codes",
    skip(app_state, payload)
)]
pub async fn recovery_codes<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    client: ClientContext,
    ValidJson(payload): ValidJson<CodeRequest>,
) -> HandlerResult {
    let user = claims.sub();
    let result = match key_of(&app_state) {
        Ok(key) => {
            service::renew_recovery_codes(
                &*app_state.two_factor_repo(),
                &key,
                user,
                &payload.code,
                chrono::Utc::now(),
            )
            .await
        }
        Err(e) => Err(e),
    };
    let status = if result.is_ok() {
        AccountEventStatus::Success
    } else {
        AccountEventStatus::Failure
    };
    log_event(
        &app_state,
        user,
        &client,
        AccountEventType::MfaEnable,
        status,
        json!({"step": "recovery_codes"}),
    )
    .await;
    let codes = map_handler_err(result, app_state.clone()).await?;
    Ok(map_handler_err(
        ok(RecoveryCodes {
            recovery_codes: codes,
        }),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    post, path = "/api/users/two_factor/disable", tag = "Users",
    summary = "Turn the second factor off, after a code; refused while a role requires it",
    request_body = CodeRequest,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Turned off", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "A role requires it, or it is not on"),
        (status = 422, description = "Wrong code"),
        (status = 429, description = "Too many wrong codes")
    )
)]
#[instrument(
    name = "obvia::manager::two_factor::handler::disable",
    skip(app_state, payload)
)]
pub async fn disable<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    client: ClientContext,
    ValidJson(payload): ValidJson<CodeRequest>,
) -> HandlerResult {
    let user = claims.sub();
    let repo = app_state.two_factor_repo();
    let result = async {
        let key = key_of(&app_state)?;
        let row = repo.row(user).await?.ok_or(TwoFactorError::UserGone)?;
        let required = still_required(&app_state, user, row.instance_admin).await?;
        if !required && row.required_at.is_some() {
            repo.clear_required(user).await?;
        }
        service::disable(
            &*repo,
            &key,
            user,
            &payload.code,
            required,
            chrono::Utc::now(),
        )
        .await
    }
    .await;
    let status = if result.is_ok() {
        AccountEventStatus::Success
    } else {
        AccountEventStatus::Failure
    };
    log_event(
        &app_state,
        user,
        &client,
        AccountEventType::MfaDisable,
        status,
        json!({}),
    )
    .await;
    map_handler_err(result, app_state.clone()).await?;
    Ok(
        map_handler_err(ok(SimpleMessageResponse::new(DISABLED)), app_state)
            .await?
            .into_response(),
    )
}
