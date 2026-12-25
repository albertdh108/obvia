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

//! Idempotency keys (`docs/integrations.md`, "Idempotency"): a client that
//! retries a `POST` or `PUT` after a timeout sends the same
//! `Idempotency-Key` header, and the server does the work once.
//!
//! Per company, principal (the user or integration of the request) and
//! key, the table `idempotency_keys` holds the SHA-256 of the request
//! (method, path, body) and, once done, the response:
//!
//! | Request | Answer |
//! |---|---|
//! | new key | runs; the response is stored |
//! | same key and request, done | the stored response, header `Idempotent-Replayed: true` |
//! | same key, another request | 422 `idempotency_key_reused` |
//! | same key, the first still running | 409 `idempotency_in_progress` |
//! | same key, the first never finished (server stopped) | 409 `idempotency_outcome_unknown` until it expires |
//!
//! Only the operations of version 1 (`/api/v1`, ADR 0018) are covered, so
//! no one-time secret (a new API key, a webhook secret, recovery codes) is
//! ever stored. The request runs in a task of its own, so a client that
//! disconnects does not leave the key pending after the work committed. A
//! replay goes through authentication, the module gate and the route's
//! permission before the stored response is served ([`Replay`]).
//!
//! A response that says nothing about the work (5xx, 401, 403, 404, 408,
//! 409, 429) or is larger than [`MAX_STORED`] is not kept: the key is
//! free again. A key left pending for [`STALE_AFTER`] is never run again:
//! its outcome is unknown. Rows expire after
//! `[integrations] idempotency_ttl_hours`.
//!
//! Requests without a principal (no valid token, no company) pass
//! unchanged: the route itself refuses them.

use crate::common::AppStateInterface;
use crate::manager::auth::dto::claims::Claims;
use axum::body::HttpBody;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use uuid::Uuid;

/// The request header.
pub const HEADER: &str = "idempotency-key";
/// The header of a replayed response.
pub const REPLAYED: &str = "idempotent-replayed";
/// The largest request body read.
pub const MAX_BODY: usize = 16 * 1024 * 1024;
/// The largest response kept for a replay.
pub const MAX_STORED: usize = 1024 * 1024;
/// The largest response read to decide whether it can be stored.
pub const MAX_BUFFERED: usize = 16 * 1024 * 1024;
/// After this long, a key whose request never finished answers
/// [`UNKNOWN`] until it expires; it is never run again.
pub const STALE_AFTER: Duration = Duration::from_secs(600);

pub const INVALID: &str = "Érvénytelen Idempotency-Key fejléc";
pub const IN_PROGRESS: &str =
    "Egy kérés ugyanezzel az Idempotency-Key kulccsal még folyamatban van";
pub const REUSED: &str = "Ezt az Idempotency-Key kulcsot már egy másik kéréshez használták";
pub const TOO_LARGE: &str = "A kérés túl nagy";
pub const UNKNOWN: &str = "Az ezzel az Idempotency-Key kulccsal küldött kérés eredménye ismeretlen; ellenőrizze, mielőtt új kulccsal újra elküldi";
const UNAVAILABLE: &str = crate::access::check::UNAVAILABLE;

/// Expired rows are deleted at most this often per company.
static SWEEP: LazyLock<crate::access::check::Throttle> =
    LazyLock::new(|| crate::access::check::Throttle::new(Duration::from_secs(600)));

fn error(status: StatusCode, message: &str, code: &str) -> Response {
    (
        status,
        axum::Json(json!({ "error": { "message": message, "code": code } })),
    )
        .into_response()
}

/// A key is 1 to 255 visible ASCII characters (a UUID is the usual one).
pub fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 255 && key.bytes().all(|b| b.is_ascii_graphic())
}

/// The SHA-256 of method, path with query, and body.
pub fn request_hash(method: &Method, path: &str, body: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(method.as_str().as_bytes());
    h.update(b"\n");
    h.update(path.as_bytes());
    h.update(b"\n");
    h.update(body);
    h.finalize().into()
}

/// Whether a response of this status is kept for a replay: it is the
/// outcome of the work, not of the moment (a failure, a refusal, a
/// conflict or a limit).
pub fn keeps(status: StatusCode) -> bool {
    !(status.is_server_error() || matches!(status.as_u16(), 401 | 403 | 404 | 408 | 409 | 429))
}

