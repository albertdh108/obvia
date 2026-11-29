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
use crate::tenant::fiscal_years::dto::user_input::{
    FiscalYearUserInput, FiscalYearUserInputHelper, IdInput,
};
use crate::tenant::fiscal_years::service::FiscalYearsService;
use crate::tenant::fiscal_years::types::fiscal_year::{FiscalYearFilterBy, FiscalYearOrderBy};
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
    get, path = "/api/fiscal_years/get", tag = "Accounting",
    summary = "Get a fiscal year",
    params(("uuid" = uuid::Uuid, Query, description = "Fiscal year ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYearResolved>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::get", skip(app_state))]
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
    get, path = "/api/fiscal_years/list", tag = "Accounting",
    summary = "List fiscal years",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of fiscal years", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::fiscal_years::model::FiscalYearResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<FiscalYearOrderBy, FiscalYearFilterBy>::from_str(payload.q()),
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
    post, path = "/api/fiscal_years/create", tag = "Accounting",
    summary = "Create a fiscal year",
    request_body = FiscalYearUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Fiscal year created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYear>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "A fiscal year with this name exists"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<FiscalYearUserInput, FiscalYearUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.insert(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/fiscal_years/update", tag = "Accounting",
    summary = "Update an open fiscal year",
    request_body = FiscalYearUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYear>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 409, description = "A fiscal year with this name exists"),
        (status = 422, description = "Invalid input, closed year or dates of a year with entries")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<FiscalYearUserInput, FiscalYearUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/fiscal_years/delete", tag = "Accounting",
    summary = "Delete an open fiscal year without entries",
    params(("uuid" = uuid::Uuid, Query, description = "Fiscal year ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 422, description = "The fiscal year is closed or has entries")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::delete", skip(app_state))]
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
        SimpleMessageResponse::new("Az üzleti év törlése sikeresen megtörtént"),
    )
    .await
}

#[utoipa::path(
    get, path = "/api/fiscal_years/select_list", tag = "Accounting",
    summary = "Get fiscal year select-list items",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Select-list items", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::common::model::SelectOption>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::fiscal_years::handler::select_list",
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
    post, path = "/api/fiscal_years/close", tag = "Accounting",
    summary = "Close a fiscal year for good",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year closed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYear>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 422, description = "Already closed or drafts left")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::close", skip(app_state))]
pub async fn close<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.close(payload.id).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}
