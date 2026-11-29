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
use crate::common::extractors::{ClientContext, UserInput, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryUserInput, JournalEntryUserInputHelper, PostInput, ReverseInput, ReverseInputHelper,
};
use crate::tenant::journal_entries::service::JournalEntriesService;
use crate::tenant::journal_entries::types::journal_entry::{
    JournalEntryFilterBy, JournalEntryOrderBy,
};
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
    get, path = "/api/journal_entries/get", tag = "Accounting",
    summary = "Get a journal entry with its lines",
    params(("uuid" = uuid::Uuid, Query, description = "Journal entry ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Journal entry", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntryFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found")
    )
)]
#[instrument(name = "obvia::tenant::journal_entries::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get_full(payload.uuid).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/journal_entries/list", tag = "Accounting",
    summary = "List journal entries",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of journal entries", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::journal_entries::model::JournalEntryResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::list",
    skip(app_state)
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<JournalEntryOrderBy, JournalEntryFilterBy>::from_str(payload.q()),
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
    post, path = "/api/journal_entries/create", tag = "Accounting",
    summary = "Create a draft journal entry",
    request_body = JournalEntryUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::create",
    skip(app_state)
)]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<JournalEntryUserInput, JournalEntryUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.insert(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/journal_entries/update", tag = "Accounting",
    summary = "Update a draft journal entry; its lines are replaced",
    request_body = JournalEntryUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "Invalid input or a posted entry")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::update",
    skip(app_state)
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<JournalEntryUserInput, JournalEntryUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/journal_entries/delete", tag = "Accounting",
    summary = "Delete a draft journal entry",
    params(("uuid" = uuid::Uuid, Query, description = "Journal entry ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "The entry is posted")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::delete",
    skip(app_state)
)]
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
        SimpleMessageResponse::new("A könyvelés törlése sikeresen megtörtént"),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/journal_entries/post", tag = "Accounting",
    summary = "Post a draft journal entry; it can no longer change afterwards",
    request_body = PostInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Entry posted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "Not balanced, fewer than two lines, closed fiscal year or already posted")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::post",
    skip(app_state)
)]
pub async fn post<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<PostInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.post(payload.id).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/journal_entries/reverse", tag = "Accounting",
    summary = "Create and post the reversal of a posted journal entry",
    request_body = ReverseInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Reversal posted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "Not posted, already reversed or no open fiscal year for the date")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::reverse",
    skip(app_state)
)]
pub async fn reverse<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(payload, _): UserInput<ReverseInput, ReverseInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.reverse(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}
