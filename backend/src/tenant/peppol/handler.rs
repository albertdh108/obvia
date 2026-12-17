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
use crate::tenant::peppol::dto::{PeppolIdInput, SendPeppolInput, VerifyCustomerInput, parse_id};
use crate::tenant::peppol::service::PeppolService;
use crate::tenant::sales::handler::respond;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/peppol/status", tag = "Peppol",
    summary = "Peppol state of the company",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Status", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::peppol::model::PeppolStatus>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::status", skip(app_state))]
pub async fn status<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.peppol_status().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/peppol/register_company", tag = "Peppol",
    summary = "Register the company with the Peppol provider",
    description = "Registers the own company (name, address, VAT number from Settings / Own data) and returns the status with the verification link the owner opens to prove the company's identity. Once registered, only renews the link.",
    request_body = crate::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Status", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::peppol::model::PeppolStatus>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Own data incomplete, refused by the provider, or provider unavailable")
    )
)]
#[instrument(
    name = "obvia::tenant::peppol::handler::register_company",
    skip(app_state)
)]
pub async fn register_company<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.register_company().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/peppol/verify_customer", tag = "Peppol",
    summary = "Look up a customer on Peppol and keep the result",
    request_body = VerifyCustomerInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Result", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::peppol::model::CustomerPeppolCheck>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown customer or provider unavailable")
    )
)]
#[instrument(
    name = "obvia::tenant::peppol::handler::verify_customer",
    skip(app_state)
)]
pub async fn verify_customer<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VerifyCustomerInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = async {
        let id = parse_id("customer_id", &payload.customer_id)?;
        service.verify_customer(id).await
    }
    .await;
    let result = map_handler_err(result, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/peppol/send", tag = "Peppol",
    summary = "Send a final invoice or credit note over Peppol",
    description = "Checks the document, looks up the customer on Peppol, stores the UBL (with the PDF) and hands it to the provider. Returns the invoice with peppol_status. A second send is refused unless the last attempt failed.",
    request_body = SendPeppolInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The invoice", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found"),
        (status = 422, description = "Field errors of the checks, not on Peppol, already sent, Peppol off")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::send", skip(app_state))]
pub async fn send<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<SendPeppolInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = async {
        let id = parse_id("invoice_id", &payload.invoice_id)?;
        service.send_invoice(id).await
    }
    .await;
    let result = map_handler_err(result, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/peppol/refresh", tag = "Peppol",
    summary = "Update the status of sent documents now",
    request_body = crate::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::peppol::engine::RefreshResult>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::refresh", skip(app_state))]
pub async fn refresh<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.refresh().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/peppol/fetch", tag = "Peppol",
    summary = "Read the Peppol inbox now",
    request_body = crate::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fetched", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::peppol::engine::FetchResult>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Provider unavailable")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::fetch", skip(app_state))]
pub async fn fetch<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.fetch().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/peppol/inbox", tag = "Peppol",
    summary = "Received documents that are not a purchase invoice yet",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Documents", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::peppol::model::InboxEntry>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::inbox", skip(app_state))]
pub async fn inbox<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.inbox().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/peppol/retry_import", tag = "Peppol",
    summary = "Try again to make a draft purchase invoice of a received document",
    request_body = PeppolIdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Outcome", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::peppol::service::RetryResult>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown or already imported")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::retry_import", skip(app_state))]
pub async fn retry_import<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<PeppolIdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = async {
        let id = parse_id("id", &payload.id)?;
        service.retry_import(id).await
    }
    .await;
    let result = map_handler_err(result, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/peppol/xml", tag = "Peppol",
    summary = "Download the UBL of a sent or received document",
    params(PeppolIdInput),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "UBL", content_type = "application/xml", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown document")
    )
)]
#[instrument(name = "obvia::tenant::peppol::handler::xml", skip(app_state))]
pub async fn xml<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    axum::Extension(gate): axum::Extension<crate::access::check::Gate>,
    Query(payload): Query<PeppolIdInput>,
) -> HandlerResult {
    let id = map_handler_err(parse_id("id", &payload.id), app_state.clone()).await?;
    // A sent document is a sales invoice, a received one a purchase invoice:
    // view on the module of the document.
    if let Some(tenant) = claims.active_tenant() {
        let direction = map_handler_err(
            async {
                Ok(app_state
                    .peppol_repo(tenant)?
                    .get(id)
                    .await?
                    .map(|document| document.direction))
            }
            .await
            .map_err(crate::tenant::accounting_error::AccountingServiceError::Repository),
            app_state.clone(),
        )
        .await?;
        if let Some(direction) = direction {
            let module = if direction == "out" {
                crate::access::Module::SalesInvoices
            } else {
                crate::access::Module::PurchaseInvoices
            };
            gate.check(
                &claims,
                crate::access::Permission::Grant(module, crate::access::Action::View),
            )
            .await?;
        }
    }
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = service.xml(id).await;
    let (xml, name) = map_handler_err(result, app_state).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    if let Ok(value) = HeaderValue::from_str(&format!(r#"attachment; filename="{safe}""#)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((StatusCode::OK, headers, xml).into_response())
}