/// The company and principal of a request: the claims of an API key (the
/// key layer runs first), else those of a valid user token.
fn principal<A: AppStateInterface>(app: &A, request: &Request) -> Option<(Uuid, Uuid)> {
    let claims = match request.extensions().get::<Claims>() {
        Some(claims) => claims.clone(),
        None => {
            let value = request
                .headers()
                .get(header::AUTHORIZATION)?
                .to_str()
                .ok()?;
            let (scheme, token) = value.split_once(' ')?;
            if !scheme.eq_ignore_ascii_case("bearer") {
                return None;
            }
            let auth = app.config().auth();
            Claims::from_token(
                token.trim(),
                auth,
                auth.jwt_issuer(),
                &format!("{}-api", auth.jwt_audience()),
            )
            .ok()?
        }
    };
    Some((claims.active_tenant()?, claims.sub()))
}

/// What the store says about a key.
#[derive(Debug, PartialEq)]
pub enum Begin {
    /// The request runs (a new key or an expired one).
    Run,
    /// The same request is done: its response.
    Replay(Stored),
    /// The same key with another request.
    Reused,
    /// The first request with this key is still running.
    InProgress,
    /// The first request with this key started more than [`STALE_AFTER`]
    /// ago and never finished (the server stopped): whether its work was
    /// done is unknown, so it is never run again under this key.
    Unknown,
}

/// A stored response: status, the headers kept ([`KEPT_HEADERS`]) and
/// the body.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Stored {
    fn response(&self) -> Response {
        let mut response = Response::new(Body::from(self.body.clone()));
        *response.status_mut() = StatusCode::from_u16(self.status).unwrap_or(StatusCode::OK);
        for (name, value) in &self.headers {
            if let (Ok(name), Ok(value)) = (
                header::HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                response.headers_mut().insert(name, value);
            }
        }
        response
            .headers_mut()
            .insert(REPLAYED, HeaderValue::from_static("true"));
        response
    }
}

/// The headers of a response kept for its replay.
pub const KEPT_HEADERS: [header::HeaderName; 3] = [
    header::CONTENT_TYPE,
    header::LOCATION,
    header::CONTENT_DISPOSITION,
];

/// A replay on its way through the route's layers: the request passes
/// `require_auth`, the module gate and the route's permission layer as
/// any other, and the permission layer, once it allows the request,
/// answers with the stored response instead of running the handler
/// (`access::layer`). So a replay is refused as the request itself would
/// be when the token, the module or the permission is gone.
#[derive(Debug, Clone)]
pub struct Replay {
    stored: Arc<Stored>,
    served: Arc<AtomicBool>,
}

impl Replay {
    /// The stored response; called by the permission layer.
    pub fn serve(&self) -> Response {
        self.served.store(true, Ordering::SeqCst);
        self.stored.response()
    }
}

/// Claims the key for this request, or says why not.
pub async fn begin(
    pool: &PgPool,
    principal: Uuid,
    key: &str,
    hash: &[u8; 32],
    method: &str,
    path: &str,
    ttl_hours: u32,
) -> sqlx::Result<Begin> {
    for _ in 0..3 {
        let inserted = sqlx::query(
            "INSERT INTO idempotency_keys (principal_id, key, request_hash, method, path, expires_at)
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(hours => $6))
             ON CONFLICT (principal_id, key) DO NOTHING",
        )
        .bind(principal)
        .bind(key)
        .bind(&hash[..])
        .bind(method)
        .bind(path)
        .bind(ttl_hours.max(1) as i32)
        .execute(pool)
        .await?
        .rows_affected();
        if inserted == 1 {
            return Ok(Begin::Run);
        }
        type Row = (
            Vec<u8>,
            String,
            Option<i16>,
            Option<String>,
            Option<serde_json::Value>,
            Option<Vec<u8>>,
            bool,
            bool,
        );
        let row: Option<Row> = sqlx::query_as(
            "SELECT request_hash, status, response_status, response_content_type,
                    response_headers, response_body,
                    expires_at <= now(), created_at <= now() - make_interval(secs => $3)
             FROM idempotency_keys WHERE principal_id = $1 AND key = $2",
        )
        .bind(principal)
        .bind(key)
        .bind(STALE_AFTER.as_secs() as f64)
        .fetch_optional(pool)
        .await?;
        let Some((stored, status, code, content_type, headers, body, expired, stale)) = row else {
            // Released in between: try again.
            continue;
        };
        if expired {
            sqlx::query(
                "DELETE FROM idempotency_keys
                 WHERE principal_id = $1 AND key = $2 AND expires_at <= now()",
            )
            .bind(principal)
            .bind(key)
            .execute(pool)
            .await?;
            continue;
        }
        if stored.as_slice() != hash.as_slice() {
            return Ok(Begin::Reused);
        }
        if status == "done" {
            let mut kept: Vec<(String, String)> = headers
                .and_then(|h| serde_json::from_value(h).ok())
                .unwrap_or_default();
            if kept.is_empty()
                && let Some(content_type) = content_type
            {
                kept.push((header::CONTENT_TYPE.to_string(), content_type));
            }
            return Ok(Begin::Replay(Stored {
                status: code.unwrap_or(200) as u16,
                headers: kept,
                body: body.unwrap_or_default(),
            }));
        }
        return Ok(if stale {
            Begin::Unknown
        } else {
            Begin::InProgress
        });
    }
    Ok(Begin::InProgress)
}

