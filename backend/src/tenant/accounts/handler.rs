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
use crate::tenant::accounts::dto::user_input::{
    AccountUserInput, AccountUserInputHelper, LoadTemplateInput,
};
use crate::tenant::accounts::service::AccountsService;
use crate::tenant::accounts::types::account::{AccountFilterBy, AccountOrderBy};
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
    get, path = "/api/accounts/get", tag = "Accounting",
    summary = "Get an account of the chart of accounts",
    params(("uuid" = uuid::Uuid, Query, description = "Account ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Account", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::accounts::model::AccountResolved>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Account not found")
    )
)]
#[instrument(name = "obvia::tenant::accounts::handler::get", skip(app_state))]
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
    get, path = "/api/accounts/list", tag = "Accounting",
    summary = "List the chart of accounts",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of accounts", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::accounts::model::AccountResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::tenant::accounts::handler::list", skip(app_state))]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<AccountOrderBy, AccountFilterBy>::from_str(payload.q()),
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
    post, path = "/api/accounts/create", tag = "Accounting",
    summary = "Create an account",
    request_body = AccountUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Account created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::accounts::model::Account>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "An account with this code exists"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::accounts::handler::create", skip(app_state))]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<AccountUserInput, AccountUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.insert(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/accounts/update", tag = "Accounting",
    summary = "Update an account",
    request_body = AccountUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Account updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::accounts::model::Account>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Account not found"),
        (status = 409, description = "An account with this code exists"),
        (status = 422, description = "Invalid input or the code of a used account")
    )
)]
#[instrument(name = "obvia::tenant::accounts::handler::update", skip(app_state))]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<AccountUserInput, AccountUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/accounts/delete", tag = "Accounting",
    summary = "Delete an account that was never used",
    params(("uuid" = uuid::Uuid, Query, description = "Account ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Account deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Account not found"),
        (status = 422, description = "The account is used")
    )
)]
#[instrument(name = "obvia::tenant::accounts::handler::delete", skip(app_state))]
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
        SimpleMessageResponse::new("A főkönyvi számla törlése sikeresen megtörtént"),
    )
    .await
}

#[utoipa::path(
    get, path = "/api/accounts/select_list", tag = "Accounting",
    summary = "Get the active accounts that allow posting",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Select-list items", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::common::model::SelectOption>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::accounts::handler::select_list",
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
    post, path = "/api/accounts/load_template", tag = "Accounting",
    summary = "Add the accounts of a chart of accounts template that do not exist yet",
    request_body = LoadTemplateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Number of accounts added", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::accounts::model::LoadTemplateResult>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Unknown template")
    )
)]
#[instrument(
    name = "obvia::tenant::accounts::handler::load_template",
    skip(app_state)
)]
pub async fn load_template<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<LoadTemplateInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.load_template(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::accounts::model::tests::test_account;
    use crate::tenant::accounts::repository::MockAccountsRepository;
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

    fn app(repo: MockAccountsRepository) -> Router {
        app_in(repo, Some("BE"))
    }

    /// The routes for a company in `country`.
    fn app_in(repo: MockAccountsRepository, country: Option<&str>) -> Router {
        let mut state = app_state();
        crate::countries::repository::tests::with_country(&mut state, country);
        let repo = Arc::new(repo);
        state
            .expect_accounts_repo()
            .returning(move |_| Ok(repo.clone()));
        Router::new().nest(
            "/api",
            crate::tenant::accounts::routes::routes(Arc::new(state)),
        )
    }

    #[tokio::test]
    async fn test_create_account() {
        let account = test_account("400000");
        let mut repo = MockAccountsRepository::new();
        let returned = account.clone();
        repo.expect_insert()
            .withf(|input, _| input.code.as_str().unwrap() == "400000")
            .times(1)
            .returning(move |_, _| Ok(returned.clone()));
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/accounts/create",
                json!({"code": "400000", "name": "Customers"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(
            extract_json_response(response).await,
            json!({"meta": null, "data": account})
        );
    }

    #[tokio::test]
    async fn test_create_invalid_account() {
        let mut repo = MockAccountsRepository::new();
        repo.expect_insert().never();
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/accounts/create",
                json!({"code": "40A", "name": "Customers"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["code"],
            json!(crate::tenant::accounts::types::account::AccountCode::VALIDATION_ERROR)
        );
    }

    #[tokio::test]
    async fn test_used_account_cannot_be_deleted() {
        let mut repo = MockAccountsRepository::new();
        repo.expect_is_used().returning(|_| Ok(true));
        repo.expect_delete_by_id().never();
        let response = app(repo)
            .oneshot(request(
                "DELETE",
                &format!("/api/accounts/delete?uuid={}", Uuid::now_v7()),
                json!(null),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_load_template() {
        let mut repo = MockAccountsRepository::new();
        repo.expect_insert_missing()
            .times(1)
            .returning(|accounts, _| Ok(accounts.len() as u64));
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/accounts/load_template",
                json!({"template": "be_mar"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(extract_json_response(response).await["data"]["added"].is_number());
    }

    #[tokio::test]
    async fn test_unknown_template() {
        let mut repo = MockAccountsRepository::new();
        repo.expect_insert_missing().never();
        let response = app(repo)
            .oneshot(request(
                "POST",
                "/api/accounts/load_template",
                json!({"template": "xx"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_template_of_another_country() {
        // The Belgian chart for a Hungarian company: refused; for a company
        // whose country is unknown: loaded, as before the packs.
        let mut repo = MockAccountsRepository::new();
        repo.expect_insert_missing().never();
        let response = app_in(repo, Some("HU"))
            .oneshot(request(
                "POST",
                "/api/accounts/load_template",
                json!({"template": "be_mar"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            crate::countries::middleware::UNAVAILABLE
        );
        let mut repo = MockAccountsRepository::new();
        repo.expect_insert_missing()
            .times(1)
            .returning(|accounts, _| Ok(accounts.len() as u64));
        let response = app_in(repo, None)
            .oneshot(request(
                "POST",
                "/api/accounts/load_template",
                json!({"template": "be_mar"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
