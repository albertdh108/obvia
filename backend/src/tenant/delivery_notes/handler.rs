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
use crate::tenant::delivery_notes::dto::{DeliveryNoteInput, DeliveryNoteInputHelper};
use crate::tenant::delivery_notes::service::DeliveryNotesService;
use crate::tenant::sales::document::{IdInput, VersionInput};
use crate::tenant::sales::handler::{pdf_response, respond};
use crate::tenant::sales::query::{DeliveryNoteFilterBy, DeliveryNoteOrderBy};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

pub const DELIVERY_DELETED: &str = "A szállítólevél törlése sikeresen megtörtént";

#[utoipa::path(
    get, path = "/api/delivery_notes/get", tag = "Inventory",
    summary = "Get a delivery note with its lines",
    params(("uuid" = uuid::Uuid, Query, description = "Delivery note ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Delivery note", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::delivery_notes::model::DeliveryNoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Delivery note not found")
    )
)]
#[instrument(name = "obvia::tenant::delivery_notes::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        DeliveryNotesService::get_full(&service, payload.uuid).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/delivery_notes/list", tag = "Inventory",
    summary = "List delivery notes",
    description = "Filter on sales_order_id, customer_id, customer_name, warehouse_id, status (draft: ready to ship), agenda (all, open, today: planned today or late, week: planned this week or late), display_number, planned_date or delivery_date; default order: open notes by planned date, then the rest; order on planned_date, delivery_date, display_number, order_display_number, customer_name, warehouse_name, status or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of delivery notes", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::delivery_notes::model::DeliveryNoteResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::delivery_notes::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<DeliveryNoteOrderBy, DeliveryNoteFilterBy>::from_str(payload.q()),
        app_state.clone(),
    )
    .await?;
    let (meta, data) = map_handler_err(
        DeliveryNotesService::get_paged(&service, &query).await,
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
    put, path = "/api/delivery_notes/update", tag = "Inventory",
    summary = "Update a draft delivery note: warehouse, date, notes and quantities",
    description = "A quantity may be lowered to 0 (not delivered now) but not above what is still open on the order line.",
    request_body = DeliveryNoteInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::delivery_notes::model::DeliveryNoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Delivery note not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Invalid input, not a draft, or more than is open")
    )
)]
#[instrument(
    name = "obvia::tenant::delivery_notes::handler::update",
    skip(app_state)
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<DeliveryNoteInput, DeliveryNoteInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        DeliveryNotesService::update(&service, input).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/delivery_notes/delete", tag = "Inventory",
    summary = "Delete a draft delivery note",
    params(("uuid" = uuid::Uuid, Query, description = "Delivery note ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Delivery note not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::delivery_notes::handler::delete",
    skip(app_state)
)]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(
        DeliveryNotesService::delete(&service, payload.uuid).await,
        app_state.clone(),
    )
    .await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(DELIVERY_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/delivery_notes/validate", tag = "Inventory",
    summary = "Validate a draft delivery note: it gets a number and its goods leave the warehouse",
    description = "Validates the draft only if its updated_at still equals the one sent. Each line becomes a stock movement of type out; lines with 0 are dropped.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Validated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::delivery_notes::model::DeliveryNoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Delivery note not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "No warehouse, nothing to deliver, more than open, or not enough stock")
    )
)]
#[instrument(
    name = "obvia::tenant::delivery_notes::handler::validate",
    skip(app_state)
)]
pub async fn validate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        DeliveryNotesService::validate(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    crate::tenant::stock_valuation::jobs::after_movement(&app_state, &claims).await;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/delivery_notes/cancel", tag = "Inventory",
    summary = "Cancel a validated delivery note: its goods go back into the warehouse",
    description = "Refused when part of what it delivered is already invoiced (credit it first).",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Cancelled", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::delivery_notes::model::DeliveryNoteFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Delivery note not found"),
        (status = 422, description = "Not validated or already invoiced")
    )
)]
#[instrument(
    name = "obvia::tenant::delivery_notes::handler::cancel",
    skip(app_state)
)]
pub async fn cancel<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        DeliveryNotesService::cancel(&service, &payload).await,
        app_state.clone(),
    )
    .await?;
    crate::tenant::stock_valuation::jobs::after_movement(&app_state, &claims).await;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/delivery_notes/print", tag = "Inventory",
    summary = "The delivery note as PDF, in the order's language",
    params(("uuid" = uuid::Uuid, Query, description = "Delivery note ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Delivery note not found")
    )
)]
#[instrument(
    name = "obvia::tenant::delivery_notes::handler::print",
    skip(app_state)
)]
pub async fn print<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let (pdf, name) = map_handler_err(
        DeliveryNotesService::print(&service, payload.uuid).await,
        app_state,
    )
    .await?;
    pdf_response(pdf, &name)
}

