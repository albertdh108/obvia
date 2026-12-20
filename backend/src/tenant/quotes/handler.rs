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
use crate::tenant::quotes::dto::{QuoteInput, QuoteInputHelper, SetStatusInput};
use crate::tenant::quotes::service::QuotesService;
use crate::tenant::sales::document::{IdInput, MAIL_SENT, SendInput, VersionInput};
use crate::tenant::sales::handler::{pdf_response, respond};
use crate::tenant::sales::query::{QuoteFilterBy, QuoteOrderBy};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

pub const QUOTE_DELETED: &str = "Az árajánlat törlése sikeresen megtörtént";

#[utoipa::path(
    get, path = "/api/quotes/get", tag = "Sales",
    summary = "Get a quote with its lines and totals",
    params(("uuid" = uuid::Uuid, Query, description = "Quote ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Quote", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::quotes::model::QuoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::get", skip(app_state))]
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
    get, path = "/api/quotes/list", tag = "Sales",
    summary = "List quotes",
    description = "Filter on customer_id, customer_name, status, display_number or quote_date; order on quote_date, display_number, customer_name, status, valid_until, total or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of quotes", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::quotes::model::QuoteResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<QuoteOrderBy, QuoteFilterBy>::from_str(payload.q()),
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
    post, path = "/api/quotes/create", tag = "Sales",
    summary = "Create a draft quote",
    request_body = QuoteInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::quotes::model::QuoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<QuoteInput, QuoteInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.create(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/quotes/update", tag = "Sales",
    summary = "Update a draft quote; its lines are replaced",
    request_body = QuoteInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::quotes::model::QuoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "Invalid input or not a draft")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<QuoteInput, QuoteInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/quotes/delete", tag = "Sales",
    summary = "Delete a draft quote",
    params(("uuid" = uuid::Uuid, Query, description = "Quote ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::delete", skip(app_state))]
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
        SimpleMessageResponse::new(QUOTE_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/quotes/issue", tag = "Sales",
    summary = "Issue a draft quote: it gets the next number of its year",
    description = "Issues the draft only if its updated_at still equals the one sent.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Quote issued", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::quotes::model::QuoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Not a draft or no lines")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::issue", skip(app_state))]
pub async fn issue<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.issue(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/quotes/set_status", tag = "Sales",
    summary = "Mark an issued quote accepted or rejected",
    request_body = SetStatusInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Status set", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::quotes::model::QuoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "This status change is not possible")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::set_status", skip(app_state))]
pub async fn set_status<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<SetStatusInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.set_status(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/quotes/to_invoice", tag = "Sales",
    summary = "Make a draft invoice from an issued or accepted quote",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft invoice created; the quote is invoiced", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "The quote is not issued or accepted")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::to_invoice", skip(app_state))]
pub async fn to_invoice<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.to_invoice(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    post, path = "/api/quotes/confirm", tag = "Sales",
    summary = "Confirm an issued or accepted quote: a confirmed sales order with its lines",
    description = "The quote becomes accepted and links to the order. Needs sales_orders:post (the route) and quotes:update.",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Order created and confirmed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "No update on quotes"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "Not issued or accepted, or already ordered")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::confirm", skip(app_state))]
pub async fn confirm<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    axum::Extension(gate): axum::Extension<crate::access::check::Gate>,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        crate::access::Permission::Grant(
            crate::access::Module::Quotes,
            crate::access::Action::Update,
        ),
    )
    .await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        crate::tenant::sales_orders::service::SalesOrdersService::confirm_quote(&service, &payload)
            .await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    get, path = "/api/quotes/print", tag = "Sales",
    summary = "The PDF of a quote, in the quote's language",
    params(("uuid" = uuid::Uuid, Query, description = "Quote ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::print", skip(app_state))]
pub async fn print<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let (pdf, name) = map_handler_err(service.print(payload.uuid).await, app_state).await?;
    pdf_response(pdf, &name)
}

#[utoipa::path(
    post, path = "/api/quotes/send", tag = "Sales",
    summary = "E-mail an issued quote as PDF",
    description = "`to` empty: the customer's e-mail. Without mail settings nothing is sent and 422 says so.",
    request_body = SendInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Sent", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "Draft, invalid address, or mail is not set up")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::send", skip(app_state))]
