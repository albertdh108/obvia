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

//! The routes of the currency module. Each runs one transaction on the
//! company database: committed on success, rolled back otherwise.

use crate::model::*;
use crate::repository::{self as repo, R};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use chrono::{NaiveDate, Utc};
use obvia::common::AppStateInterface;
use obvia::common::error::RepositoryError;
use obvia::common::extractors::{ClientContext, ValidJson};
use obvia::common::handler::{HandlerResult, map_handler_err};
use obvia::manager::auth::dto::claims::Claims;
use obvia::manager::auth::middleware::AuthenticatedUser;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::sales::handler::respond;
use serde::Serialize;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::sync::Arc;
use uuid::Uuid;

pub struct Ctx {
    pub pool: Arc<PgPool>,
    pub sub: Uuid,
    pub today: NaiveDate,
}

fn ctx<A: AppStateInterface>(claims: &Claims, app: &Arc<A>) -> R<Ctx> {
    let tenant = claims.active_tenant().ok_or(E::Unauthorized)?;
    let today = match claims.tz() {
        Ok(tz) => Utc::now().with_timezone(&tz).date_naive(),
        Err(_) => Utc::now().date_naive(),
    };
    Ok(Ctx {
        pool: app.get_tenant_pool(tenant)?,
        sub: claims.sub(),
        today,
    })
}

async fn fail<A: AppStateInterface>(app: Arc<A>, e: E) -> HandlerResult {
    Err(map_handler_err(Err::<(), E>(e), app).await.unwrap_err())
}

async fn finish<A: AppStateInterface, T: Serialize + Send + Sync>(
    app: Arc<A>,
    tx: Transaction<'static, Postgres>,
    result: R<T>,
) -> HandlerResult {
    match result {
        Ok(data) => {
            if let Err(e) = tx.commit().await {
                return fail(app, E::Repository(e.into())).await;
            }
            respond(app, StatusCode::OK, data).await
        }
        Err(e) => {
            drop(tx);
            fail(app, e).await
        }
    }
}

fn conn<'a>(tx: &'a mut Transaction<'static, Postgres>) -> &'a mut PgConnection {
    tx
}

macro_rules! run {
    ($app:expr, $claims:expr, |$tx:ident, $c:ident| $body:expr) => {{
        let $c = match ctx(&$claims, &$app) {
            Ok(c) => c,
            Err(e) => return fail($app, e).await,
        };
        let mut $tx = match $c.pool.begin().await {
            Ok(tx) => tx,
            Err(e) => return fail($app, E::Repository(RepositoryError::from(e))).await,
        };
        let result = $body;
        finish($app, $tx, result).await
    }};
}

#[utoipa::path(
    get, path = "/api/currencies/list", tag = "Currencies",
    summary = "The currencies of ISO 4217: the company currency, the active ones, their last rate",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<crate::model::Currency>>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::currencies(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/currencies/activate", tag = "Currencies",
    summary = "Switch a currency on for documents (Odoo: activate a currency)",
    request_body = CodeInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<crate::model::Currency>>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn activate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<CodeInput>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        repo::activate(conn(&mut tx), &input.currency_code, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/currencies/deactivate", tag = "Currencies",
    summary = "Switch a currency off for new documents; documents and rates stay",
    request_body = CodeInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<crate::model::Currency>>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn deactivate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<CodeInput>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::deactivate(conn(&mut tx), &input.currency_code).await
    })
}

#[utoipa::path(
    get, path = "/api/currencies/rates", tag = "Currencies",
    summary = "The rate table, newest first",
    params(RatesQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<crate::model::Rate>>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn rates<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<RatesQuery>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::rates(conn(&mut tx), &q).await
    })
}

#[utoipa::path(
    post, path = "/api/currencies/rates", tag = "Currencies",
    summary = "Save the rate of a currency on a day (replaces an ECB rate of that day)",
    request_body = RateInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::Rate>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_rate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<RateInput>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        repo::save_rate(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/currencies/rates/delete", tag = "Currencies",
    summary = "Delete a rate; documents keep the rate they have",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_rate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        repo::delete_rate(conn(&mut tx), input.id, c.sub)
            .await
            .map(|()| obvia::common::dto::EmptyType {})
    })
}

#[utoipa::path(
    get, path = "/api/currencies/rate", tag = "Currencies",
    summary = "The rate a document of that day gets: the last one on or before it, with its date",
    params(RateOnQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::RateOn>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn rate_on<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<RateOnQuery>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        repo::rate_for_document(conn(&mut tx), &q, c.today).await
    })
}

#[utoipa::path(
    post, path = "/api/currencies/fetch", tag = "Currencies",
    summary = "Fetch the reference rates of the ECB of the last 90 days now",
    request_body = obvia::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::FetchResult>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn fetch<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    // No transaction around the download: the fetch stores in its own.
    let c = match ctx(&claims, &app_state) {
        Ok(c) => c,
        Err(e) => return fail(app_state, e).await,
    };
    match crate::jobs::fetch_now(&c.pool, crate::ecb::LAST_90_DAYS_URL).await {
        Ok(result) => respond(app_state, StatusCode::OK, result).await,
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/currencies/settings", tag = "Currencies",
    summary = "The currency settings: rate source, automatic fetch, exchange gain and loss accounts",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::Settings>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::settings(conn(&mut tx)).await
    })
}

#[utoipa::path(
    put, path = "/api/currencies/settings", tag = "Currencies",
    summary = "Save the currency settings",
    request_body = SettingsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::Settings>), (status = 401, description = "Authentication required"), (status = 404, description = "The module is not active"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SettingsInput>,
) -> HandlerResult {
    run!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::save_settings(conn(&mut tx), &input).await
    })
}
