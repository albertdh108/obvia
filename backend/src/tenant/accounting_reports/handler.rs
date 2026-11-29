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
