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
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::kvk_filing::service::{KvkFilingService, KvkQuery};
use crate::tenant::sales::handler::respond;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/kvk_filing/view", tag = "Accounting",
    summary = "Balance sheet for the KvK filing (micro or small), with last year and the size class",
    params(KvkQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Balance sheet", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::kvk_filing::view::KvkFilingView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid query, unknown fiscal year, or not part of the country pack")
    )
)]
#[instrument(name = "obvia::tenant::kvk_filing::handler::view", skip(app_state))]
pub async fn view<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<KvkQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.view(&query).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/kvk_filing/pdf", tag = "Accounting",
    summary = "Balance sheet for the KvK filing as a PDF to type into the KvK portal",
    params(KvkQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid query, unknown fiscal year, or not part of the country pack")
    )
)]
#[instrument(name = "obvia::tenant::kvk_filing::handler::pdf", skip(app_state))]
pub async fn pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<KvkQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.pdf(&query).await, app_state.clone()).await?;
    crate::tenant::annual_accounts::handler::download_response(file)
}

#[cfg(test)]
mod tests {
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::kvk_filing::repository::MockKvkFilingRepository;
    use crate::tenant::kvk_filing::view::tests::books;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::sync::Arc;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn app(repo: MockKvkFilingRepository, country: &str) -> Router {
        let mut state = MockAppState::new();
        crate::countries::repository::tests::with_country(&mut state, Some(country));
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let repo = Arc::new(repo);
        state
            .expect_kvk_filing_repo()
            .returning(move |_| Ok(repo.clone()));
        Router::new().nest("/api", super::super::routes::routes(Arc::new(state)))
    }

    fn get(query: &str) -> Request<Body> {
        Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
            )
            .uri(format!("/api/kvk_filing/view?{query}"))
            .body(Body::empty())
            .unwrap()
    }

    #[tokio::test]
    async fn view_shows_the_balance_sheet_and_the_class() {
        crate::countries::WITH_UNFINISHED
            .scope(true, async {
                let mut repo = MockKvkFilingRepository::new();
                repo.expect_books().returning(|_| Ok(Some(books())));
                let query = format!("fiscal_year_id={}&employees=2", Uuid::now_v7());
                let response = app(repo, "NL").oneshot(get(&query)).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let body = extract_json_response(response).await;
                let data = &body["data"];
                assert_eq!(data["model"], "micro");
                assert_eq!(data["size"]["class"], "micro");
                assert_eq!(data["size"]["reason"], "two_years");
                assert_eq!(data["size"]["years"][0]["employees"], 2);
                assert_eq!(data["size"]["years"][0]["micro_limits"]["assets"], "450000");
                assert_eq!(data["balanced"], true);
                assert_eq!(data["lines"][0]["official"], "Vlottende activa");
            })
            .await;
    }

    #[tokio::test]
    async fn view_checks_the_query_and_the_year() {
        crate::countries::WITH_UNFINISHED
            .scope(true, async {
                let mut repo = MockKvkFilingRepository::new();
                repo.expect_books().never();
                let response = app(repo, "NL")
                    .oneshot(get("fiscal_year_id=x&model=big"))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
                let fields = &extract_json_response(response).await["error"]["fields"];
                assert!(fields["fiscal_year_id"].is_string() && fields["model"].is_string());
                let mut repo = MockKvkFilingRepository::new();
                repo.expect_books().returning(|_| Ok(None));
                let query = format!("fiscal_year_id={}", Uuid::now_v7());
                let response = app(repo, "NL").oneshot(get(&query)).await.unwrap();
                assert_eq!(
                    extract_json_response(response).await["error"]["fields"]["fiscal_year_id"],
                    json!(crate::tenant::annual_accounts::service::YEAR_NOT_FOUND)
                );
            })
            .await;
    }

    #[tokio::test]
    async fn view_is_only_in_the_dutch_pack() {
        let mut repo = MockKvkFilingRepository::new();
        repo.expect_books().never();
        let query = format!("fiscal_year_id={}", Uuid::now_v7());
        let response = app(repo, "BE").oneshot(get(&query)).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::countries::middleware::UNAVAILABLE)
        );
    }
}
