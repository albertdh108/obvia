/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::middleware::AuthenticatedUser;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    get, path = "/api/users/get_claims", tag = "Users",
    summary = "Get claims for the authenticated user",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Authenticated user's claims", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::manager::auth::dto::claims::Claims>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::manager::users::handler::get_claims", skip(app_state))]
pub async fn get_claims<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(claims)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}
