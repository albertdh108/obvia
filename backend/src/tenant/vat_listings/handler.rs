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
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::sales::handler::respond;
use crate::tenant::vat_listings::service::{PeriodQuery, VatListingsService, YearQuery};
use crate::tenant::vat_returns::handler::xml_response;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/vat_listings/clients", tag = "Accounting",
    summary = "Annual client listing: Belgian VAT customers above 250 euro",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Customers", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::vat_listings::model::ClientListingRow>>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid year")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_listings::handler::clients",
    skip(app_state)
)]
pub async fn clients<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.clients(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/vat_listings/clients_xml", tag = "Accounting",
    summary = "Client listing as Intervat XML",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "XML file", content_type = "application/xml"),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file possible (message says why)")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_listings::handler::clients_xml",
    skip(app_state)
)]
pub async fn clients_xml<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.clients_xml(&query).await, app_state.clone()).await?;
    xml_response(file)
}

#[utoipa::path(
    get, path = "/api/vat_listings/intra", tag = "Accounting",
    summary = "Intra-Community listing of a period",
    params(PeriodQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Customers and codes", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::vat_listings::model::IntraListingRow>>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid period")
    )
)]
#[instrument(name = "obvia::tenant::vat_listings::handler::intra", skip(app_state))]
pub async fn intra<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<PeriodQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.intra(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/vat_listings/intra_xml", tag = "Accounting",
    summary = "Intra-Community listing as Intervat XML (a whole month or quarter)",
    params(PeriodQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "XML file", content_type = "application/xml"),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file possible (message says why)")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_listings::handler::intra_xml",
    skip(app_state)
)]
pub async fn intra_xml<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<PeriodQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.intra_xml(&query).await, app_state.clone()).await?;
    xml_response(file)
}

#[utoipa::path(
    get, path = "/api/icp/view", tag = "Accounting",
    summary = "Dutch ICP listing (opgaaf ICP) of a month, quarter or two months, checked against rubriek 3b",
    params(PeriodQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Customers with goods, services and ABC supplies in whole euros", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_listings::icp::IcpView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid or not allowed period, or refused under the KOR")
    )
)]
#[instrument(name = "obvia::tenant::vat_listings::handler::icp", skip(app_state))]
pub async fn icp<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<PeriodQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.icp(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/icp/pdf", tag = "Accounting",
    summary = "Dutch ICP listing as a PDF to type over",
    params(PeriodQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid or not allowed period, no rows, or refused under the KOR")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_listings::handler::icp_pdf",
    skip(app_state)
)]
pub async fn icp_pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<PeriodQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.icp_pdf(&query).await, app_state.clone()).await?;
    crate::tenant::annual_accounts::handler::download_response(file)
}
