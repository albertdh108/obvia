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

use crate::sales_orders::dto::{SalesOrderInput, SalesOrderInputHelper, ToDeliveryInput};
use crate::sales_orders::service::SalesOrdersService;
use axum::Extension;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use obvia::access::check::Gate;
use obvia::access::{Action, Module, Permission};
use obvia::common::AppStateInterface;
use obvia::common::dto::{SimpleMessageResponse, SuccessResponseBuilder, UuidParam};
use obvia::common::extractors::{ClientContext, UserInput, ValidJson};
use obvia::common::handler::{HandlerResult, map_handler_err};
use obvia::common::query_parser::{CommonRawQuery, ResourceQuery};
use obvia::common::service::BaseService;
use obvia::manager::auth::middleware::AuthenticatedUser;
use obvia::tenant::sales::document::{IdInput, MAIL_SENT, SendInput, VersionInput};
use obvia::tenant::sales::handler::{pdf_response, respond};
use obvia::tenant::sales::query::{SalesOrderFilterBy, SalesOrderOrderBy};
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

pub const ORDER_DELETED: &str = "A rendelés törlése sikeresen megtörtént";

#[utoipa::path(
    get, path = "/api/sales_orders/get", tag = "Sales",
    summary = "Get a sales order with its lines, progress, delivery notes and invoices",
    params(("uuid" = uuid::Uuid, Query, description = "Order ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Order", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::get_full(&service, payload.uuid).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/sales_orders/list", tag = "Sales",
    summary = "List sales orders",
    description = "Filter on customer_id, customer_name, status, delivery_status, invoice_status (to_invoice: something to invoice), display_number or order_date; order on order_date, display_number, customer_name, status, delivery_date, total or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of orders", body = obvia::common::dto::SuccessResponse<obvia::common::dto::PaginatorMeta, Vec<crate::sales_orders::model::SalesOrderResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<SalesOrderOrderBy, SalesOrderFilterBy>::from_str(payload.q()),
        app_state.clone(),
    )
    .await?;
    let (meta, data) = map_handler_err(
        SalesOrdersService::get_paged(&service, &query).await,
        app_state.clone(),
    )
    .await?;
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
    post, path = "/api/sales_orders/create", tag = "Sales",
    summary = "Create a draft sales order",
    request_body = SalesOrderInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<SalesOrderInput, SalesOrderInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::create(&service, &input).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/sales_orders/update", tag = "Sales",
    summary = "Update a draft sales order; its lines are replaced",
    request_body = SalesOrderInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found"),
        (status = 422, description = "Invalid input or not a draft")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<SalesOrderInput, SalesOrderInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::update(&service, &input).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/sales_orders/delete", tag = "Sales",
    summary = "Delete a draft sales order",
    params(("uuid" = uuid::Uuid, Query, description = "Order ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::delete", skip(app_state))]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(
        SalesOrdersService::delete(&service, payload.uuid).await,
        app_state.clone(),
    )
    .await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(ORDER_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/sales_orders/confirm", tag = "Sales",
    summary = "Confirm a draft sales order: it gets the next number of its year",
    description = "Confirms the draft only if its updated_at still equals the one sent.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Order confirmed", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Not a draft or no lines")
    )
)]
#[instrument(
    name = "obvia::tenant::sales_orders::handler::confirm",
    skip(app_state)
)]
pub async fn confirm<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::confirm(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/sales_orders/cancel", tag = "Sales",
    summary = "Cancel a confirmed sales order without validated delivery notes or invoices",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Order cancelled; its draft delivery notes are deleted", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found"),
        (status = 422, description = "Not confirmed, delivered or invoiced")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::cancel", skip(app_state))]
