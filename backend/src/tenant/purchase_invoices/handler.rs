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
use crate::common::dto::{SimpleMessageResponse, SuccessResponseBuilder, UuidParam};
use crate::common::extractors::{ClientContext, UserInput, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::invoicing_settings::dto::UUID_INVALID;
use crate::tenant::purchase_invoices::dto::{
    AttachmentUploadForm, CreditInput, PurchaseInvoiceInput, PurchaseInvoiceInputHelper,
};
use crate::tenant::purchase_invoices::repository::AttachmentUpload;
use crate::tenant::purchase_invoices::service::{ATTACHMENT_TOO_LARGE, PurchaseInvoicesService};
use crate::tenant::sales::document::VersionInput;
use crate::tenant::sales::handler::respond;
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::query::{PurchaseInvoiceFilterBy, PurchaseInvoiceOrderBy};
use axum::extract::{Multipart, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;

use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

pub const PURCHASE_INVOICE_DELETED: &str = "A beszerzési számla törlése sikeresen megtörtént";
pub const ATTACHMENT_DELETED: &str = "A melléklet törölve";
pub const UPLOAD_INVALID: &str = "Hibás feltöltés";

#[utoipa::path(
    get, path = "/api/purchase_invoices/get", tag = "Purchases",
    summary = "Get a purchase invoice or credit note with its lines, totals and attachments",
    params(("uuid" = uuid::Uuid, Query, description = "Purchase invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Purchase invoice", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::get",
    skip(app_state)
)]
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
    get, path = "/api/purchase_invoices/list", tag = "Purchases",
    summary = "List purchase invoices and credit notes",
    description = "Filter on kind (invoice or credit_note), supplier_id, supplier_name, supplier_number, status, display_number or invoice_date; order on invoice_date, display_number, supplier_name, supplier_number, status, due_date, total or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of purchase invoices", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::purchase_invoices::model::PurchaseInvoiceResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::list",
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
        ResourceQuery::<PurchaseInvoiceOrderBy, PurchaseInvoiceFilterBy>::from_str(payload.q()),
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
    post, path = "/api/purchase_invoices/create", tag = "Purchases",
    summary = "Create a draft purchase invoice",
    request_body = PurchaseInvoiceInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "The supplier number was already entered for this supplier"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::create",
    skip(app_state)
)]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<PurchaseInvoiceInput, PurchaseInvoiceInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.create(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/purchase_invoices/update", tag = "Purchases",
    summary = "Update a draft purchase invoice or credit note; its lines are replaced",
    request_body = PurchaseInvoiceInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 409, description = "The supplier number was already entered for this supplier"),
        (status = 422, description = "Invalid input or not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::update",
    skip(app_state)
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<PurchaseInvoiceInput, PurchaseInvoiceInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/purchase_invoices/delete", tag = "Purchases",
    summary = "Delete a draft purchase invoice or credit note with its attachments",
    params(("uuid" = uuid::Uuid, Query, description = "Purchase invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::delete",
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
        SimpleMessageResponse::new(PURCHASE_INVOICE_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/purchase_invoices/finalize", tag = "Purchases",
    summary = "Make a draft purchase invoice or credit note final",
    description = "In one transaction: the next number of the year (journal code/year/number), a copy of the supplier, the totals and the posted journal entry in the purchase journal. Only if updated_at still equals the one sent. A final document never changes.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Final", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Already final, no lines, zero total, incomplete settings, no open fiscal year, unusable account or tax, credit exceeds the invoice, date before the last final one")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::finalize",
    skip(app_state)
)]
pub async fn finalize<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.finalize(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/purchase_invoices/credit", tag = "Purchases",
    summary = "Make a draft credit note with the lines of a final purchase invoice",
    description = "`supplier_number` is the number of the supplier's credit note (required).",
    request_body = CreditInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft credit note created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 409, description = "The supplier number was already entered for this supplier"),
        (status = 422, description = "Not a final invoice, or no supplier number")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::credit",
    skip(app_state)
)]
pub async fn credit<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<CreditInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.credit(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

/// The invoice id and the file of an upload form.
async fn read_form(
    mut multipart: Multipart,
) -> Result<(Uuid, AttachmentUpload), AccountingServiceError> {
    let field_error = |field: &str, message: &str| {
        let mut fields = serde_json::Map::new();
        fields.insert(field.into(), message.into());
        AccountingServiceError::Fields(serde_json::Value::Object(fields))
    };
    let upload_error = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            field_error("file", ATTACHMENT_TOO_LARGE)
        } else {
            field_error("file", UPLOAD_INVALID)
        }
    };
    let mut id: Option<String> = None;
    let mut file: Option<AttachmentUpload> = None;
    while let Some(field) = multipart.next_field().await.map_err(upload_error)? {
        match field.name() {
            Some("purchase_invoice_id") => id = Some(field.text().await.map_err(upload_error)?),
            Some("file") => {
                let file_name = field.file_name().unwrap_or_default().to_string();
                let data = field.bytes().await.map_err(upload_error)?.to_vec();
                file = Some(AttachmentUpload {
                    file_name,
                    content_type: String::new(),
                    data,
                });
            }
            _ => {}
        }
    }
    let id = match id.as_deref().map(str::trim) {
        None | Some("") => return Err(field_error("purchase_invoice_id", REQUIRED)),
        Some(text) => text
            .parse::<Uuid>()
            .map_err(|_| field_error("purchase_invoice_id", UUID_INVALID))?,
    };
    let file = file.ok_or_else(|| field_error("file", REQUIRED))?;
    Ok((id, file))
}

