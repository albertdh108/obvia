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
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::bank_statements::dto::{
    AcceptSuggestionInput, AllocateInput, ImportForm, OpenDocumentsQuery, UnallocateInput,
};
use crate::tenant::bank_statements::service::{BankStatementsService, CodaUpload, FILE_TOO_LARGE};
use crate::tenant::purchase_invoices::handler::UPLOAD_INVALID;
use crate::tenant::purchase_invoices::service::clean_file_name;
use crate::tenant::sales::document::VersionInput;
use crate::tenant::sales::handler::respond;
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::query::{BankStatementFilterBy, BankStatementOrderBy};
use axum::extract::{Multipart, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::json;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

pub const STATEMENT_DELETED: &str = "A kivonat törölve";

#[utoipa::path(
    get, path = "/api/bank_statements/get", tag = "Bank",
    summary = "Get a bank statement with its lines, allocations and suggestions",
    params(("uuid" = uuid::Uuid, Query, description = "Bank statement ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Bank statement", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::bank_statements::model::BankStatementFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Bank statement not found")
    )
)]
#[instrument(name = "obvia::tenant::bank_statements::handler::get", skip(app_state))]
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
    get, path = "/api/bank_statements/list", tag = "Bank",
    summary = "List bank statements",
    description = "Filter on journal_id, journal_code, status, display_number or new_balance_date; order on new_balance_date, display_number, status or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of bank statements", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::bank_statements::model::BankStatementResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::list",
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
        ResourceQuery::<BankStatementOrderBy, BankStatementFilterBy>::from_str(payload.q()),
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

async fn read_file(mut multipart: Multipart) -> Result<CodaUpload, AccountingServiceError> {
    let file_error = |message: &str| AccountingServiceError::Fields(json!({ "file": message }));
    let upload_error = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            file_error(FILE_TOO_LARGE)
        } else {
            file_error(UPLOAD_INVALID)
        }
    };
    let mut file = None;
    while let Some(field) = multipart.next_field().await.map_err(upload_error)? {
        if field.name() == Some("file") {
            let file_name = clean_file_name(field.file_name().unwrap_or_default());
            let data = field.bytes().await.map_err(upload_error)?.to_vec();
            file = Some(CodaUpload { file_name, data });
        }
    }
    file.ok_or_else(|| file_error(REQUIRED))
}

#[utoipa::path(
    post, path = "/api/bank_statements/import", tag = "Bank",
    summary = "Read a CODA file (at most 5 MB): one draft statement per statement in the file",
    description = "multipart/form-data with the field `file`. All or nothing: a file with an error, an unknown account (no financial journal with its IBAN), a non-euro account or a statement imported before is refused with a message under `fields.file`. Lines with the structured reference and open amount of an invoice, or with the IBAN of a supplier and the open amount of exactly one of its purchase invoices, are matched at once. Returns the ids of the new statements.",
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Imported: the statement ids", body = Vec<uuid::Uuid>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file, too large, not a valid CODA file, unknown account, not euro, or imported before")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::import",
    skip(app_state, multipart)
)]
pub async fn import<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    multipart: Multipart,
) -> HandlerResult {
    let upload = map_handler_err(read_file(multipart).await, app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.import(upload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    delete, path = "/api/bank_statements/delete", tag = "Bank",
    summary = "Delete a draft bank statement with its lines and allocations",
    params(("uuid" = uuid::Uuid, Query, description = "Bank statement ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Bank statement not found"),
        (status = 422, description = "Posted")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::delete",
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
        SimpleMessageResponse::new(STATEMENT_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/bank_statements/post", tag = "Bank",
    summary = "Post a draft bank statement in its bank journal",
    description = "One entry dated at the new balance date: per line the bank account, the receivable/payable (with contact) or account of each allocation, and the rest on the suspense account. Only if updated_at still equals the one sent, and after the earlier statements of the journal.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Posted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::bank_statements::model::BankStatementFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Bank statement not found"),
        (status = 409, description = "The statement changed after it was read; reload it"),
        (status = 422, description = "Posted already, an earlier draft, inactive journal, no open fiscal year, no suspense account, unusable account, no movements")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::post",
    skip(app_state)
)]
pub async fn post<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.post(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

fn fields(value: serde_json::Value) -> AccountingServiceError {
    AccountingServiceError::Fields(value)
}

#[utoipa::path(
    post, path = "/api/bank_statements/lines/allocate", tag = "Bank",
    summary = "Match (part of) a line with an invoice, a purchase invoice or an account",
    description = "`amount` without sign, at most the unmatched rest of the line and, for a document, its open amount. Customer invoices take money in, customer credit notes money out; purchase invoices money out, purchase credit notes money in. On a posted statement the amount is moved off the suspense account with an entry of its own. An account is remembered for the counterparty. Returns the whole statement.",
    request_body = AllocateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Allocated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::bank_statements::model::BankStatementFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Line not found"),
        (status = 422, description = "Invalid input, amount too large, wrong direction, document not final, unusable account")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::allocate",
    skip(app_state)
)]
pub async fn allocate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<AllocateInput>,
) -> HandlerResult {
    let request = map_handler_err(payload.parse().map_err(fields), app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.allocate(request).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/bank_statements/lines/unallocate", tag = "Bank",
    summary = "Undo a match",
    description = "On a draft statement the allocation is removed. On a posted statement only a match made after posting can be undone: its entry is reversed. Returns the whole statement.",
    request_body = UnallocateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Removed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::bank_statements::model::BankStatementFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Allocation not found"),
        (status = 422, description = "Part of the posting, inactive journal, closed fiscal year")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::unallocate",
    skip(app_state)
)]
pub async fn unallocate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<UnallocateInput>,
) -> HandlerResult {
    let id = map_handler_err(payload.parse().map_err(fields), app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.unallocate(id).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/bank_statements/lines/accept_suggestion", tag = "Bank",
    summary = "Accept a suggestion of a line (its index in `suggestions`)",
    request_body = AcceptSuggestionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Allocated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::bank_statements::model::BankStatementFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Line not found"),
        (status = 409, description = "The suggestion no longer exists; reload"),
        (status = 422, description = "Invalid input or the allocation is refused")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::accept_suggestion",
    skip(app_state)
)]
pub async fn accept_suggestion<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<AcceptSuggestionInput>,
) -> HandlerResult {
    let (line_id, index) =
        map_handler_err(payload.parse().map_err(fields), app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.accept_suggestion(line_id, index).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/bank_statements/open_documents", tag = "Bank",
    summary = "Final documents with an open amount, for matching",
    description = "direction=in: customer invoices and purchase credit notes; out: purchase invoices and customer credit notes. Optional customer_id and q (number, name, supplier number or structured reference). At most 50, by due date.",
    params(OpenDocumentsQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Open documents", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::bank_statements::model::OpenDocument>>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid direction or customer_id")
    )
)]
#[instrument(
    name = "obvia::tenant::bank_statements::handler::open_documents",
    skip(app_state)
)]
pub async fn open_documents<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<OpenDocumentsQuery>,
) -> HandlerResult {
    let (incoming, customer_id, search) =
        map_handler_err(payload.parse().map_err(fields), app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.open_documents(incoming, customer_id, search).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}
