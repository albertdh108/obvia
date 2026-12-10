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
use crate::common::dto::{EmptyType, SuccessResponseBuilder};
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::common::types::IsoDate;
use crate::common::value_object::ValueObjectOptional;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_reports::service::AccountingReportsService;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tracing::{Level, instrument};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct TrialBalanceQuery {
    pub fiscal_year_id: Uuid,
    #[serde(default)]
    pub date_to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GeneralLedgerQuery {
    pub account_id: Uuid,
    pub fiscal_year_id: Uuid,
}

#[utoipa::path(
    get, path = "/api/accounting_reports/trial_balance", tag = "Accounting",
    summary = "Trial balance of a fiscal year from posted entries",
    params(
        ("fiscal_year_id" = uuid::Uuid, Query, description = "Fiscal year ID"),
        ("date_to" = Option<String>, Query, description = "Last date included, YYYY-MM-DD")
    ),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Trial balance", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::accounting_reports::model::TrialBalance>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Fiscal year not found"),
        (status = 422, description = "Invalid date")
    )
)]
#[instrument(
    name = "obvia::tenant::accounting_reports::handler::trial_balance",
    skip(app_state)
)]
pub async fn trial_balance<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<TrialBalanceQuery>,
) -> HandlerResult {
    let date_to = map_handler_err(
        query
            .date_to
            .unwrap_or_default()
            .parse::<ValueObjectOptional<IsoDate>>()
            .map(|date| date.as_date_naive().copied())
            .map_err(|e| {
                AppError::new(
                    Level::DEBUG,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    AppErrorVisibility::UserFacing,
                    json!({
                        "message": "Kérjük ellenőrizze a hibás mezőket!",
                        "fields": {"date_to": e.to_string()}
                    }),
                )
            }),
        app_state.clone(),
    )
    .await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.trial_balance(query.fiscal_year_id, date_to).await,
        app_state.clone(),
    )
    .await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(result)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    get, path = "/api/accounting_reports/general_ledger", tag = "Accounting",
    summary = "General ledger card of an account in a fiscal year",
    params(
        ("account_id" = uuid::Uuid, Query, description = "Account ID"),
        ("fiscal_year_id" = uuid::Uuid, Query, description = "Fiscal year ID")
    ),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "General ledger card", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::accounting_reports::model::GeneralLedger>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Account or fiscal year not found")
    )
)]
#[instrument(
    name = "obvia::tenant::accounting_reports::handler::general_ledger",
    skip(app_state)
)]
pub async fn general_ledger<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<GeneralLedgerQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service
            .general_ledger(query.account_id, query.fiscal_year_id)
            .await,
        app_state.clone(),
    )
    .await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(result)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::accounting_reports::model::TrialBalanceRow;
    use crate::tenant::accounting_reports::repository::MockAccountingReportsRepository;
    use crate::tenant::fiscal_years::model::tests::test_fiscal_year;
    use crate::tenant::fiscal_years::repository::MockFiscalYearsRepository;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use tower::ServiceExt;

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

    #[tokio::test]
    async fn test_trial_balance() {
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let year_id = year.id;
        let mut years = MockFiscalYearsRepository::new();
        years
            .expect_get_by_id()
            .returning(move |_| Ok(year.clone()));
        let mut reports = MockAccountingReportsRepository::new();
        reports
            .expect_trial_balance()
            .withf(move |id, date_to| *id == year_id && date_to.is_some())
            .returning(|_, _| {
                Ok(vec![TrialBalanceRow {
                    account_id: Uuid::now_v7(),
                    account_code: "400000".to_string(),
                    account_name: "Customers".to_string(),
                    debit: BigDecimal::from(121),
                    credit: BigDecimal::from(0),
                    balance_debit: BigDecimal::from(121),
                    balance_credit: BigDecimal::from(0),
                    opening_debit: BigDecimal::from(0),
                    opening_credit: BigDecimal::from(0),
                }])
            });
        reports.expect_provisional_opening().returning(|_| Ok(None));
        let mut state = app_state();
        let (years, reports) = (Arc::new(years), Arc::new(reports));
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(years.clone()));
        state
            .expect_accounting_reports_repo()
            .returning(move |_| Ok(reports.clone()));
        let app = Router::new().nest(
            "/api",
            crate::tenant::accounting_reports::routes::routes(Arc::new(state)),
        );
        let response = app
            .oneshot(request(
                "GET",
                &format!(
                    "/api/accounting_reports/trial_balance?fiscal_year_id={year_id}&date_to=2027-06-30"
                ),
                json!(null),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = extract_json_response(response).await;
        assert_eq!(body["data"]["rows"][0]["debit"], json!("121.00"));
        assert_eq!(body["data"]["rows"][0]["credit"], json!("0.00"));
        assert_eq!(body["data"]["total_debit"], json!("121.00"));
        assert_eq!(body["data"]["date_to"], json!("2027-06-30"));
    }

    #[tokio::test]
    async fn test_trial_balance_with_a_bad_date() {
        let app = Router::new().nest(
            "/api",
            crate::tenant::accounting_reports::routes::routes(Arc::new(app_state())),
        );
        let response = app
            .oneshot(request(
                "GET",
                &format!(
                    "/api/accounting_reports/trial_balance?fiscal_year_id={}&date_to=30/06/2027",
                    Uuid::now_v7()
                ),
                json!(null),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}