pub async fn cancel<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::cancel(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/sales_orders/to_invoice", tag = "Sales",
    summary = "Make a draft invoice of what is still to invoice on a confirmed order",
    description = "Goods are invoiced as delivered, services as ordered; each invoice line keeps its order line. Needs sales_invoices:create (the route) and sales_orders:view.",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft invoice created", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::tenant::invoices::model::InvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "No view on sales orders"),
        (status = 404, description = "Order not found"),
        (status = 422, description = "Not confirmed or nothing to invoice")
    )
)]
#[instrument(
    name = "obvia::tenant::sales_orders::handler::to_invoice",
    skip(app_state)
)]
pub async fn to_invoice<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        Permission::Grant(Module::SalesOrders, Action::View),
    )
    .await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::to_invoice(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    post, path = "/api/sales_orders/to_delivery", tag = "Sales",
    summary = "Make a draft delivery note of the goods still to deliver on a confirmed order",
    description = "Without warehouse_id the only active warehouse is taken, if there is one. Needs deliveries:create (the route) and sales_orders:view.",
    request_body = ToDeliveryInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft delivery note created", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::delivery_notes::model::DeliveryNoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "No view on sales orders"),
        (status = 404, description = "Order not found"),
        (status = 422, description = "Not confirmed or nothing to deliver")
    )
)]
#[instrument(
    name = "obvia::tenant::sales_orders::handler::to_delivery",
    skip(app_state)
)]
pub async fn to_delivery<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(payload): ValidJson<ToDeliveryInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        Permission::Grant(Module::SalesOrders, Action::View),
    )
    .await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        SalesOrdersService::to_delivery(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    get, path = "/api/sales_orders/print", tag = "Sales",
    summary = "The order confirmation as PDF, in the order's language",
    params(("uuid" = uuid::Uuid, Query, description = "Order ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = obvia::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::print", skip(app_state))]
pub async fn print<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let (pdf, name) = map_handler_err(
        SalesOrdersService::print(&service, payload.uuid).await,
        app_state,
    )
    .await?;
    pdf_response(pdf, &name)
}

#[utoipa::path(
    post, path = "/api/sales_orders/send", tag = "Sales",
    summary = "E-mail the confirmation of a confirmed order as PDF",
    description = "`to` empty: the customer's e-mail. Without mail settings nothing is sent and 422 says so.",
    request_body = SendInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Sent", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Order not found"),
        (status = 422, description = "Draft, invalid address, or mail is not set up")
    )
)]
#[instrument(name = "obvia::tenant::sales_orders::handler::send", skip(app_state))]
pub async fn send<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<SendInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(
        SalesOrdersService::send(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(MAIL_SENT),
    )
    .await
}

