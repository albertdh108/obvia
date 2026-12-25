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

//! The idempotency layer on a company database (`backend/testing/db_tests.sh`),
//! in front of a route that creates a contact, as a user (a token) and
//! as an API key (claims of the key layer).

use super::idempotency::*;
use crate::common::config::tests::test_app_config_builder;
use crate::common::handler::tests::generate_valid_jwt;
use crate::common::tests::MockAppState;
use crate::manager::auth::dto::claims::Claims;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde_json::Value;
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

const TENANT: Uuid = Uuid::from_u128(0x7e);
const USER: Uuid = Uuid::from_u128(0x5e);

async fn pool() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, email) VALUES ($1, 'user@example.com') ON CONFLICT DO NOTHING",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    Some(pool)
}

/// Creates a contact like `/customers/create`; a name "fail" answers 500
/// after the insert is rolled back, a name "slow" waits a second.
async fn create(State(pool): State<PgPool>, axum::Json(body): axum::Json<Value>) -> Response {
    let name = body["name"].as_str().unwrap_or_default().to_string();
    if name == "slow" {
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    if name == "fail" {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO customers (id, name, status, customer_type, is_customer, created_by_id)
         VALUES ($1, $2, 'active', 'legal', true, $3) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(&name)
    .bind(USER)
    .fetch_one(&pool)
    .await
    .unwrap();
    (StatusCode::CREATED, axum::Json(json!({ "id": id }))).into_response()
}

fn router(pool: PgPool) -> Router {
    let mut state = MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let shared = Arc::new(pool.clone());
    state
        .expect_get_tenant_pool()
        .returning(move |_| Ok(shared.clone()));
    Router::new()
        .route("/customers/create", post(create))
        .with_state(pool)
        .layer(axum::middleware::from_fn_with_state(
            Arc::new(state),
            layer::<MockAppState>,
        ))
}

async fn send(
    app: &Router,
    key: Option<&str>,
    claims: Option<Claims>,
    body: Value,
) -> (StatusCode, bool, Value) {
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri("/customers/create")
        .header("Content-Type", "application/json");
    if claims.is_none() {
        request = request.header(
            "Authorization",
            format!("Bearer {}", generate_valid_jwt(Some(USER), Some(TENANT))),
        );
    }
    if let Some(key) = key {
        request = request.header(HEADER, key);
    }
    let mut request = request.body(Body::from(body.to_string())).unwrap();
    if let Some(claims) = claims {
        request.extensions_mut().insert(claims);
    }
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let replayed = response.headers().get(REPLAYED).is_some();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, replayed, value)
}

async fn contacts(pool: &PgPool, name: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM customers WHERE name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn key_claims(integration: Uuid) -> Claims {
    let config = test_app_config_builder().build().unwrap();
    let state = {
        let mut s = MockAppState::new();
        s.expect_config().return_const(config);
        s
    };
    crate::integrations::keys::claims_for(
        &state,
        TENANT,
        crate::integrations::KeyGrant {
            key_id: Uuid::now_v7(),
            integration_id: integration,
            name: "shop".into(),
            scopes: Default::default(),
        },
    )
}

#[tokio::test]
#[ignore]
async fn a_retried_create_runs_once_and_replays_its_response() {
    let Some(pool) = pool().await else { return };
    let app = router(pool.clone());
    let body = json!({ "name": "Retry Ltd" });

    let (status, replayed, first) = send(&app, Some("k-1"), None, body.clone()).await;
    assert_eq!((status, replayed), (StatusCode::CREATED, false));
    let (status, replayed, again) = send(&app, Some("k-1"), None, body.clone()).await;
    assert_eq!((status, replayed), (StatusCode::CREATED, true));
    assert_eq!(first, again);
    assert_eq!(contacts(&pool, "Retry Ltd").await, 1);

    // Another body with the same key: refused, nothing created.
    let (status, _, error) = send(&app, Some("k-1"), None, json!({ "name": "Other" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "idempotency_key_reused");
    assert_eq!(contacts(&pool, "Other").await, 0);

    // Without a key, or with another key: runs again.
    send(&app, None, None, body.clone()).await;
    send(&app, Some("k-2"), None, body.clone()).await;
    assert_eq!(contacts(&pool, "Retry Ltd").await, 3);

    // The same key of an integration is its own.
    let integration = Uuid::now_v7();
    let (status, replayed, _) = send(
        &app,
        Some("k-1"),
        Some(key_claims(integration)),
        body.clone(),
    )
    .await;
    assert_eq!((status, replayed), (StatusCode::CREATED, false));
    let (status, replayed, _) = send(
        &app,
        Some("k-1"),
        Some(key_claims(integration)),
        body.clone(),
    )
    .await;
    assert_eq!((status, replayed), (StatusCode::CREATED, true));
    assert_eq!(contacts(&pool, "Retry Ltd").await, 4);

    // A malformed key.
    let (status, _, error) = send(&app, Some("with space"), None, body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_idempotency_key");
}

#[tokio::test]
#[ignore]
async fn a_concurrent_duplicate_is_refused_and_a_failure_frees_the_key() {
    let Some(pool) = pool().await else { return };
    let app = router(pool.clone());
    let slow = json!({ "name": "slow" });

    let first = tokio::spawn({
        let app = app.clone();
        let slow = slow.clone();
        async move { send(&app, Some("k-slow"), None, slow).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (status, _, error) = send(&app, Some("k-slow"), None, slow.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "idempotency_in_progress");
    assert_eq!(first.await.unwrap().0, StatusCode::CREATED);
    assert!(send(&app, Some("k-slow"), None, slow).await.1);
    assert_eq!(contacts(&pool, "slow").await, 1);

    // A 500 is not kept: the same request may run again.
    let fail = json!({ "name": "fail" });
    assert_eq!(
        send(&app, Some("k-fail"), None, fail.clone()).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM idempotency_keys WHERE key = 'k-fail'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, 0);
}

#[tokio::test]
#[ignore]
async fn expired_and_stale_keys_are_taken_over() {
    let Some(pool) = pool().await else { return };
    let app = router(pool.clone());
    let body = json!({ "name": "Expiry BV" });
    send(&app, Some("k-old"), None, body.clone()).await;
    sqlx::query("UPDATE idempotency_keys SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let (status, replayed, _) = send(&app, Some("k-old"), None, body.clone()).await;
    assert_eq!((status, replayed), (StatusCode::CREATED, false));
    assert_eq!(contacts(&pool, "Expiry BV").await, 2);

    // A key left pending by a crash, older than STALE_AFTER.
    let hash = request_hash(
        &Method::POST,
        "/customers/create",
        body.to_string().as_bytes(),
    );
    sqlx::query(
        "INSERT INTO idempotency_keys (principal_id, key, request_hash, method, path, created_at, expires_at)
         VALUES ($1, 'k-crash', $2, 'POST', '/customers/create', now() - interval '11 minutes', now() + interval '1 hour')",
    )
    .bind(USER)
    .bind(&hash[..])
    .execute(&pool)
    .await
    .unwrap();
    let (status, replayed, _) = send(&app, Some("k-crash"), None, body).await;
    assert_eq!((status, replayed), (StatusCode::CREATED, false));

    assert_eq!(sweep(&pool).await.unwrap(), 0);
    sqlx::query("UPDATE idempotency_keys SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(sweep(&pool).await.unwrap() >= 2);
}
