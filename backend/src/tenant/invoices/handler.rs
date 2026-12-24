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
use crate::tenant::invoices::dto::{FinalizeInput, InvoiceInput, InvoiceInputHelper};
use crate::tenant::invoices::service::InvoicesService;
#[cfg(feature = "peppol")]
use crate::tenant::peppol::service::PeppolService;
use crate::tenant::sales::document::{IdInput, MAIL_SENT, SendInput, VersionInput};
use crate::tenant::sales::handler::{pdf_response, respond};
use crate::tenant::sales::query::{InvoiceFilterBy, InvoiceOrderBy};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

pub const INVOICE_DELETED: &str = "A számla törlése sikeresen megtörtént";

#[utoipa::path(
    get, path = "/api/invoices/get", tag = "Sales",
    summary = "Get an invoice or credit note with its lines and totals",
    params(("uuid" = uuid::Uuid, Query, description = "Invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Quote", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::get", skip(app_state))]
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
    get, path = "/api/invoices/list", tag = "Sales",
    summary = "List invoices and credit notes",
    description = "Filter on kind (invoice or credit_note), customer_id, customer_name, status, display_number or invoice_date; order on invoice_date, display_number, customer_name, status, due_date, total or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of invoices", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::invoices::model::InvoiceResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<InvoiceOrderBy, InvoiceFilterBy>::from_str(payload.q()),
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
    post, path = "/api/invoices/create", tag = "Sales",
    summary = "Create a draft invoice",
    request_body = InvoiceInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<InvoiceInput, InvoiceInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.create(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/invoices/update", tag = "Sales",
    summary = "Update a draft invoice or credit note; its lines are replaced",
    request_body = InvoiceInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found"),
        (status = 422, description = "Invalid input or not a draft")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<InvoiceInput, InvoiceInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/invoices/delete", tag = "Sales",
    summary = "Delete a draft invoice or credit note",
    params(("uuid" = uuid::Uuid, Query, description = "Invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::delete", skip(app_state))]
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
        SimpleMessageResponse::new(INVOICE_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/invoices/finalize", tag = "Sales",
    summary = "Make a draft invoice or credit note final",
    description = "In one transaction: the next number of the year, the structured reference, copies of seller and customer, the totals and the posted journal entry in the sales journal. Only if updated_at still equals the one sent. A final document never changes. With send_peppol \"true\" it is then sent over Peppol; a problem with that is kept on the document (peppol_status failed, peppol_errors) and does not undo the finalize.",
    request_body = FinalizeInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Final", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Already final, no lines, zero total, incomplete settings, no open fiscal year, unusable account or tax")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::finalize", skip(app_state))]
pub async fn finalize<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<FinalizeInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let version = VersionInput {
        id: payload.id,
        updated_at: payload.updated_at,
    };
    #[cfg_attr(not(feature = "peppol"), allow(unused_mut))]
    let mut result = map_handler_err(service.finalize(&version).await, app_state.clone()).await?;
    // Without Peppol in the build, or with Peppol not active for the
    // company (ADR 0017), the request to send is ignored: the invoice is
    // final, as with a failed send.
    #[cfg(feature = "peppol")]
    if payload.send_peppol.trim() == "true"
        && let Some(tenant) = claims.active_tenant()
        && crate::modules::active_for(&*app_state, tenant, "peppol").await
    {
        match service.send_after_finalize(payload.id).await {
            Ok(()) => {
                result =
                    map_handler_err(service.get_full(payload.id).await, app_state.clone()).await?;
            }
            Err(e) => tracing::error!("Peppol send after finalize of {}: {e}", payload.id),
        }
    }
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/invoices/credit", tag = "Sales",
    summary = "Make a draft credit note with the lines of a final invoice",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft credit note created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found"),
        (status = 422, description = "Not a final invoice")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::credit", skip(app_state))]
pub async fn credit<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.credit(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    get, path = "/api/invoices/print", tag = "Sales",
    summary = "The PDF of an invoice or credit note, in its language",
    params(("uuid" = uuid::Uuid, Query, description = "Invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::print", skip(app_state))]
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
    post, path = "/api/invoices/send", tag = "Sales",
    summary = "E-mail a final invoice or credit note as PDF",
    description = "`to` empty: the customer's e-mail. Without mail settings nothing is sent and 422 says so.",
    request_body = SendInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Sent", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Invoice not found"),
        (status = 422, description = "Draft, invalid address, or mail is not set up")
    )
)]
#[instrument(name = "obvia::tenant::invoices::handler::send", skip(app_state))]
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
    use crate::common::config::mail_config::tests::test_mail_config_builder;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::pdf::tests::extract_pdf_text;
    use crate::common::tests::MockAppState;
    use crate::tenant::invoices::model::InvoiceFull;
    use crate::tenant::invoices::model::tests::test_invoice;
    use crate::tenant::invoices::repository::{
        CreditOutcome, FinalizeOutcome, MockInvoicesRepository,
    };
    use crate::tenant::invoices::service::{
        CREDIT_EXCEEDS_INVOICE, DATE_BEFORE_LAST_FINAL, INVOICE_CHANGED, ONLY_FINAL_CREDITABLE,
        SELLER_INCOMPLETE, SETTINGS_INCOMPLETE,
    };
    use crate::tenant::invoicing_settings::model::tests::test_settings;
    use crate::tenant::invoicing_settings::repository::MockInvoicingSettingsRepository;
    use crate::tenant::sales::document::{CustomerFacts, MAIL_OFF, ONLY_DRAFT, TAX_UNUSABLE};
    use crate::tenant::sales::model::{SalesLineView, VatBreakdownView};
    use crate::tenant::sales::repository::MockSalesRepository;
    use crate::tenant::sales::service::TAX_NOT_ON_INVOICE;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, header};
    use bigdecimal::BigDecimal;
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
            crate::tenant::invoices::routes::routes(Arc::new(app_state)),
        )
    }

    fn customer(id: Uuid, payment_days: Option<i32>, language: Option<&str>) -> CustomerFacts {
        CustomerFacts {
            id,
            name: "Test Customer".to_string(),
            customer_type: "company".to_string(),
            language: language.map(str::to_string),
            payment_days,
            vat_number: None,
            email: Some("customer@example.com".to_string()),
            contact_name: None,
            billing_address: None,
        }
    }

    /// The shared lookups: the customer exists, `usable` taxes can be used.
    fn with_lookups(state: &mut MockAppState, customer_facts: CustomerFacts, usable: Vec<Uuid>) {
        let mut sales = MockSalesRepository::new();
        sales
            .expect_customer()
            .returning(move |_| Ok(Some(customer_facts.clone())));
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

    fn with_invoices(state: &mut MockAppState, repo: MockInvoicesRepository) {
        let repo = Arc::new(repo);
        state
            .expect_invoices_repo()
            .returning(move |_| Ok(repo.clone()));
    }

    fn body(customer_id: Uuid, tax_id: Uuid) -> serde_json::Value {
        json!({
            "customer_id": customer_id,
            "invoice_date": "2027-01-15",
            "lines": [{
                "description": "Consultancy",
                "quantity": "2",
                "unit_price": "50",
                "discount_type": "percent",
                "discount_value": "10",
                "tax_id": tax_id,
            }],
        })
    }

    #[tokio::test]
    async fn test_create_fills_in_due_date_and_language_from_the_customer() {
        let (customer_id, tax_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut state = app_state();
        with_lookups(
            &mut state,
            customer(customer_id, Some(14), Some("fr")),
            vec![tax_id],
        );
        let mut repo = MockInvoicesRepository::new();
        repo.expect_insert_draft()
            .withf(|draft, _| {
                draft.second_date == "2027-01-29".parse().unwrap()
                    && draft.language == "fr"
                    && draft.lines[0].net == 90
            })
            .times(1)
            .returning(|_, _| Ok(test_invoice("invoice", "draft")));
        with_invoices(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/create",
                body(customer_id, tax_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn test_create_refuses_an_unusable_tax() {
        let (customer_id, tax_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut state = app_state();
        with_lookups(&mut state, customer(customer_id, None, None), vec![]);
        let mut repo = MockInvoicesRepository::new();
        repo.expect_insert_draft().never();
        with_invoices(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/create",
                body(customer_id, tax_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["line_errors"][0]["tax_id"],
            json!(TAX_UNUSABLE)
        );
    }

    #[tokio::test]
    async fn test_create_reports_field_errors() {
        let response = app(app_state())
            .oneshot(request(
                "POST",
                "/api/invoices/create",
                json!({"invoice_date": "2027-02-01", "due_date": "2027-01-01", "lines": [{}]}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let fields = extract_json_response(response).await["error"]["fields"].clone();
        assert!(fields["customer_id"].is_string());
        assert!(fields["due_date"].is_string());
        assert!(fields["line_errors"][0]["description"].is_string());
    }

    #[tokio::test]
    async fn test_update_refuses_a_final_invoice() {
        let final_invoice = test_invoice("invoice", "final");
        let id = final_invoice.invoice.id;
        let mut repo = MockInvoicesRepository::new();
        repo.expect_get_full()
            .returning(move |_| Ok(final_invoice.clone()));
        repo.expect_update_draft().never();
        let mut state = app_state();
        with_invoices(&mut state, repo);
        let mut input = body(Uuid::now_v7(), Uuid::now_v7());
        input["id"] = json!(id);
        let response = app(state)
            .oneshot(request("PUT", "/api/invoices/update", input))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(ONLY_DRAFT)
        );
    }

    async fn finalize(outcome: FinalizeOutcome) -> (StatusCode, serde_json::Value) {
        let draft = test_invoice("invoice", "draft");
        let final_invoice = test_invoice("invoice", "final");
        let id = draft.invoice.id;
        let mut repo = MockInvoicesRepository::new();
        let mut first = true;
        repo.expect_get_full().returning(move |_| {
            let result = if first {
                draft.clone()
            } else {
                final_invoice.clone()
            };
            first = false;
            Ok(result)
        });
        repo.expect_finalize()
            .withf(move |invoice_id, updated_at, _| *invoice_id == id && *updated_at == *TEST_TIME)
            .times(1)
            .returning(move |_, _, _| Ok(outcome.clone()));
        let mut state = app_state();
        with_invoices(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/finalize",
                json!({"id": id, "updated_at": *TEST_TIME}),
            ))
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_finalize() {
        let (status, body) = finalize(FinalizeOutcome::Finalized).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["status"], json!("final"));
        assert_eq!(body["data"]["display_number"], json!("2027/00001"));

        let (status, body) = finalize(FinalizeOutcome::Changed).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["message"], json!(INVOICE_CHANGED));

        let (status, body) = finalize(FinalizeOutcome::SettingsIncomplete).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(SETTINGS_INCOMPLETE));

        let (status, body) = finalize(FinalizeOutcome::CreditExceedsInvoice).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(CREDIT_EXCEEDS_INVOICE));

        let (status, body) = finalize(FinalizeOutcome::DateBeforeLastFinal).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(DATE_BEFORE_LAST_FINAL));

        let (status, body) = finalize(FinalizeOutcome::SellerIncomplete).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(SELLER_INCOMPLETE));
    }

    /// ADR 0017: with Peppol not active for the company, "send over
    /// Peppol" is ignored; the invoice is made final and nothing is sent
    /// (a send would call the Peppol repository, which has no expectation).
    #[cfg(feature = "peppol")]
    #[tokio::test]
    async fn test_finalize_does_not_send_when_peppol_is_inactive() {
        crate::access::repository::ALLOW_ALL_INACTIVE
            .with(|m| *m.borrow_mut() = vec!["peppol".to_string()]);
        let draft = test_invoice("invoice", "draft");
        let final_invoice = test_invoice("invoice", "final");
        let id = draft.invoice.id;
        let mut repo = MockInvoicesRepository::new();
        let mut first = true;
        repo.expect_get_full().returning(move |_| {
            let result = if first {
                draft.clone()
            } else {
                final_invoice.clone()
            };
            first = false;
            Ok(result)
        });
        repo.expect_finalize()
            .times(1)
            .returning(|_, _, _| Ok(FinalizeOutcome::Finalized));
        let mut state = app_state();
        with_invoices(&mut state, repo);
        state.expect_peppol_repo().never();
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/finalize",
                json!({"id": id, "updated_at": *TEST_TIME, "send_peppol": "true"}),
            ))
            .await
            .unwrap();
        crate::access::repository::ALLOW_ALL_INACTIVE.with(|m| m.borrow_mut().clear());
        assert_eq!(response.status(), StatusCode::OK);
        let body = extract_json_response(response).await;
        assert_eq!(body["data"]["status"], json!("final"));
    }

    #[tokio::test]
    async fn test_credit_only_a_final_invoice() {
        let mut repo = MockInvoicesRepository::new();
        repo.expect_credit()
            .returning(|_, _, _| Ok(CreditOutcome::NotCreditable));
        let mut state = app_state();
        with_invoices(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/credit",
                json!({"id": Uuid::now_v7()}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(ONLY_FINAL_CREDITABLE)
        );
    }

    /// A final invoice in Dutch for a private customer, with its copies.
    fn final_invoice() -> InvoiceFull {
        let mut invoice = test_invoice("invoice", "final");
        let tax_id = Uuid::now_v7();
        invoice.invoice.customer_type = "natural".to_string();
        // 1 × 100.00 with a discount of 10.00, VAT 21%: incl. VAT the reader
        // sees 121.00 − 12.10 = 108.90.
        invoice.lines = vec![SalesLineView {
            id: Uuid::now_v7(),
            line_no: 1,
            product_id: None,
            service_id: None,
            description: "Consultancy".to_string(),
            quantity: BigDecimal::from(1),
            unit_price: BigDecimal::from(100),
            discount_type: "amount".to_string(),
            discount_value: BigDecimal::from(10),
            tax_id,
            tax_label: "BTW 21%".to_string(),
            vat_rate: Some(BigDecimal::from(21)),
            net: BigDecimal::from(90),
            unit_price_incl: BigDecimal::from(121),
            discount_value_incl: "12.10".parse().unwrap(),
            net_incl: "108.90".parse().unwrap(),
            sales_order_line_id: None,
            purchase_price: None,
        }];
        invoice.vat_breakdown = vec![VatBreakdownView {
            tax_id,
            description: "BTW 21%".to_string(),
            rate: Some(BigDecimal::from(21)),
            base: BigDecimal::from(90),
            vat: "18.90".parse().unwrap(),
            legal_text: String::new(),
        }];
        invoice.invoice.total_net = BigDecimal::from(90);
        invoice.invoice.total_vat = "18.90".parse().unwrap();
        invoice.invoice.total = "108.90".parse().unwrap();
        invoice.seller_copy = Some(json!({
            "name": "Example BV", "address": "Kerkstraat 1, BE-1000 Brussel",
            "vat_number": "BE0123456789", "email": "info@example.com",
            "iban": "BE68539007547034", "bic": "GEBABEBB",
        }));
        invoice.customer_copy =
            Some(json!({"name": "Test Customer", "address": "Rue 2, BE-4000 Liège"}));
        invoice
    }

    #[tokio::test]
    async fn test_print_is_in_the_document_language() {
        let invoice = final_invoice();
        let mut repo = MockInvoicesRepository::new();
        repo.expect_get_full()
            .returning(move |_| Ok(invoice.clone()));
        let mut state = app_state();
        with_invoices(&mut state, repo);
        let response = app(state)
            .oneshot(
                Request::builder()
                    .header(
                        "Authorization",
                        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
                    )
                    .uri(format!("/api/invoices/print?uuid={}", Uuid::now_v7()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(
            response.headers()[header::CONTENT_DISPOSITION],
            r#"inline; filename="invoice-2027-00001.pdf""#
        );
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let text = extract_pdf_text(&bytes).unwrap();
        for expected in [
            "Factuur",
            "Te betalen",
            "121,00",
            "+++202/7000/00122+++",
            "Prijzen inclusief btw",
        ] {
            assert!(text.contains(expected), "{expected} missing in {text}");
        }
    }

    #[tokio::test]
    async fn test_send_without_mail_settings_says_so() {
        let invoice = final_invoice();
        let mut repo = MockInvoicesRepository::new();
        repo.expect_get_full()
            .returning(move |_| Ok(invoice.clone()));
        let mut state = app_state();
        with_invoices(&mut state, repo);
        state.expect_send().times(1).returning(|_| Ok(None));
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/send",
                json!({"id": Uuid::now_v7()}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(MAIL_OFF)
        );
    }

    #[tokio::test]
    async fn test_send_with_mail_settings() {
        let invoice = final_invoice();
        let mut repo = MockInvoicesRepository::new();
        repo.expect_get_full()
            .returning(move |_| Ok(invoice.clone()));
        let mut state = MockAppState::new();
        state.expect_config().return_const(
            test_app_config_builder()
                .mail(
                    test_mail_config_builder()
                        .mail_enabled(true)
                        .build()
                        .unwrap(),
                )
                .build()
                .unwrap(),
        );
        with_invoices(&mut state, repo);
        state
            .expect_send()
            .withf(|message| {
                let raw = String::from_utf8_lossy(&message.formatted()).to_string();
                raw.contains("Subject: Factuur 2027/00001")
                    && raw.contains("invoice-2027-00001.pdf")
                    && raw.contains("To: other@example.com")
            })
            .times(1)
            .returning(|_| Ok(None));
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/invoices/send",
                json!({"id": Uuid::now_v7(), "to": "other@example.com"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    /// Edits a draft credit note whose invoice used `invoice_tax`, with a
    /// line on `line_tax`.
    async fn edit_credit_note(
        invoice_tax: Uuid,
        line_tax: Uuid,
    ) -> (StatusCode, serde_json::Value) {
        let credit_note = test_invoice("credit_note", "draft");
        let (id, customer_id) = (credit_note.invoice.id, credit_note.invoice.customer_id);
        let mut repo = MockInvoicesRepository::new();
        repo.expect_get_full()
            .returning(move |_| Ok(credit_note.clone()));
        repo.expect_invoice_taxes()
            .times(1)
            .returning(move |_| Ok(vec![invoice_tax]));
        repo.expect_update_draft()
            .withf(move |draft| draft.customer_id == customer_id)
            .returning(|_| Ok(test_invoice("credit_note", "draft")));
        let mut state = app_state();
        let mut sales = MockSalesRepository::new();
        sales
            .expect_customer()
            .returning(|id| Ok(Some(customer(id, None, None))));
        // The tax of the invoice may be inactive by now: not checked.
        sales.expect_usable_taxes().never();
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
        with_invoices(&mut state, repo);
        // Another customer is sent; the credit note keeps its own.
        let mut input = body(Uuid::now_v7(), line_tax);
        input["id"] = json!(id);
        let response = app(state)
            .oneshot(request("PUT", "/api/invoices/update", input))
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_a_credit_note_uses_the_taxes_of_its_invoice() {
        let tax = Uuid::now_v7();
        let (status, _) = edit_credit_note(tax, tax).await;
        assert_eq!(status, StatusCode::OK);
        let (status, body) = edit_credit_note(tax, Uuid::now_v7()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"]["fields"]["line_errors"][0]["tax_id"],
            json!(TAX_NOT_ON_INVOICE)
        );
    }

    #[tokio::test]
    async fn test_a_draft_pdf_reads_the_addresses_in_the_document_language() {
        let mut draft = final_invoice();
        draft.invoice.status = "draft".to_string();
        draft.invoice.display_number = None;
        draft.invoice.language = "fr".to_string();
        draft.seller_copy = None;
        draft.customer_copy = None;
        let mut repo = MockInvoicesRepository::new();
        repo.expect_get_full().returning(move |_| Ok(draft.clone()));
        let mut sales = MockSalesRepository::new();
        sales.expect_parties().times(1).returning(|_, language| {
            assert_eq!(language, "fr");
            assert_eq!(
                crate::common::i18n::current(),
                crate::common::i18n::Lang::Fr
            );
            Ok((json!({"name": "Example BV"}), json!({"name": "Client SA"})))
        });
        let sales = Arc::new(sales);
        let mut state = app_state();
        state
            .expect_sales_repo()
            .returning(move |_| Ok(sales.clone()));
        with_invoices(&mut state, repo);
        let response = app(state)
            .oneshot(
                Request::builder()
                    .header(
                        "Authorization",
                        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
                    )
                    .uri(format!("/api/invoices/print?uuid={}", Uuid::now_v7()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let text = extract_pdf_text(&bytes).unwrap();
        assert!(
            text.contains("Facture") && text.contains("Brouillon"),
            "{text}"
        );
    }
}
