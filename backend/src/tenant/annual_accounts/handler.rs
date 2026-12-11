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
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::annual_accounts::dto::{
    CompanyInput, PreviousFilingInput, SaveInput, YearQuery,
};
use crate::tenant::annual_accounts::model::Download;
use crate::tenant::annual_accounts::service::AnnualAccountsService;
use crate::tenant::sales::handler::respond;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use std::sync::Arc;
use tracing::instrument;

/// A file to download.
pub fn download_response(file: Download) -> HandlerResult {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(file.content_type),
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
    get, path = "/api/annual_accounts/company", tag = "Accounting",
    summary = "Legal form, court and directors of the company, with the lists to choose from",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Company data", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::annual_accounts::model::CompanySettings>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::annual_accounts::handler::company", skip_all)]
pub async fn company<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.company().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    put, path = "/api/annual_accounts/company", tag = "Accounting",
    summary = "Save the legal form, court and directors of the company",
    request_body = CompanyInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Company data", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::annual_accounts::model::CompanySettings>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid fields")
    )
)]
#[instrument(
    name = "obvia::tenant::annual_accounts::handler::save_company",
    skip_all
)]
pub async fn save_company<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<CompanyInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.save_company(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/annual_accounts/get", tag = "Accounting",
    summary = "The annual account of a fiscal year: tables of the model with values and checks",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Annual account", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::annual_accounts::model::AnnualAccountView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown fiscal year")
    )
)]
#[instrument(name = "obvia::tenant::annual_accounts::handler::get", skip_all)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    put, path = "/api/annual_accounts/save", tag = "Accounting",
    summary = "Save model, general meeting and the rubrics typed in; copies the company data",
    request_body = SaveInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Annual account", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::annual_accounts::model::AnnualAccountView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid fields")
    )
)]
#[instrument(name = "obvia::tenant::annual_accounts::handler::save", skip_all)]
pub async fn save<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<SaveInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.save(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/annual_accounts/previous_filing", tag = "Accounting",
    summary = "Read last year's figures from last year's XBRL filing",
    request_body = PreviousFilingInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Annual account", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::annual_accounts::model::AnnualAccountView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Not a readable filing")
    )
)]
#[instrument(
    name = "obvia::tenant::annual_accounts::handler::previous_filing",
    skip_all
)]
pub async fn previous_filing<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<PreviousFilingInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.previous_filing(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/annual_accounts/previous_filing", tag = "Accounting",
    summary = "Forget last year's figures read from a filing",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Annual account", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::annual_accounts::model::AnnualAccountView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown fiscal year")
    )
)]
#[instrument(
    name = "obvia::tenant::annual_accounts::handler::remove_previous_filing",
    skip_all
)]
pub async fn remove_previous_filing<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.remove_previous_filing(&query).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/annual_accounts/xbrl", tag = "Accounting",
    summary = "The annual account as an XBRL file for the filing application of the National Bank",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "XBRL file", content_type = "application/xml"),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown fiscal year")
    )
)]
#[instrument(name = "obvia::tenant::annual_accounts::handler::xbrl", skip_all)]
pub async fn xbrl<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.xbrl(&query).await, app_state.clone()).await?;
    download_response(file)
}

#[utoipa::path(
    get, path = "/api/annual_accounts/pdf", tag = "Accounting",
    summary = "The annual account as a PDF in the layout of the model",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown fiscal year")
    )
)]
#[instrument(name = "obvia::tenant::annual_accounts::handler::pdf", skip_all)]
pub async fn pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.pdf(&query).await, app_state.clone()).await?;
    download_response(file)
}
