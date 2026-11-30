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
use crate::common::dto::{EmptyType, SimpleMessageResponse, SuccessResponseBuilder, UuidParam};
use crate::common::extractors::{ClientContext, UserInput, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::fiscal_years::dto::user_input::{
    FiscalYearUserInput, FiscalYearUserInputHelper, IdInput,
};
use crate::tenant::fiscal_years::service::FiscalYearsService;
use crate::tenant::fiscal_years::types::fiscal_year::{FiscalYearFilterBy, FiscalYearOrderBy};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Serialize;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

async fn respond<A: AppStateInterface, D: Serialize + Send + Sync>(
    app_state: Arc<A>,
    status: StatusCode,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(status)
            .data(data)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    get, path = "/api/fiscal_years/get", tag = "Accounting",
    summary = "Get a fiscal year",
    params(("uuid" = uuid::Uuid, Query, description = "Fiscal year ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYearResolved>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.get_resolved(payload.uuid).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/fiscal_years/list", tag = "Accounting",
    summary = "List fiscal years",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of fiscal years", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::fiscal_years::model::FiscalYearResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<FiscalYearOrderBy, FiscalYearFilterBy>::from_str(payload.q()),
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
    post, path = "/api/fiscal_years/create", tag = "Accounting",
    summary = "Create a fiscal year",
    request_body = FiscalYearUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Fiscal year created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYear>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "A fiscal year with this name exists"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<FiscalYearUserInput, FiscalYearUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.insert(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/fiscal_years/update", tag = "Accounting",
    summary = "Update an open fiscal year",
    request_body = FiscalYearUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYear>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 409, description = "A fiscal year with this name exists"),
        (status = 422, description = "Invalid input, closed year or dates of a year with entries")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<FiscalYearUserInput, FiscalYearUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/fiscal_years/delete", tag = "Accounting",
    summary = "Delete an open fiscal year without entries",
    params(("uuid" = uuid::Uuid, Query, description = "Fiscal year ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 422, description = "The fiscal year is closed or has entries")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::delete", skip(app_state))]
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
        SimpleMessageResponse::new("Az üzleti év törlése sikeresen megtörtént"),
    )
    .await
}

#[utoipa::path(
    get, path = "/api/fiscal_years/select_list", tag = "Accounting",
    summary = "Get fiscal year select-list items",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Select-list items", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::common::model::SelectOption>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::fiscal_years::handler::select_list",
    skip(app_state)
)]
pub async fn select_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get_select_list_items().await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/fiscal_years/close", tag = "Accounting",
    summary = "Close a fiscal year for good",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Fiscal year closed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::fiscal_years::model::FiscalYear>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 422, description = "Already closed or drafts left")
    )
)]
#[instrument(name = "obvia::tenant::fiscal_years::handler::close", skip(app_state))]
pub async fn close<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<IdInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.close(payload.id).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::fiscal_years::model::tests::test_fiscal_year;
    use crate::tenant::fiscal_years::repository::MockFiscalYearsRepository;
    use crate::tenant::fiscal_years::service::{HAS_DRAFTS, OVERLAP};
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

    fn app(repo: MockFiscalYearsRepository) -> Router {
        let mut state = app_state();
        let repo = Arc::new(repo);
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(repo.clone()));
        Router::new().nest(
            "/api",
            crate::tenant::fiscal_years::routes::routes(Arc::new(state)),
        )
    }

    fn body(start: &str, end: &str) -> serde_json::Value {
        json!({"name": "2027", "start_date": start, "end_date": end})
    }

    #[tokio::test]
    async fn test_create_fiscal_year() {
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let mut repo = MockFiscalYearsRepository::new();
        repo.expect_overlaps().returning(|_, _, _| Ok(false));
        let returned = year.clone();
        repo.expect_insert()
            .times(1)
            .returning(move |_, _| Ok(returned.clone()));
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/fiscal_years/create",
                body("2027-01-01", "2027-12-31"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(
            extract_json_response(response).await,
            json!({"meta": null, "data": year})
        );
    }

    #[tokio::test]
    async fn test_overlapping_fiscal_year() {
        let mut repo = MockFiscalYearsRepository::new();
        repo.expect_overlaps().returning(|_, _, _| Ok(true));
        repo.expect_insert().never();
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/fiscal_years/create",
                body("2027-06-01", "2028-05-31"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["start_date"],
            json!(OVERLAP)
        );
    }

    #[tokio::test]
    async fn test_fiscal_year_too_long() {
        let mut repo = MockFiscalYearsRepository::new();
        repo.expect_insert().never();
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/fiscal_years/create",
                body("2027-01-01", "2029-01-01"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_close_with_drafts() {
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let id = year.id;
        let mut repo = MockFiscalYearsRepository::new();
        repo.expect_get_by_id().returning(move |_| Ok(year.clone()));
        repo.expect_has_drafts().returning(|_| Ok(true));
        repo.expect_close().never();
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/fiscal_years/close",
                json!({"id": id}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(HAS_DRAFTS)
        );
    }

    /// The name is part of every posted entry's number: it can change only
    /// while the year has no posted entries.
    #[tokio::test]
    async fn test_name_of_a_year_with_posted_entries_is_fixed() {
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let id = year.id;
        let update = json!({
            "id": id, "name": "FY2027", "start_date": "2027-01-01", "end_date": "2027-12-31"
        });

        let mut repo = MockFiscalYearsRepository::new();
        let current = year.clone();
        repo.expect_get_by_id()
            .returning(move |_| Ok(current.clone()));
        repo.expect_has_posted_entries()
            .withf(move |checked| *checked == id)
            .returning(|_| Ok(true));
        repo.expect_update().never();
        let response = app(repo)
            .oneshot(request("PUT", "/api/fiscal_years/update", update.clone()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::tenant::fiscal_years::service::NAME_FIXED)
        );

        let mut repo = MockFiscalYearsRepository::new();
        let current = year.clone();
        repo.expect_get_by_id()
            .returning(move |_| Ok(current.clone()));
        repo.expect_has_posted_entries().returning(|_| Ok(false));
        let mut renamed = year.clone();
        renamed.name = "FY2027".to_string();
        let returned = renamed.clone();
        repo.expect_update()
            .times(1)
            .returning(move |_| Ok(returned.clone()));
        let response = app(repo)
            .oneshot(request("PUT", "/api/fiscal_years/update", update))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
