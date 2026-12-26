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

//! Running an approved request: the stored body, sent in process to its
//! route under `/api/v1`, as the integration with its key's rights at this
//! moment (the scopes of the key and the roles of the integration now, not
//! when it asked, and never the approver's). The route's module gate,
//! permission layer and handler decide as for any request of the key: an
//! integration that lost the right gets the route's 403, stored as the
//! outcome.

use crate::gate::Executing;
use crate::repository::Approved;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Extensions, header};
use chrono::Utc;
use obvia::common::AppStateInterface;
use obvia::integrations::Channel;
use obvia::integrations::keys::{self, KeyRow};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::{Arc, OnceLock};
use tower::ServiceExt;
use uuid::Uuid;

/// What the in-process request carries instead of a key: not an API key
/// (the key layer leaves it alone), and `require_auth` takes the claims
/// put in the request.
const IN_PROCESS: &str = "Bearer obvia-approval-in-process";

/// The largest answer of the operation that is stored.
pub const MAX_RESULT: usize = 256 * 1024;

pub const KEY_GONE: &str =
    "Az integráció vagy az API-kulcs már nem érvényes; a kérelem nem hajtható végre";

/// The routes of version 1 with their layers, made when first needed (the
/// application gives a function, so the routes of this crate can be part
/// of the routes it builds).
#[derive(Clone)]
pub struct Executor {
    make: Arc<dyn Fn() -> Router + Send + Sync>,
    made: Arc<OnceLock<Router>>,
}

impl Executor {
    pub fn new(make: impl Fn() -> Router + Send + Sync + 'static) -> Self {
        Executor {
            make: Arc::new(make),
            made: Arc::new(OnceLock::new()),
        }
    }

    /// The routes of `/api/v1`, under that prefix.
    fn router(&self) -> Router {
        self.made
            .get_or_init(|| Router::new().nest("/api/v1", (self.make)()))
            .clone()
    }
}

/// The key of the request, as it is now.
async fn key_now(pool: &PgPool, key: Uuid) -> sqlx::Result<Option<KeyRow>> {
    sqlx::query_as::<_, KeyRow>(
        "SELECT k.id, k.integration_id, i.name AS integration_name, k.secret_hash, k.scopes,
                k.ip_allowlist, k.expires_at, k.revoked_at, i.active AS integration_active,
                NOT EXISTS (SELECT 1 FROM company_modules m
                            WHERE m.module = $2 AND NOT m.active) AS module_active
         FROM api_keys k JOIN integrations i ON i.id = k.integration_id
         WHERE k.id = $1",
    )
    .bind(key)
    .bind(obvia::integrations::MODULE_ID)
    .fetch_optional(pool)
    .await
}

/// Whether the key may still act: as the key layer, without the secret
/// and the address (there is no client).
pub fn still_valid(row: &KeyRow) -> bool {
    row.revoked_at.is_none()
        && row.expires_at.is_none_or(|at| at > Utc::now())
        && row.integration_active
        && row.module_active
        && obvia::modules::is_built(obvia::integrations::MODULE_ID)
}

/// Runs the approved request; the HTTP status and the JSON answer.
pub async fn run<A: AppStateInterface>(
    app: &Arc<A>,
    executor: &Executor,
    pool: &PgPool,
    tenant: Uuid,
    approved: &Approved,
    from: &Extensions,
) -> (u16, Value) {
    let row = match key_now(pool, approved.key_id).await {
        Ok(Some(row)) if still_valid(&row) => row,
        Ok(_) => {
            return (
                401,
                json!({"error": {"message": KEY_GONE, "code": "invalid_api_key"}}),
            );
        }
        Err(e) => {
            tracing::error!(%tenant, "key of an approved request not read: {e}");
            return (
                503,
                json!({"error": {"message": obvia::access::check::UNAVAILABLE}}),
            );
        }
    };
    let mut grant = keys::grant(&row);
    grant.channel = if approved.channel == "mcp" {
        Channel::Mcp
    } else {
        Channel::Api
    };
    let claims = keys::claims_for(&**app, tenant, grant);
    let request = axum::http::Request::builder()
        .method(approved.method.as_str())
        .uri(format!("/api/v1{}", approved.path))
        .header(header::AUTHORIZATION, IN_PROCESS)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(approved.body.clone()));
    let mut request = match request {
        Ok(r) => r,
        Err(e) => return (500, json!({"error": {"message": e.to_string()}})),
    };
    obvia::access::check::carry_test_checker(from, request.extensions_mut());
    request.extensions_mut().insert(claims);
    request.extensions_mut().insert(Executing(approved.id));
    let response = match executor.router().oneshot(request).await {
        Ok(r) => r,
        Err(never) => match never {},
    };
    let status = response.status().as_u16();
    let value = match axum::body::to_bytes(response.into_body(), MAX_RESULT).await {
        Err(_) => json!({"truncated": true}),
        Ok(body) if body.is_empty() => Value::Null,
        Ok(body) => text_or_json(&body),
    };
    (status, value)
}

fn text_or_json(body: &Bytes) -> Value {
    serde_json::from_slice(body).unwrap_or_else(|_| json!({"text": String::from_utf8_lossy(body)}))
}
