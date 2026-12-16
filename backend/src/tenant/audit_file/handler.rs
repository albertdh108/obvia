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
use crate::tenant::audit_file::service::{AuditFileService, XafQuery};
use axum::extract::{Query, State};
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/audit_file/xaf", tag = "Accounting",
    summary = "XML Auditfile Financieel (XAF 4.0) of a fiscal year or a period of it",
    params(XafQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "XAF 4.0 audit file", body = String, content_type = "application/xml", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Only the owner or the accountant of the company"),
        (status = 422, description = "Invalid fiscal year or period, or not part of the country pack")
    )
)]
#[instrument(name = "obvia::tenant::audit_file::handler::xaf", skip(app_state))]
pub async fn xaf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<XafQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.xaf(&query).await, app_state.clone()).await?;
    crate::tenant::annual_accounts::handler::download_response(file)
}

#[cfg(test)]
mod tests {
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::audit_file::repository::{MockAuditFileRepository, XafOutcome};
    use crate::tenant::audit_file::service::{OWNER_OR_ACCOUNTANT, PERIOD_OUTSIDE};
    use crate::tenant::audit_file::xaf::tests::sample;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::sync::Arc;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn app(repo: MockAuditFileRepository, country: &str, role: &str) -> Router {
        let mut state = MockAppState::new();
        crate::countries::repository::tests::with_country(&mut state, Some(country));
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let mut tenants = crate::manager::tenants::repository::MockTenantsRepository::new();
        let role = role.to_string();
        tenants
            .expect_user_role()
            .returning(move |_, _| Ok(Some(role.clone())));
        let tenants: Arc<dyn crate::manager::tenants::repository::TenantsRepository + Send + Sync> =
            Arc::new(tenants);
        state
            .expect_tenants_repo()
            .returning(move || tenants.clone());
        let repo = Arc::new(repo);
        state
            .expect_audit_file_repo()
            .returning(move |_| Ok(repo.clone()));
        Router::new().nest("/api", super::super::routes::routes(Arc::new(state)))
    }

    fn get(query: &str) -> Request<Body> {
        Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
            )
            .uri(format!("/api/audit_file/xaf?{query}"))
            .body(Body::empty())
            .unwrap()
    }

    fn year() -> String {
        format!("fiscal_year_id={}", Uuid::now_v7())
    }

    #[tokio::test]
    async fn xaf_downloads_for_the_owner_and_the_accountant() {
        crate::countries::WITH_UNFINISHED
            .scope(true, async {
                for role in ["owner", "accountant"] {
                    let mut repo = MockAuditFileRepository::new();
                    repo.expect_audit_file()
                        .withf(|r| {
                            r.country == "NL"
                                && r.currency == "EUR"
                                && r.rgs_version.as_deref() == Some("3.9")
                                && r.from.is_none()
                        })
                        .returning(|_| Ok(XafOutcome::File(Box::new(sample()))));
                    let response = app(repo, "NL", role).oneshot(get(&year())).await.unwrap();
                    assert_eq!(response.status(), StatusCode::OK);
                    assert_eq!(response.headers()["content-type"], "application/xml");
                    assert!(
                        response.headers()["content-disposition"]
                            .to_str()
                            .unwrap()
                            .contains("auditfile-2027.xaf")
                    );
                    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                        .await
                        .unwrap();
                    assert!(
                        String::from_utf8(body.to_vec())
                            .unwrap()
                            .contains("<auditfile")
                    );
                }
            })
            .await;
    }

    #[tokio::test]
    async fn xaf_is_refused_to_a_member() {
        crate::countries::WITH_UNFINISHED
            .scope(true, async {
                let mut repo = MockAuditFileRepository::new();
                repo.expect_audit_file().never();
                let response = app(repo, "NL", "member")
                    .oneshot(get(&year()))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
                assert_eq!(
                    extract_json_response(response).await["error"]["message"],
                    json!(OWNER_OR_ACCOUNTANT)
                );
            })
            .await;
    }

    #[tokio::test]
    async fn xaf_is_only_in_the_dutch_pack() {
        let mut repo = MockAuditFileRepository::new();
        repo.expect_audit_file().never();
        let response = app(repo, "BE", "owner")
            .oneshot(get(&year()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::countries::middleware::UNAVAILABLE)
        );
    }

    #[tokio::test]
    async fn xaf_checks_the_query_and_the_period() {
        crate::countries::WITH_UNFINISHED
            .scope(true, async {
                let mut repo = MockAuditFileRepository::new();
                repo.expect_audit_file().never();
                let response = app(repo, "NL", "owner")
                    .oneshot(get("fiscal_year_id=x&period_end=2027-02-30"))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
                let fields = &extract_json_response(response).await["error"]["fields"];
                assert!(fields["fiscal_year_id"].is_string() && fields["period_end"].is_string());

                let mut repo = MockAuditFileRepository::new();
                repo.expect_audit_file()
                    .returning(|_| Ok(XafOutcome::PeriodOutside));
                let query = format!("{}&period_start=2026-12-01", year());
                let response = app(repo, "NL", "owner").oneshot(get(&query)).await.unwrap();
                assert_eq!(
                    extract_json_response(response).await["error"]["fields"]["period_start"],
                    json!(PERIOD_OUTSIDE)
                );
            })
            .await;
    }
}
