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
use crate::common::dto::{SimpleMessageResponse, UuidParam};
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::sales::document::VersionInput;
use crate::tenant::sales::handler::respond;
use crate::tenant::vat_regimes::imports::dto::ImportDeclarationInput;
use crate::tenant::vat_regimes::imports::service::{IMPORT_DELETED, ImportDeclarationsService};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use serde::Deserialize;
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

/// `GET /list?purchase_invoice_id=`: only the declarations of that
/// purchase invoice; left out: all.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    #[serde(default)]
    pub purchase_invoice_id: Option<Uuid>,
}

#[utoipa::path(
    get, path = "/api/import_declarations/list", tag = "Purchases",
    summary = "List customs declarations of imports, newest first",
    params(ListQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Customs declarations", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::vat_regimes::imports::model::ImportDeclarationView>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_regimes::imports::handler::list",
    skip(app_state)
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<ListQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(
        service.list(query.purchase_invoice_id).await,
        app_state.clone(),
    )
    .await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/import_declarations/get", tag = "Purchases",
    summary = "Get a customs declaration with its linked purchase invoices",
    params(("uuid" = uuid::Uuid, Query, description = "Customs declaration ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Customs declaration", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_regimes::imports::model::ImportDeclarationView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_regimes::imports::handler::get",
    skip(app_state)
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get(payload.uuid).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/import_declarations/create", tag = "Purchases",
    summary = "Create a draft customs declaration",
    description = "Amounts as text. An empty vat_base is customs_value + duties + other_costs; deferred left out takes the setting import_vat_deferral.",
    request_body = ImportDeclarationInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_regimes::imports::model::ImportDeclarationView>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_regimes::imports::handler::create",
    skip(app_state)
)]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<ImportDeclarationInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let input = ImportDeclarationInput {
        id: None,
        ..payload
    };
    let result = map_handler_err(service.save(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/import_declarations/update", tag = "Purchases",
    summary = "Update a draft customs declaration; its links to purchase invoices are replaced",
    request_body = ImportDeclarationInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_regimes::imports::model::ImportDeclarationView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found"),
        (status = 409, description = "Changed after it was read"),
        (status = 422, description = "Invalid input or not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_regimes::imports::handler::update",
    skip(app_state)
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<ImportDeclarationInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let input = ImportDeclarationInput {
        id: Some(payload.id.unwrap_or(Uuid::nil())),
        ..payload
    };
    let result = map_handler_err(service.save(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/import_declarations/delete", tag = "Purchases",
    summary = "Delete a draft customs declaration",
    params(("uuid" = uuid::Uuid, Query, description = "Customs declaration ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_regimes::imports::handler::delete",
    skip(app_state)
)]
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
        SimpleMessageResponse::new(IMPORT_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/import_declarations/finalize", tag = "Purchases",
    summary = "Make a draft customs declaration final and post its import VAT",
    description = "In the purchase journal: debit the deductible VAT account; credit the VAT payable account (deferred, licence ET 14.000) or the payable account with the party that paid the VAT to customs. The VAT return grids come from the country pack (Belgium: 59; deferred 87, 57 and 59). A final declaration never changes.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Final", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::vat_regimes::imports::model::ImportDeclarationView>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Not found"),
        (status = 409, description = "Changed after it was read"),
        (status = 422, description = "Already final, no VAT, nobody it was paid to, incomplete settings, no open fiscal year, unusable account, closed VAT period")
    )
)]
#[instrument(
    name = "obvia::tenant::vat_regimes::imports::handler::finalize",
    skip(app_state)
)]
pub async fn finalize<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.finalize(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}