/// Moved from the quotes with the crate split (ADR 0017): the order
/// module confirms a quote into an order; the path stays.
#[utoipa::path(
    post, path = "/api/quotes/confirm", tag = "Sales",
    summary = "Confirm an issued or accepted quote: a confirmed sales order with its lines",
    description = "The quote becomes accepted and links to the order. Needs sales_orders:post (the route) and quotes:update.",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Order created and confirmed", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::sales_orders::model::SalesOrderFull>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "No update on quotes"),
        (status = 404, description = "Quote not found"),
        (status = 422, description = "Not issued or accepted, or already ordered")
    )
)]
#[instrument(name = "obvia::tenant::quotes::handler::confirm", skip(app_state))]
pub async fn confirm_quote<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    axum::Extension(gate): axum::Extension<obvia::access::check::Gate>,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        obvia::access::Permission::Grant(
            obvia::access::Module::Quotes,
            obvia::access::Action::Update,
        ),
    )
    .await?;
    let service = obvia::common::service::BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        crate::sales_orders::service::SalesOrdersService::confirm_quote(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[cfg(test)]
mod tests {
    use crate::delivery_notes::model::tests::test_delivery_note;
    use crate::delivery_notes::repository::MockDeliveryNotesRepository;
    use crate::sales_orders::model::tests::test_order;
    use crate::sales_orders::repository::{
        CancelOutcome, ConfirmOutcome, ConfirmQuoteOutcome, MockSalesOrdersRepository,
        ToDeliveryOutcome, ToInvoiceOutcome,
    };
    use crate::sales_orders::service::{
        ALREADY_ORDERED, CANCEL_DELIVERED, CANCEL_INVOICED, NOT_CONFIRMED, NOTHING_TO_DELIVER,
        NOTHING_TO_INVOICE, ORDER_CHANGED,
    };
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use obvia::common::TEST_TIME;
    use obvia::common::config::tests::test_app_config_builder;
    use obvia::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use obvia::common::tests::MockAppState;
    use obvia::tenant::invoices::model::tests::test_invoice;
    use obvia::tenant::invoices::repository::MockInvoicesRepository;
    use obvia::tenant::invoicing_settings::model::tests::test_settings;
    use obvia::tenant::invoicing_settings::repository::MockInvoicingSettingsRepository;
    use obvia::tenant::sales::document::{CustomerFacts, NO_LINES, ONLY_DRAFT};
    use obvia::tenant::sales::repository::MockSalesRepository;
    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};
    use std::sync::Arc;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn app_state() -> MockAppState {
        let mut app_state = MockAppState::new();
        app_state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        app_state
    }

    fn with_orders(_state: &mut MockAppState, repo: MockSalesOrdersRepository) {
        let repo = Arc::new(repo);
        crate::test_repos::set_sales_orders(repo.clone());
    }

    async fn call(state: MockAppState, uri: &str, body: Value) -> (StatusCode, Value) {
        let app = Router::new().nest("/api", crate::sales_orders::routes::routes(Arc::new(state)));
        let response = app
            .oneshot(
                Request::builder()
                    .header(
                        "Authorization",
                        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
                    )
                    .header("Content-Type", "application/json")
                    .method("POST")
                    .uri(uri)
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    async fn confirm(outcome: ConfirmOutcome) -> (StatusCode, Value) {
        let mut repo = MockSalesOrdersRepository::new();
        repo.expect_confirm()
            .returning(move |_, _, _, _| Ok(outcome.clone()));
        repo.expect_get_full()
            .returning(|_| Ok(test_order("confirmed")));
        let mut state = app_state();
        with_orders(&mut state, repo);
        call(
            state,
            "/api/sales_orders/confirm",
            json!({"id": Uuid::now_v7(), "updated_at": *TEST_TIME}),
        )
        .await
    }

    #[tokio::test]
    async fn test_confirm() {
        let (status, body) = confirm(ConfirmOutcome::Confirmed).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["display_number"], json!("B2027/00001"));
        let (status, body) = confirm(ConfirmOutcome::Changed).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["message"], json!(ORDER_CHANGED));
        let (status, body) = confirm(ConfirmOutcome::NoLines).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(NO_LINES));
        let (_, body) = confirm(ConfirmOutcome::NotDraft).await;
        assert_eq!(body["error"]["message"], json!(ONLY_DRAFT));
    }

    async fn cancel(outcome: CancelOutcome) -> (StatusCode, Value) {
        let mut repo = MockSalesOrdersRepository::new();
        repo.expect_cancel().returning(move |_| Ok(outcome.clone()));
        repo.expect_get_full()
            .returning(|_| Ok(test_order("cancelled")));
        let mut state = app_state();
        with_orders(&mut state, repo);
        call(
            state,
            "/api/sales_orders/cancel",
            json!({"id": Uuid::now_v7()}),
        )
        .await
    }

    #[tokio::test]
    async fn test_cancel() {
        let (status, body) = cancel(CancelOutcome::Cancelled).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["status"], json!("cancelled"));
        for (outcome, message) in [
            (CancelOutcome::NotConfirmed, NOT_CONFIRMED),
            (CancelOutcome::Delivered, CANCEL_DELIVERED),
            (CancelOutcome::Invoiced, CANCEL_INVOICED),
        ] {
            let (status, body) = cancel(outcome).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(body["error"]["message"], json!(message));
        }
    }

    async fn to_delivery(outcome: ToDeliveryOutcome) -> (StatusCode, Value) {
        let mut repo = MockSalesOrdersRepository::new();
        repo.expect_to_delivery()
            .returning(move |_, _, _, _| Ok(outcome.clone()));
        let mut state = app_state();
        with_orders(&mut state, repo);
        let mut notes = MockDeliveryNotesRepository::new();
        notes
            .expect_get_full()
            .returning(|_| Ok(test_delivery_note("draft")));
        let notes = Arc::new(notes);
        crate::test_repos::set_delivery_notes(notes.clone());
        call(
            state,
            "/api/sales_orders/to_delivery",
            json!({"id": Uuid::now_v7()}),
        )
        .await
    }

    #[tokio::test]
    async fn test_to_delivery() {
        let (status, body) = to_delivery(ToDeliveryOutcome::Created(Uuid::now_v7())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["status"], json!("draft"));
        let (status, body) = to_delivery(ToDeliveryOutcome::NothingToDeliver).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(NOTHING_TO_DELIVER));
        let (_, body) = to_delivery(ToDeliveryOutcome::NotConfirmed).await;
        assert_eq!(body["error"]["message"], json!(NOT_CONFIRMED));
    }

    async fn to_invoice(outcome: ToInvoiceOutcome) -> (StatusCode, Value) {
        let mut repo = MockSalesOrdersRepository::new();
        repo.expect_get_full()
            .returning(|_| Ok(test_order("confirmed")));
        // The customer pays in 10 days: the due date follows.
        repo.expect_to_invoice()
            .withf(|_, date, due, _| *due == date.checked_add_days(chrono::Days::new(10)).unwrap())
            .returning(move |_, _, _, _| Ok(outcome.clone()));
        let mut state = app_state();
        with_orders(&mut state, repo);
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
        let mut invoices = MockInvoicesRepository::new();
        invoices
            .expect_get_full()
            .returning(|_| Ok(test_invoice("invoice", "draft")));
        let invoices = Arc::new(invoices);
        state
            .expect_invoices_repo()
            .returning(move |_| Ok(invoices.clone()));
        call(
            state,
            "/api/sales_orders/to_invoice",
            json!({"id": Uuid::now_v7()}),
        )
        .await
    }

    #[tokio::test]
    async fn test_to_invoice() {
        let (status, body) = to_invoice(ToInvoiceOutcome::Created(Uuid::now_v7())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["status"], json!("draft"));
        let (status, body) = to_invoice(ToInvoiceOutcome::NothingToInvoice).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(NOTHING_TO_INVOICE));
    }

    async fn confirm_quote(outcome: ConfirmQuoteOutcome) -> (StatusCode, Value) {
        let mut repo = MockSalesOrdersRepository::new();
        repo.expect_confirm_quote()
            .returning(move |_, _, _| Ok(outcome.clone()));
        repo.expect_get_full()
            .returning(|_| Ok(test_order("confirmed")));
        let mut state = app_state();
        with_orders(&mut state, repo);
        let app = Router::new().nest("/api", crate::sales_orders::routes::routes(Arc::new(state)));
        let response = app
            .oneshot(
                Request::builder()
                    .header(
                        "Authorization",
                        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
                    )
                    .header("Content-Type", "application/json")
                    .method("POST")
                    .uri("/api/quotes/confirm")
                    .body(Body::from(json!({"id": Uuid::now_v7()}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_confirm_quote() {
        let (status, body) = confirm_quote(ConfirmQuoteOutcome::Created(Uuid::now_v7())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["display_number"], json!("B2027/00001"));
        let (status, body) = confirm_quote(ConfirmQuoteOutcome::AlreadyOrdered).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(ALREADY_ORDERED));
    }
}