/// Stores the response of the request that holds the key.
pub async fn finish(
    pool: &PgPool,
    principal: Uuid,
    key: &str,
    stored: &Stored,
) -> sqlx::Result<()> {
    let content_type = stored
        .headers
        .iter()
        .find(|(n, _)| n == header::CONTENT_TYPE.as_str())
        .map(|(_, v)| v.as_str());
    sqlx::query(
        "UPDATE idempotency_keys
         SET status = 'done', response_status = $3, response_content_type = $4,
             response_headers = $5, response_body = $6
         WHERE principal_id = $1 AND key = $2 AND status = 'pending'",
    )
    .bind(principal)
    .bind(key)
    .bind(stored.status as i16)
    .bind(content_type)
    .bind(serde_json::to_value(&stored.headers).unwrap_or_default())
    .bind(&stored.body)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Frees the key: the request may be sent again.
pub async fn release(pool: &PgPool, principal: Uuid, key: &str) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM idempotency_keys WHERE principal_id = $1 AND key = $2 AND status = 'pending'",
    )
    .bind(principal)
    .bind(key)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Deletes the expired keys of a company.
pub async fn sweep(pool: &PgPool) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM idempotency_keys WHERE expires_at <= now()")
            .execute(pool)
            .await?
            .rows_affected(),
    )
}

/// The layer; see the module documentation. It is on the routes of
/// `/api/v1` only, and acts only on the operations of version 1
/// ([`super::v1::PUBLIC_V1`]): no other response (a new API key, a
/// webhook secret, two-factor recovery codes) is ever stored.
pub async fn layer<A: AppStateInterface>(
    State(app): State<Arc<A>>,
    mut request: Request,
    next: Next,
) -> Response {
    if !matches!(*request.method(), Method::POST | Method::PUT)
        || !super::v1::is_public(request.method().as_str(), request.uri().path())
    {
        return next.run(request).await;
    }
    let Some(key) = request.headers().get(HEADER) else {
        return next.run(request).await;
    };
    let Some(key) = key
        .to_str()
        .ok()
        .filter(|k| valid_key(k))
        .map(str::to_string)
    else {
        return error(StatusCode::BAD_REQUEST, INVALID, "invalid_idempotency_key");
    };
    let Some((tenant, principal)) = principal(&*app, &request) else {
        return next.run(request).await;
    };
    let Ok(pool) = app.get_tenant_pool(tenant) else {
        return next.run(request).await;
    };
    let body = std::mem::take(request.body_mut());
    let Ok(bytes) = axum::body::to_bytes(body, MAX_BODY).await else {
        return error(
            StatusCode::PAYLOAD_TOO_LARGE,
            TOO_LARGE,
            "payload_too_large",
        );
    };
    let path = request
        .uri()
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_default();
    let hash = request_hash(request.method(), &path, &bytes);
    *request.body_mut() = Body::from(bytes);
    if SWEEP.pass(tenant.to_string()).is_some()
        && let Err(e) = sweep(&pool).await
    {
        tracing::warn!(%tenant, "expired idempotency keys not deleted: {e}");
    }
    let ttl = app.config().integrations().idempotency_ttl_hours;
    let method = request.method().to_string();
    match begin(&pool, principal, &key, &hash, &method, &path, ttl).await {
        Err(e) => {
            tracing::error!(%tenant, "idempotency key not read: {e}");
            error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE, "unavailable")
        }
        Ok(Begin::Reused) => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            REUSED,
            "idempotency_key_reused",
        ),
        Ok(Begin::InProgress) => {
            error(StatusCode::CONFLICT, IN_PROGRESS, "idempotency_in_progress")
        }
        Ok(Begin::Unknown) => error(StatusCode::CONFLICT, UNKNOWN, "idempotency_outcome_unknown"),
        Ok(Begin::Replay(stored)) => {
            let replay = Replay {
                stored: Arc::new(stored),
                served: Arc::new(AtomicBool::new(false)),
            };
            request.extensions_mut().insert(replay.clone());
            let response = next.run(request).await;
            if !replay.served.load(Ordering::SeqCst) && response.status().is_success() {
                // Every route of version 1 has a permission layer (tested);
                // this would mean the handler ran a second time.
                tracing::error!(%tenant, %path, "an idempotent replay reached its handler");
            }
            response
        }
        Ok(Begin::Run) => run(pool, tenant, principal, key, request, next).await,
    }
}

