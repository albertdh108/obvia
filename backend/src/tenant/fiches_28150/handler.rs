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

//! The national register number passes through these handlers: none of
//! them logs its arguments (`skip_all`).

use crate::common::AppStateInterface;
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::fiches_28150::dto::{BeneficiaryInput, CustomerQuery, JsonlQuery, YearQuery};
use crate::tenant::fiches_28150::model::JsonlFile;
use crate::tenant::fiches_28150::service::Fiches28150Service;
use crate::tenant::sales::handler::respond;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use std::sync::Arc;
use tracing::instrument;

/// A JSON Lines file to download.
pub fn jsonl_response(file: JsonlFile) -> HandlerResult {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/jsonl; charset=utf-8"),
    );
    let safe: String = file
        .file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    if let Ok(value) = HeaderValue::from_str(&format!(r#"attachment; filename="{safe}""#)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((StatusCode::OK, headers, file.content).into_response())
}

#[utoipa::path(
    get, path = "/api/fiches_28150/beneficiary", tag = "Accounting",
    summary = "The 281.50 data of a contact (national register number masked unless full=true)",
    params(CustomerQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "281.50 data", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiches_28150::model::Beneficiary>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown contact")
    )
)]
#[instrument(name = "obvia::tenant::fiches_28150::handler::beneficiary", skip_all)]
pub async fn beneficiary<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<CustomerQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.beneficiary(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    put, path = "/api/fiches_28150/beneficiary", tag = "Accounting",
    summary = "Set or unset the 281.50 flag of a supplier, with its data",
    request_body = BeneficiaryInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "281.50 data", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiches_28150::model::Beneficiary>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid fields, or not a supplier")
    )
)]
#[instrument(
    name = "obvia::tenant::fiches_28150::handler::save_beneficiary",
    skip_all
)]
pub async fn save_beneficiary<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<BeneficiaryInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.save_beneficiary(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/fiches_28150/beneficiary/check", tag = "Accounting",
    summary = "Check the 281.50 data of a supplier before the contact is saved",
    request_body = BeneficiaryInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The data can be saved", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, bool>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid fields")
    )
)]
#[instrument(
    name = "obvia::tenant::fiches_28150::handler::check_beneficiary",
    skip_all
)]
pub async fn check_beneficiary<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<BeneficiaryInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(service.check_beneficiary(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, true).await
}

#[utoipa::path(
    get, path = "/api/fiches_28150/report", tag = "Accounting",
    summary = "Fiches 281.50 of a calendar year: amounts per beneficiary and problems",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Report", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiches_28150::model::Report>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid year")
    )
)]
#[instrument(name = "obvia::tenant::fiches_28150::handler::report", skip_all)]
pub async fn report<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.report(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/fiches_28150/jsonl", tag = "Accounting",
    summary = "Fiches 281.50 as a Belcotax-on-web JSON Lines file",
    params(JsonlQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "JSON Lines file", content_type = "application/jsonl"),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file possible (message says why)")
    )
)]
#[instrument(name = "obvia::tenant::fiches_28150::handler::jsonl", skip_all)]
pub async fn jsonl<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<JsonlQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.jsonl(&query).await, app_state.clone()).await?;
    jsonl_response(file)
}
