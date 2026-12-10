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
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::sales::handler::respond;
use crate::tenant::year_end::dto::{CloseInput, SimulateInput, YearQuery};
use crate::tenant::year_end::service::YearEndService;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/year_end/preview", tag = "Accounting",
    summary = "Checks, result and allocation accounts before closing a fiscal year",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Preview", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::year_end::model::Preview>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found")
    )
)]
#[instrument(name = "obvia::tenant::year_end::handler::preview", skip(app_state))]
pub async fn preview<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<YearQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.preview(&payload.fiscal_year_id).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/year_end/simulate", tag = "Accounting",
    summary = "The allocation and opening entries an allocation would book",
    request_body = SimulateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Simulation", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::year_end::model::Simulation>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found")
    )
)]
#[instrument(name = "obvia::tenant::year_end::handler::simulate", skip(app_state))]
pub async fn simulate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<SimulateInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.simulate(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/year_end/close", tag = "Accounting",
    summary = "Book the allocation, close the fiscal year and open the next one",
    request_body = CloseInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Closed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::year_end::model::CloseResult>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "Changed in the meantime"),
        (status = 422, description = "Cannot be closed (message says why)")
    )
)]
#[instrument(name = "obvia::tenant::year_end::handler::close", skip(app_state))]
pub async fn close<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<CloseInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.close(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}