/// Runs the request and stores or releases the key, in a task of its own:
/// a client that goes away does not stop it half way, so the key never
/// stays pending after the work was committed.
async fn run(
    pool: Arc<PgPool>,
    tenant: Uuid,
    principal: Uuid,
    key: String,
    request: Request,
    next: Next,
) -> Response {
    let task = tokio::spawn(async move {
        let handler = tokio::spawn(next.run(request)).await;
        let response = match handler {
            Ok(response) => response,
            Err(e) => {
                tracing::error!(%tenant, "request with an idempotency key failed: {e}");
                let _ = release(&pool, principal, &key).await;
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        let status = response.status();
        let too_large = response
            .body()
            .size_hint()
            .exact()
            .is_some_and(|n| n > MAX_STORED as u64);
        if !keeps(status) || too_large {
            if let Err(e) = release(&pool, principal, &key).await {
                tracing::warn!(%tenant, "idempotency key not released: {e}");
            }
            return response;
        }
        let (parts, body) = response.into_parts();
        let body: Bytes = match axum::body::to_bytes(body, MAX_BUFFERED).await {
            Ok(body) => body,
            Err(e) => {
                tracing::error!(%tenant, "response not read: {e}");
                let _ = release(&pool, principal, &key).await;
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        let saved = if body.len() <= MAX_STORED {
            let headers = KEPT_HEADERS
                .iter()
                .filter_map(|name| {
                    parts
                        .headers
                        .get(name)
                        .and_then(|v| v.to_str().ok())
                        .map(|v| (name.to_string(), v.to_string()))
                })
                .collect();
            let stored = Stored {
                status: status.as_u16(),
                headers,
                body: body.to_vec(),
            };
            finish(&pool, principal, &key, &stored).await
        } else {
            release(&pool, principal, &key).await
        };
        if let Err(e) = saved {
            tracing::warn!(%tenant, "idempotency key not stored: {e}");
        }
        Response::from_parts(parts, Body::from(body))
    });
    task.await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_visible_ascii_up_to_255() {
        assert!(valid_key("0b6f3c1e-2b1a-4c47-9d1c-3f2a1b0c9d8e"));
        assert!(valid_key(&"a".repeat(255)));
        assert!(!valid_key(""));
        assert!(!valid_key(&"a".repeat(256)));
        assert!(!valid_key("with space"));
        assert!(!valid_key("é"));
    }

    #[test]
    fn the_hash_covers_method_path_and_body() {
        let a = request_hash(&Method::POST, "/customers/create", b"{}");
        assert_eq!(a, request_hash(&Method::POST, "/customers/create", b"{}"));
        assert_ne!(a, request_hash(&Method::PUT, "/customers/create", b"{}"));
        assert_ne!(a, request_hash(&Method::POST, "/quotes/create", b"{}"));
        assert_ne!(a, request_hash(&Method::POST, "/customers/create", b"{ }"));
    }

    #[test]
    fn only_outcomes_of_the_work_are_kept() {
        for kept in [200, 201, 204, 400, 422] {
            assert!(keeps(StatusCode::from_u16(kept).unwrap()), "{kept}");
        }
        for freed in [401, 403, 404, 408, 409, 429, 500, 503] {
            assert!(!keeps(StatusCode::from_u16(freed).unwrap()), "{freed}");
        }
    }
}
