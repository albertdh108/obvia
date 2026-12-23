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
use crate::common::dto::SimpleMessageResponse;
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::bank_statements::service::FILE_TOO_LARGE;
use crate::tenant::opening_balances::csv::CsvOptions;
use crate::tenant::opening_balances::dto::{
    OpenItemsQuery, PostInput, REQUIRED, SaveInput, YearQuery,
};
use crate::tenant::opening_balances::service::{DELETED, OpeningBalancesService};
use crate::tenant::purchase_invoices::handler::UPLOAD_INVALID;
use crate::tenant::sales::handler::respond;
use axum::extract::{Multipart, Query, State};
use axum::http::StatusCode;
use serde_json::json;
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/opening_balances/get", tag = "Accounting",
    summary = "The opening balance of a fiscal year (empty when there is none)",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Opening balance", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::opening_balances::model::OpeningBalanceView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found")
    )
)]
#[instrument(
    name = "obvia::tenant::opening_balances::handler::get",
    skip(app_state)
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.get(&payload.fiscal_year_id).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    put, path = "/api/opening_balances/save", tag = "Accounting",
    summary = "Save the draft opening balance of the first fiscal year (replaces all lines)",
    request_body = SaveInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Saved", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::opening_balances::model::OpeningBalanceView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 409, description = "Changed in the meantime"),
        (status = 422, description = "Errors per line, or not allowed (message says why)")
    )
)]
#[instrument(
    name = "obvia::tenant::opening_balances::handler::save",
    skip(app_state)
)]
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

/// The form of `/import` (multipart/form-data).
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
pub struct OpeningImportForm {
    /// The CSV file.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
    /// `;`, `,` or `tab`; detected when left out.
    pub separator: Option<String>,
    /// `true`: the first line is a header and is skipped; `false`: it is a
    /// line; detected when left out.
    pub header: Option<bool>,
}

/// Separator and header chosen on the screen, if any.
fn csv_option(options: &mut CsvOptions, name: &str, value: &str) -> Result<(), &'static str> {
    match (name, value.trim()) {
        (_, "") => {}
        ("separator", ";") => options.separator = Some(b';'),
        ("separator", ",") => options.separator = Some(b','),
        ("separator", "tab" | "\t") => options.separator = Some(b'\t'),
        ("header", "true") => options.header = Some(true),
        ("header", "false") => options.header = Some(false),
        _ => return Err(OPTION_INVALID),
    }
    Ok(())
}

pub const OPTION_INVALID: &str = "Érvénytelen beállítás";

async fn read_file(
    mut multipart: Multipart,
) -> Result<(Vec<u8>, CsvOptions), AccountingServiceError> {
    let file_error = |message: &str| AccountingServiceError::Fields(json!({ "file": message }));
    let upload_error = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            file_error(FILE_TOO_LARGE)
        } else {
            file_error(UPLOAD_INVALID)
        }
    };
    let mut file = None;
    let mut options = CsvOptions::default();
    while let Some(field) = multipart.next_field().await.map_err(upload_error)? {
        match field.name() {
            Some("file") => file = Some(field.bytes().await.map_err(upload_error)?.to_vec()),
            Some(name @ ("separator" | "header")) => {
                let name = name.to_string();
                let value = field.text().await.map_err(upload_error)?;
                csv_option(&mut options, &name, &value)
                    .map_err(|message| AccountingServiceError::Fields(json!({ name: message })))?;
            }
            _ => {}
        }
    }
    Ok((file.ok_or_else(|| file_error(REQUIRED))?, options))
}

#[utoipa::path(
    post, path = "/api/opening_balances/import", tag = "Accounting",
    summary = "Read opening balance lines from a CSV file (at most 5 MB); nothing is saved",
    description = "multipart/form-data with the field `file`, optionally `separator` (`;`, `,` or `tab`) and `header` (`true`/`false`). Columns: account; contact (VAT number or exact name); debit; credit; document number; document date; due date; payment reference. Fields may be quoted (RFC 4180). Separator and header are detected when not given; the result gives the ones used. UTF-8 (BOM allowed) or Windows-1252. Amounts with a wrong grouping (e.g. `12.34,56`) are refused per line with the text of the file. Returns the lines read and the errors per line number.",
    request_body(content = OpeningImportForm, content_type = "multipart/form-data"),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Lines and errors", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::opening_balances::model::ImportResult>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file, too large, empty or not UTF-8")
    )
)]
#[instrument(
    name = "obvia::tenant::opening_balances::handler::import",
    skip(app_state, multipart)
)]
pub async fn import<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    multipart: Multipart,
) -> HandlerResult {
    let (data, options) = map_handler_err(read_file(multipart).await, app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.import(data, options).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/opening_balances/post", tag = "Accounting",
    summary = "Book the draft opening balance in the opening journal on the first day of the year",
    description = "It must balance. Lines with a document number become open items, matched in the bank like invoices.",
    request_body = PostInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Posted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::opening_balances::model::OpeningBalanceView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 409, description = "Changed in the meantime"),
        (status = 422, description = "Not allowed, empty, not balanced or no opening journal")
    )
)]
#[instrument(
    name = "obvia::tenant::opening_balances::handler::post",
    skip(app_state)
)]
pub async fn post<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<PostInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.post(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/opening_balances/delete", tag = "Accounting",
    summary = "Delete the draft opening balance of a fiscal year",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "No draft"),
        (status = 422, description = "Posted")
    )
)]
#[instrument(
    name = "obvia::tenant::opening_balances::handler::delete",
    skip(app_state)
)]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(
        service.delete(&payload.fiscal_year_id).await,
        app_state.clone(),
    )
    .await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(DELETED),
    )
    .await
}

#[utoipa::path(
    get, path = "/api/opening_balances/open_items", tag = "Accounting",
    summary = "The open items of the posted opening balance",
    params(OpenItemsQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Open items", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::opening_balances::model::OpenItem>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::opening_balances::handler::open_items",
    skip(app_state)
)]
pub async fn open_items<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<OpenItemsQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.open_items(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}
