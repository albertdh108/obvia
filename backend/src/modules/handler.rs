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

//! The Apps screen (`/api/modules`): the modules and their state for the
//! active company; activating and deactivating. Decision 30 (approved by
//! the owner, 24 Dec 2026): only the bedrijfsbeheerder manages apps,
//! through `company:administer`.

use super::repository::{self, ModuleState, Refused};
use super::{CATALOGUE, Names, dependents};
use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SuccessResponseBuilder};
use crate::common::error::RepositoryError;
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::middleware::AuthenticatedUser;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tracing::instrument;
use utoipa::ToSchema;

/// A module as the Apps screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ModuleView {
    pub id: &'static str,
    pub name: Names,
    pub summary: Names,
    pub category: &'static str,
    /// The modules it needs.
    pub depends: Vec<&'static str>,
    /// The country pack it needs (ISO code).
    pub country: Option<&'static str>,
    /// Active for a new company.
    pub default_active: bool,
    #[serde(flatten)]
    pub state: ModuleState,
    /// Active modules that need it: it cannot be deactivated while there
    /// are any.
    pub required_by: Vec<&'static str>,
}

/// `{ "id": "followup" }`
#[derive(Debug, Deserialize, ToSchema)]
pub struct ModuleInput {
    pub id: String,
}

fn view(states: Vec<ModuleState>) -> Vec<ModuleView> {
    CATALOGUE
        .iter()
        .zip(states.iter())
        // Modules that are not in this build are not offered.
        .filter(|(_, s)| s.built)
        .map(|(m, s)| ModuleView {
            id: m.id,
            name: m.name,
            summary: m.summary,
            category: m.category,
            depends: m.depends.to_vec(),
            country: m.country,
            default_active: m.default_active,
            state: s.clone(),
            required_by: dependents(m.id)
                .into_iter()
                .filter(|d| states.iter().any(|x| x.id == *d && x.built && x.active))
                .collect(),
        })
        .collect()
}

fn repo_error(e: RepositoryError) -> AppError {
    AppError::new(
        tracing::Level::ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        AppErrorVisibility::Internal,
        json!({"message": e.to_string()}),
    )
}

fn refused(refusal: Refused) -> AppError {
    let (status, body) = match refusal {
        Refused::Unknown => (
            StatusCode::NOT_FOUND,
            json!({"message": super::UNKNOWN_MODULE}),
        ),
        Refused::NotInBuild(id) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"message": super::NOT_IN_BUILD, "module": id}),
        ),
        Refused::WrongCountry(id) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"message": super::WRONG_COUNTRY, "module": id}),
        ),
        Refused::RequiredBy(ids) => (
            StatusCode::CONFLICT,
            json!({"message": super::REQUIRED_BY_ACTIVE, "required_by": ids}),
        ),
    };
    AppError::new(
        tracing::Level::INFO,
        status,
        AppErrorVisibility::UserFacing,
        body,
    )
}

async fn list_of<A: AppStateInterface>(
    app_state: &Arc<A>,
    tenant: uuid::Uuid,
) -> Result<Vec<ModuleView>, AppError> {
    let pool = app_state.get_tenant_pool(tenant).map_err(repo_error)?;
    let mut conn = pool.acquire().await.map_err(|e| repo_error(e.into()))?;
    Ok(view(
        repository::company_states(&mut conn)
            .await
            .map_err(repo_error)?,
    ))
}

async fn respond<A: AppStateInterface>(
    app_state: Arc<A>,
    modules: Vec<ModuleView>,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(modules)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

fn no_company() -> AppError {
    AppError::from(crate::access::check::Refusal::NoCompany)
}

#[utoipa::path(
    get, path = "/api/modules/list", tag = "Modules",
    summary = "The modules of this server and their state for the active company",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Modules", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<ModuleView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Not a member of the company")
    )
)]
#[instrument(name = "obvia::modules::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let tenant = claims.active_tenant().ok_or_else(no_company)?;
    let modules = list_of(&app_state, tenant).await?;
    respond(app_state, modules).await
}

#[utoipa::path(
    post, path = "/api/modules/activate", tag = "Modules",
    summary = "Activate a module and the modules it needs, and install their data",
    request_body = ModuleInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Modules after the change", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<ModuleView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs company:administer"),
        (status = 404, description = "Unknown module"),
        (status = 422, description = "Not in this build, or not for the company's country")
    )
)]
#[instrument(name = "obvia::modules::handler::activate", skip(app_state))]
pub async fn activate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Json(input): Json<ModuleInput>,
) -> HandlerResult {
    let tenant = claims.active_tenant().ok_or_else(no_company)?;
    let pool = app_state.get_tenant_pool(tenant).map_err(repo_error)?;
    let mut conn = pool.acquire().await.map_err(|e| repo_error(e.into()))?;
    repository::activate(&mut conn, &input.id, Some(claims.sub()))
        .await
        .map_err(repo_error)?
        .map_err(refused)?;
    drop(conn);
    let modules = list_of(&app_state, tenant).await?;
    respond(app_state, modules).await
}

#[utoipa::path(
    post, path = "/api/modules/deactivate", tag = "Modules",
    summary = "Deactivate a module; its data stays and comes back when it is activated again",
    request_body = ModuleInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Modules after the change", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<ModuleView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs company:administer"),
        (status = 404, description = "Unknown module"),
        (status = 409, description = "An active module needs it")
    )
)]
#[instrument(name = "obvia::modules::handler::deactivate", skip(app_state))]
pub async fn deactivate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Json(input): Json<ModuleInput>,
) -> HandlerResult {
    let tenant = claims.active_tenant().ok_or_else(no_company)?;
    let pool = app_state.get_tenant_pool(tenant).map_err(repo_error)?;
    let mut conn = pool.acquire().await.map_err(|e| repo_error(e.into()))?;
    repository::deactivate(&mut conn, &input.id, Some(claims.sub()))
        .await
        .map_err(repo_error)?
        .map_err(refused)?;
    drop(conn);
    let modules = list_of(&app_state, tenant).await?;
    respond(app_state, modules).await
}
