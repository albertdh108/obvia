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
use crate::tenant::bank_statements::service::{
    BankStatementsService, FILE_TOO_LARGE, StatementUpload,
};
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

async fn read_file(mut multipart: Multipart) -> Result<StatementUpload, AccountingServiceError> {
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
            file = Some(StatementUpload { file_name, data });
        }
    }
    file.ok_or_else(|| file_error(REQUIRED))
}

#[utoipa::path(
    post, path = "/api/bank_statements/import", tag = "Bank",
    summary = "Read a CODA or camt.053 file (at most 5 MB): one draft statement per statement in the file",
    description = "multipart/form-data with the field `file`. All or nothing: a file with an error, an unknown account (no financial journal with its IBAN), a non-euro account or a statement imported before is refused with a message under `fields.file`. Lines with the structured reference and open amount of an invoice, or with the IBAN of a supplier and the open amount of exactly one of its purchase invoices, are matched at once. Returns the ids of the new statements.",
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Imported: the statement ids", body = Vec<uuid::Uuid>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "No file, too large, a format the company's pack does not read, not a valid CODA or camt.053 file, unknown account, not euro, or imported before")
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
    summary = "Accept a suggestion of a line (its index in `suggestions`, with its target, target_id and amount; 409 when it changed)",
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
    let choice = map_handler_err(payload.parse().map_err(fields), app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.accept_suggestion(choice).await, app_state.clone()).await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::bank_statements::coda::tests::sample;
    use crate::tenant::bank_statements::model::ImportResult;
    use crate::tenant::bank_statements::model::tests::{test_full, test_statement};
    use crate::tenant::bank_statements::repository::{
        AllocateOutcome, AllocationTarget, ImportOutcome, MockBankStatementsRepository,
        PostOutcome, UnallocateOutcome,
    };
    use crate::tenant::bank_statements::service::{
        EARLIER_DRAFT, EXCEEDS_OPEN, PART_OF_POSTING, STATEMENT_CHANGED, STATEMENT_OLDER,
        UNKNOWN_ACCOUNT,
    };
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn app_with(repo: MockBankStatementsRepository) -> Router {
        app_in(repo, Some("BE"))
    }

    /// The routes for a company in `country`.
    fn app_in(repo: MockBankStatementsRepository, country: Option<&str>) -> Router {
        let mut state = MockAppState::new();
        crate::countries::repository::tests::with_country(&mut state, country);
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let repo = Arc::new(repo);
        state
            .expect_bank_statements_repo()
            .returning(move |_| Ok(repo.clone()));
        Router::new().nest("/api", super::super::routes::routes(Arc::new(state)))
    }

    fn bearer() -> String {
        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7())))
    }

    fn json_request(method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .header("Authorization", bearer())
            .header("Content-Type", "application/json")
            .method(method)
            .uri(uri)
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn upload(content: &[u8]) -> Request<Body> {
        let boundary = "x-boundary";
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"kbc.cod\"\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(content);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        Request::builder()
            .header("Authorization", bearer())
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .method("POST")
            .uri("/api/bank_statements/import")
            .body(Body::from(body))
            .unwrap()
    }

    #[tokio::test]
    async fn import_returns_the_statement_ids() {
        let statement = test_statement("draft");
        let id = statement.id;
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_import()
            .withf(|name, statements, _| name == "kbc.cod" && statements.len() == 1)
            .returning(move |_, _, _| {
                Ok(ImportOutcome::Imported(ImportResult {
                    statements: vec![statement.clone()],
                    auto_matched: 1,
                }))
            });
        let response = app_with(repo)
            .oneshot(upload(sample("090933755493").as_bytes()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(
            extract_json_response(response).await["data"],
            json!([id.to_string()])
        );
    }

    #[tokio::test]
    async fn import_refuses_a_bad_file_without_the_database() {
        let response = app_with(MockBankStatementsRepository::new())
            .oneshot(upload(b"not a coda file"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["file"],
            json!("A CODA-fájl hibás ebben a sorban: 1")
        );
    }

    #[tokio::test]
    async fn import_refuses_a_company_without_coda() {
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_import().never();
        let response = app_in(repo, Some("HU"))
            .oneshot(upload(sample("090933755493").as_bytes()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::countries::middleware::UNAVAILABLE)
        );
    }

    /// A Dutch company reads camt.053 and not CODA; a Belgian one CODA and
    /// not camt.053 (the format is told by the file).
    #[tokio::test]
    async fn import_reads_the_format_of_the_company() {
        use crate::tenant::bank_statements::camt053::tests::sample as camt;
        let file = camt("RF892027000001", "121.00");
        crate::countries::WITH_UNFINISHED
            .scope(true, async {
                let mut repo = MockBankStatementsRepository::new();
                repo.expect_import()
                    .withf(|_, statements, _| {
                        statements.len() == 1
                            && statements[0].bank_id.as_deref() == Some("20270301000001")
                            && statements[0].lines[0].structured_reference.as_deref()
                                == Some("RF892027000001")
                    })
                    .returning(|_, _, _| Ok(ImportOutcome::Duplicate("BNK/2027/041".into())));
                let response = app_in(repo, Some("NL"))
                    .oneshot(upload(file.as_bytes()))
                    .await
                    .unwrap();
                assert_eq!(
                    extract_json_response(response).await["error"]["fields"]["file"],
                    json!(
                        crate::tenant::bank_statements::service::STATEMENT_DUPLICATE
                            .replace("{0}", "BNK/2027/041")
                    )
                );
                let mut repo = MockBankStatementsRepository::new();
                repo.expect_import().never();
                let response = app_in(repo, Some("NL"))
                    .oneshot(upload(sample("090933755493").as_bytes()))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
                assert_eq!(
                    extract_json_response(response).await["error"]["message"],
                    json!(crate::countries::middleware::UNAVAILABLE)
                );
                let mut repo = MockBankStatementsRepository::new();
                repo.expect_import().never();
                let response = app_in(repo, Some("NL"))
                    .oneshot(upload(b"<Document/>"))
                    .await
                    .unwrap();
                assert_eq!(
                    extract_json_response(response).await["error"]["fields"]["file"],
                    json!(crate::tenant::bank_statements::camt053::CAMT_NOT_A_STATEMENT)
                );
            })
            .await;
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_import().never();
        let response = app_with(repo)
            .oneshot(upload(file.as_bytes()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::countries::middleware::UNAVAILABLE)
        );
    }

    #[tokio::test]
    async fn import_refuses_a_statement_older_than_a_posted_one() {
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_import()
            .returning(|_, _, _| Ok(ImportOutcome::OlderThanPosted("BNK/2027/005".into())));
        let response = app_with(repo)
            .oneshot(upload(sample("090933755493").as_bytes()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["file"],
            json!(STATEMENT_OLDER.replace("{0}", "BNK/2027/005"))
        );
    }

    #[tokio::test]
    async fn import_names_an_unknown_account() {
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_import()
            .returning(|_, _, _| Ok(ImportOutcome::UnknownAccount("BE21001234567803".into())));
        let response = app_with(repo)
            .oneshot(upload(sample("090933755493").as_bytes()))
            .await
            .unwrap();
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["file"],
            json!(UNKNOWN_ACCOUNT.replace("{0}", "BE21001234567803"))
        );
    }

    #[tokio::test]
    async fn post_maps_its_outcomes() {
        for (outcome, status, message) in [
            (
                PostOutcome::Changed,
                StatusCode::CONFLICT,
                STATEMENT_CHANGED,
            ),
            (
                PostOutcome::EarlierDraft,
                StatusCode::UNPROCESSABLE_ENTITY,
                EARLIER_DRAFT,
            ),
        ] {
            let mut repo = MockBankStatementsRepository::new();
            repo.expect_post()
                .returning(move |_, _, _| Ok(outcome.clone()));
            let response = app_with(repo)
                .oneshot(json_request(
                    "POST",
                    "/api/bank_statements/post",
                    json!({"id": Uuid::now_v7(), "updated_at": "2027-01-15T10:00:00Z"}),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), status);
            assert_eq!(
                extract_json_response(response).await["error"]["message"],
                json!(message)
            );
        }
    }

    #[tokio::test]
    async fn allocate_parses_and_returns_the_statement() {
        let full = test_full("draft");
        let statement_id = full.statement.id;
        let (line_id, invoice_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_allocate()
            .withf(move |request, _| {
                request.line_id == line_id
                    && request.target == AllocationTarget::Invoice(invoice_id)
                    && request.amount == BigDecimal::from_str("12.50").unwrap()
            })
            .returning(move |_, _| Ok(AllocateOutcome::Allocated(statement_id)));
        repo.expect_get_full().returning(move |_| Ok(full.clone()));
        let response = app_with(repo)
            .oneshot(json_request(
                "POST",
                "/api/bank_statements/lines/allocate",
                json!({"line_id": line_id, "target": "invoice", "target_id": invoice_id,
                       "amount": "12,50", "customer_id": ""}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            extract_json_response(response).await["data"]["display_number"],
            json!("BNK/2027/001")
        );
    }

    #[tokio::test]
    async fn allocate_reports_amount_problems_on_the_field() {
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_allocate()
            .returning(|_, _| Ok(AllocateOutcome::ExceedsOpen));
        let response = app_with(repo)
            .oneshot(json_request(
                "POST",
                "/api/bank_statements/lines/allocate",
                json!({"line_id": Uuid::now_v7(), "target": "account",
                       "target_id": Uuid::now_v7(), "amount": "5"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["amount"],
            json!(EXCEEDS_OPEN)
        );
    }

    #[tokio::test]
    async fn unallocate_refuses_a_match_of_the_posting() {
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_unallocate()
            .returning(|_, _| Ok(UnallocateOutcome::PartOfPosting));
        let response = app_with(repo)
            .oneshot(json_request(
                "POST",
                "/api/bank_statements/lines/unallocate",
                json!({"allocation_id": Uuid::now_v7()}),
            ))
            .await
            .unwrap();
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(PART_OF_POSTING)
        );
    }

    #[tokio::test]
    async fn accept_suggestion_with_a_stale_index_is_a_conflict() {
        let full = test_full("draft");
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_statement_of_line()
            .returning(|_| Ok(Uuid::now_v7()));
        repo.expect_get_full().returning(move |_| Ok(full.clone()));
        let response = app_with(repo)
            .oneshot(json_request(
                "POST",
                "/api/bank_statements/lines/accept_suggestion",
                json!({
                    "line_id": Uuid::now_v7(),
                    "index": "0",
                    "target": "invoice",
                    "target_id": Uuid::now_v7(),
                    "amount": "121.00"
                }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn open_documents_checks_the_direction() {
        let mut repo = MockBankStatementsRepository::new();
        repo.expect_open_documents()
            .withf(|incoming, customer, search| {
                !*incoming && customer.is_none() && search.as_deref() == Some("F-20")
            })
            .returning(|_, _, _| Ok(Vec::new()));
        let app = app_with(repo);
        let get = |uri: &str| {
            Request::builder()
                .header("Authorization", bearer())
                .uri(uri)
                .body(Body::empty())
                .unwrap()
        };
        let ok = app
            .clone()
            .oneshot(get(
                "/api/bank_statements/open_documents?direction=out&q=F-20",
            ))
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        let bad = app
            .oneshot(get("/api/bank_statements/open_documents?direction=up"))
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}