pub async fn send<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<SendInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(service.send(&payload).await, app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(MAIL_SENT),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::TEST_TIME;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::invoices::model::tests::test_invoice;
    use crate::tenant::invoices::repository::MockInvoicesRepository;
    use crate::tenant::invoicing_settings::model::tests::test_settings;
    use crate::tenant::invoicing_settings::repository::MockInvoicingSettingsRepository;
    use crate::tenant::quotes::dto::STATUS_INVALID;
    use crate::tenant::quotes::model::tests::test_quote;
    use crate::tenant::quotes::repository::{IssueOutcome, MockQuotesRepository, ToInvoiceOutcome};
    use crate::tenant::quotes::service::{NOT_INVOICEABLE, QUOTE_CHANGED};
    use crate::tenant::sales::document::{CustomerFacts, NO_LINES, ONLY_DRAFT};
    use crate::tenant::sales::repository::MockSalesRepository;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn app_state() -> MockAppState {
        let mut app_state = MockAppState::new();
        app_state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        app_state
    }

    fn request(method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
            )
            .header("Content-Type", "application/json")
            .method(method)
            .uri(uri)
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn app(app_state: MockAppState) -> Router {
        Router::new().nest(
            "/api",
            crate::tenant::quotes::routes::routes(Arc::new(app_state)),
        )
    }

    fn with_lookups(state: &mut MockAppState, usable: Vec<Uuid>) {
        let mut sales = MockSalesRepository::new();
        sales.expect_customer().returning(|id| {
            Ok(Some(CustomerFacts {
                id,
                name: "Test Customer".to_string(),
                customer_type: "natural".to_string(),
                language: None,
                payment_days: Some(10),
                vat_number: None,
                email: None,
                contact_name: None,
                billing_address: None,
            }))
        });
        sales
            .expect_usable_taxes()
            .returning(move |_| Ok(usable.clone()));
        let sales = Arc::new(sales);
        state
            .expect_sales_repo()
            .returning(move |_| Ok(sales.clone()));
        let mut settings = MockInvoicingSettingsRepository::new();
        settings.expect_get().returning(|| Ok(test_settings()));
        let settings = Arc::new(settings);
        state
            .expect_invoicing_settings_repo()
            .returning(move |_| Ok(settings.clone()));
    }

    fn with_quotes(state: &mut MockAppState, repo: MockQuotesRepository) {
        let repo = Arc::new(repo);
        state
            .expect_quotes_repo()
            .returning(move |_| Ok(repo.clone()));
    }

    #[tokio::test]
    async fn test_create_uses_the_validity_and_language_of_the_settings() {
        let tax_id = Uuid::now_v7();
        let settings = test_settings();
        let expected_until = "2027-01-15"
            .parse::<chrono::NaiveDate>()
            .unwrap()
            .checked_add_days(chrono::Days::new(settings.quote_validity_days as u64))
            .unwrap();
        let mut state = app_state();
        with_lookups(&mut state, vec![tax_id]);
        let mut repo = MockQuotesRepository::new();
        repo.expect_insert_draft()
            .withf(move |draft, _| {
                draft.second_date == expected_until && draft.language == settings.language
            })
            .times(1)
            .returning(|_, _| Ok(test_quote("draft")));
        with_quotes(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/quotes/create",
                json!({
                    "customer_id": Uuid::now_v7(),
                    "quote_date": "2027-01-15",
                    "lines": [{"description": "Roof tent", "quantity": "1", "unit_price": "1499.99", "tax_id": tax_id}],
                }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    async fn issue(outcome: IssueOutcome) -> (StatusCode, serde_json::Value) {
        let mut repo = MockQuotesRepository::new();
        repo.expect_issue()
            .returning(move |_, _| Ok(outcome.clone()));
        repo.expect_get_full()
            .returning(|_| Ok(test_quote("issued")));
        let mut state = app_state();
        with_quotes(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/quotes/issue",
                json!({"id": Uuid::now_v7(), "updated_at": *TEST_TIME}),
            ))
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_issue() {
        let (status, body) = issue(IssueOutcome::Issued).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["display_number"], json!("O2027/00001"));
        let (status, body) = issue(IssueOutcome::Changed).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["message"], json!(QUOTE_CHANGED));
        let (status, body) = issue(IssueOutcome::NoLines).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(NO_LINES));
    }

    #[tokio::test]
    async fn test_set_status_accepts_only_accepted_or_rejected() {
        let mut repo = MockQuotesRepository::new();
        repo.expect_set_status().never();
        let mut state = app_state();
        with_quotes(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/quotes/set_status",
                json!({"id": Uuid::now_v7(), "status": "invoiced"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(STATUS_INVALID)
        );
    }

    #[tokio::test]
    async fn test_delete_refuses_an_issued_quote() {
        let mut repo = MockQuotesRepository::new();
        repo.expect_get_full()
            .returning(|_| Ok(test_quote("issued")));
        repo.expect_delete_draft().never();
        let mut state = app_state();
        with_quotes(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "DELETE",
                &format!("/api/quotes/delete?uuid={}", Uuid::now_v7()),
                json!({}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(ONLY_DRAFT)
        );
    }

    async fn to_invoice(outcome: ToInvoiceOutcome) -> (StatusCode, serde_json::Value) {
        let mut state = app_state();
        with_lookups(&mut state, vec![]);
        let mut repo = MockQuotesRepository::new();
        repo.expect_get_full()
            .returning(|_| Ok(test_quote("accepted")));
        repo.expect_to_invoice()
            .withf(|_, invoice_date, due_date, _| {
                *due_date
                    == invoice_date
                        .checked_add_days(chrono::Days::new(10))
                        .unwrap()
            })
            .returning(move |_, _, _, _| Ok(outcome.clone()));
        with_quotes(&mut state, repo);
        let mut invoices = MockInvoicesRepository::new();
        invoices
            .expect_get_full()
            .returning(|_| Ok(test_invoice("invoice", "draft")));
        let invoices = Arc::new(invoices);
        state
            .expect_invoices_repo()
            .returning(move |_| Ok(invoices.clone()));
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/quotes/to_invoice",
                json!({"id": Uuid::now_v7()}),
            ))
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_to_invoice() {
        let (status, body) = to_invoice(ToInvoiceOutcome::Created(Uuid::now_v7())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["kind"], json!("invoice"));
        let (status, body) = to_invoice(ToInvoiceOutcome::NotInvoiceable).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(NOT_INVOICEABLE));
    }
}