#[utoipa::path(
    post, path = "/api/purchase_invoices/attachments/upload", tag = "Purchases",
    summary = "Attach a PDF, PNG or JPEG file (at most 10 MB) to a draft",
    description = "multipart/form-data with the fields `purchase_invoice_id` (text) and `file` (the file). The type is read from the file's content.",
    request_body(content = AttachmentUploadForm, content_type = "multipart/form-data"),
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Attached", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::AttachmentInfo>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 422, description = "No file, too large, not PDF/PNG/JPEG, or not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::upload_attachment",
    skip(app_state, multipart)
)]
pub async fn upload_attachment<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    multipart: Multipart,
) -> HandlerResult {
    let (id, file) = map_handler_err(read_form(multipart).await, app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.upload_attachment(id, file).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

/// `Content-Disposition` for a file shown in the browser: an ASCII name and
/// the full name in UTF-8 (RFC 6266).
fn disposition(file_name: &str) -> Option<HeaderValue> {
    let ascii: String = file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_. ".contains(*c))
        .collect();
    let encoded: String = file_name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    HeaderValue::from_str(&format!(
        r#"inline; filename="{ascii}"; filename*=UTF-8''{encoded}"#
    ))
    .ok()
}

#[utoipa::path(
    get, path = "/api/purchase_invoices/attachments/get", tag = "Purchases",
    summary = "The attached file itself",
    params(("uuid" = uuid::Uuid, Query, description = "Attachment ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The file, with its type (application/pdf, image/png or image/jpeg)", content_type = "application/octet-stream", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Attachment not found")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::get_attachment",
    skip(app_state)
)]
pub async fn get_attachment<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.get_attachment(payload.uuid).await, app_state).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&file.content_type)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(value) = disposition(&file.file_name) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((StatusCode::OK, headers, file.data).into_response())
}

#[utoipa::path(
    delete, path = "/api/purchase_invoices/attachments/delete", tag = "Purchases",
    summary = "Remove an attachment of a draft",
    params(("uuid" = uuid::Uuid, Query, description = "Attachment ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Removed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Attachment not found"),
        (status = 422, description = "The purchase invoice is final")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::delete_attachment",
    skip(app_state)
)]
pub async fn delete_attachment<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(
        service.delete_attachment(payload.uuid).await,
        app_state.clone(),
    )
    .await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(ATTACHMENT_DELETED),
    )
    .await
}