#[cfg(test)]
mod tests {
    use crate::common::TEST_TIME;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::delivery_notes::model::tests::test_delivery_note;
    use crate::tenant::delivery_notes::repository::{
        CancelOutcome, MockDeliveryNotesRepository, ValidateOutcome,
    };
    use crate::tenant::delivery_notes::service::{DELIVERY_CHANGED, NO_QUANTITY, NOT_VALIDATED};
    use crate::tenant::sales::document::ONLY_DRAFT;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};
    use std::sync::Arc;
    use tower::ServiceExt;
    use uuid::Uuid;

    async fn call(
        repo: MockDeliveryNotesRepository,
        method: &str,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let mut state = MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let repo = Arc::new(repo);
        state
            .expect_delivery_notes_repo()
            .returning(move |_| Ok(repo.clone()));
        let app = Router::new().nest(
            "/api",
            crate::tenant::delivery_notes::routes::routes(Arc::new(state)),
        );
        let response = app
            .oneshot(
                Request::builder()
                    .header(
                        "Authorization",
                        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
                    )
                    .header("Content-Type", "application/json")
                    .method(method)
                    .uri(uri)
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        (status, extract_json_response(response).await)
    }

    async fn validate(outcome: ValidateOutcome) -> (StatusCode, Value) {
        let mut repo = MockDeliveryNotesRepository::new();
        repo.expect_validate()
            .returning(move |_, _, _, _| Ok(outcome.clone()));
        repo.expect_get_full()
            .returning(|_| Ok(test_delivery_note("validated")));
        call(
            repo,
            "POST",
            "/api/delivery_notes/validate",
            json!({"id": Uuid::now_v7(), "updated_at": *TEST_TIME}),
        )
        .await
    }

    #[tokio::test]
    async fn test_validate() {
        let (status, body) = validate(ValidateOutcome::Validated).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["display_number"], json!("L2027/00001"));
        let (status, body) = validate(ValidateOutcome::Changed).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["message"], json!(DELIVERY_CHANGED));
        let (_, body) = validate(ValidateOutcome::NoQuantity).await;
        assert_eq!(body["error"]["message"], json!(NO_QUANTITY));
        let (status, body) = validate(ValidateOutcome::NoWarehouse).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body["error"]["fields"]["warehouse_id"].is_string());
        // The product is named in the message.
        let (status, body) =
            validate(ValidateOutcome::NotEnoughStock("Oliefilter".to_string())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            body["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Oliefilter")
        );
    }

    #[tokio::test]
    async fn test_cancel() {
        let mut repo = MockDeliveryNotesRepository::new();
        repo.expect_cancel()
            .returning(|_, _| Ok(CancelOutcome::NotValidated));
        let (status, body) = call(
            repo,
            "POST",
            "/api/delivery_notes/cancel",
            json!({"id": Uuid::now_v7()}),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(NOT_VALIDATED));
    }

    #[tokio::test]
    async fn test_delete_refuses_a_validated_note() {
        let mut repo = MockDeliveryNotesRepository::new();
        repo.expect_get_full()
            .returning(|_| Ok(test_delivery_note("validated")));
        repo.expect_delete_draft().never();
        let (status, body) = call(
            repo,
            "DELETE",
            &format!("/api/delivery_notes/delete?uuid={}", Uuid::now_v7()),
            json!({}),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(ONLY_DRAFT));
    }
}
