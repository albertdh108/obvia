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

use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SimpleMessageResponse, SuccessResponseBuilder, UuidParam};
use crate::common::extractors::{ClientContext, UserInput};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::journals::dto::user_input::{JournalUserInput, JournalUserInputHelper};
use crate::tenant::journals::service::JournalsService;
use crate::tenant::journals::types::journal::{JournalFilterBy, JournalOrderBy};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Serialize;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

async fn respond<A: AppStateInterface, D: Serialize + Send + Sync>(
    app_state: Arc<A>,
    status: StatusCode,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(status)
            .data(data)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    get, path = "/api/journals/get", tag = "Accounting",
    summary = "Get a journal",
    params(("uuid" = uuid::Uuid, Query, description = "Journal ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Journal", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journals::model::JournalResolved>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal not found")
    )
)]
#[instrument(name = "obvia::tenant::journals::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.get_resolved(payload.uuid).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/journals/list", tag = "Accounting",
    summary = "List journals",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of journals", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::journals::model::JournalResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::journals::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<JournalOrderBy, JournalFilterBy>::from_str(payload.q()),
        app_state.clone(),
    )
    .await?;
    let (meta, data) = map_handler_err(service.get_paged(&query).await, app_state.clone()).await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::new()
            .status_code(StatusCode::OK)
            .meta(meta)
            .data(data)
            .build(),
        app_state,
    )
    .await
    .into_response())
}

#[utoipa::path(
    post, path = "/api/journals/create", tag = "Accounting",
    summary = "Create a journal",
    request_body = JournalUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Journal created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journals::model::Journal>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "A journal with this code exists"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::journals::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<JournalUserInput, JournalUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.insert(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/journals/update", tag = "Accounting",
    summary = "Update a journal",
    request_body = JournalUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Journal updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journals::model::Journal>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal not found"),
        (status = 409, description = "A journal with this code exists"),
        (status = 422, description = "Invalid input or the type of a journal with entries")
    )
)]
#[instrument(name = "obvia::tenant::journals::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<JournalUserInput, JournalUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/journals/delete", tag = "Accounting",
    summary = "Delete a journal without entries",
    params(("uuid" = uuid::Uuid, Query, description = "Journal ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Journal deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal not found"),
        (status = 422, description = "The journal has entries")
    )
)]
#[instrument(name = "obvia::tenant::journals::handler::delete", skip(app_state))]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(service.delete(payload.uuid).await, app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new("A napló törlése sikeresen megtörtént"),
    )
    .await
}

#[utoipa::path(
    get, path = "/api/journals/select_list", tag = "Accounting",
    summary = "Get the active journals",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Select-list items", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::common::model::SelectOption>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::journals::handler::select_list",
    skip(app_state)
)]
pub async fn select_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get_select_list_items().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/journals/create_defaults", tag = "Accounting",
    summary = "Create the standard sale, purchase and miscellaneous journals",
    request_body = crate::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Number of journals added", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journals::model::CreateDefaultsResult>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::journals::handler::create_defaults",
    skip(app_state)
)]
pub async fn create_defaults<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.create_defaults().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}
