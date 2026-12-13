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
use crate::common::dto::{SimpleMessageResponse, UuidParam};
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::sales::handler::respond;
use crate::tenant::vat_returns::dto::{CloseInput, CreateInput, IdQuery, LinesQuery, UpdateInput};
use crate::tenant::vat_returns::model::XmlFile;
use crate::tenant::vat_returns::service::{DELETED, VatReturnsService};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use std::sync::Arc;
use tracing::instrument;

/// An XML file to download.
pub fn xml_response(file: XmlFile) -> HandlerResult {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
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
    get, path = "/api/vat_returns/list", tag = "Accounting",
    summary = "List the VAT returns, latest period first",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "VAT returns", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::vat_returns::model::VatReturnView>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.list().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/vat_returns/get", tag = "Accounting",
    summary = "Get a VAT return with its grids",
    params(("uuid" = uuid::Uuid, Query, description = "VAT return ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "VAT return", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_returns::model::VatReturnView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get(payload.uuid).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/vat_returns/create", tag = "Accounting",
    summary = "Create the return of a period (empty: the next period)",
    request_body = CreateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "VAT return created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_returns::model::VatReturnView>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "A return for this period exists"),
        (status = 422, description = "Invalid period")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<CreateInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.create(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/vat_returns/update", tag = "Accounting",
    summary = "Set the grids typed in (61, 62, 91) of a draft return",
    request_body = UpdateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "VAT return", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_returns::model::VatReturnView>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "Changed in the meantime"),
        (status = 422, description = "Invalid amounts or closed return")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<UpdateInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/vat_returns/close", tag = "Accounting",
    summary = "Close a return: freeze grids and XML, post the settlement, lock the period",
    request_body = CloseInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "VAT return closed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_returns::model::VatReturnView>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "Changed in the meantime"),
        (status = 422, description = "Cannot be closed (message says why)")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::close", skip(app_state))]
pub async fn close<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<CloseInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.close(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/vat_returns/lines", tag = "Accounting",
    summary = "The posted documents behind a grid of a return",
    params(LinesQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Lines", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::vat_returns::model::GridLine>>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::lines", skip(app_state))]
pub async fn lines<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<LinesQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.lines(&payload.id, &payload.grid).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/vat_returns/without_grids", tag = "Accounting",
    summary = "The posted sales and purchase documents of a return's period without grids",
    params(IdQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Lines (amount 0.00)", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::vat_returns::model::GridLine>>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_returns::handler::without_grids",
    skip(app_state)
)]
pub async fn without_grids<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<IdQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.without_grids(&payload.id).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/vat_returns/xml", tag = "Accounting",
    summary = "The Intervat XML file of a return (frozen once closed)",
    params(IdQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "XML file", content_type = "application/xml"),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file possible (message says why)")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::xml", skip(app_state))]
pub async fn xml<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<IdQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.xml(&payload.id).await, app_state.clone()).await?;
    xml_response(file)
}

#[utoipa::path(
    get, path = "/api/vat_returns/pdf", tag = "Accounting",
    summary = "The return as a PDF in the order of the form, in whole euros (packs with a form layout)",
    params(IdQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "The return has no printable form")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::pdf", skip(app_state))]
pub async fn pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<IdQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.pdf(&payload.id).await, app_state.clone()).await?;
    crate::tenant::annual_accounts::handler::download_response(file)
}

#[utoipa::path(
    delete, path = "/api/vat_returns/delete", tag = "Accounting",
    summary = "Delete the last return while it is a draft",
    params(("uuid" = uuid::Uuid, Query, description = "VAT return ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Closed or not the last return")
    )
)]
#[instrument(name = "obvia::tenant::vat_returns::handler::delete", skip(app_state))]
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
        SimpleMessageResponse::new(DELETED),
    )
    .await
}
