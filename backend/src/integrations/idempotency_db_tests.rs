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

const INTEGRATION: Uuid = Uuid::from_u128(0x1a);

/// Every user is a member (the main database is not in this test).
struct AllMembers;

#[async_trait::async_trait]
impl crate::access::repository::MembershipRepository for AllMembers {
    async fn is_active_member(
        &self,
        _user_id: Uuid,
        _tenant_id: Uuid,
    ) -> crate::common::error::RepositoryResult<bool> {
        Ok(true)
    }
    async fn company_members(
        &self,
        _tenant_id: Uuid,
    ) -> crate::common::error::RepositoryResult<crate::access::repository::CompanyMembers> {
        Ok(crate::access::repository::CompanyMembers {
            created_by: USER,
            members: Vec::new(),
        })
    }
}

/// The company database: the user is its bedrijfsbeheerder, the
/// integration holds the Verkoper role (contacts:create).
async fn pool() -> Option<PgPool> {
    use crate::access::repository::AccessRepository;
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, email) VALUES ($1, 'user@example.com') ON CONFLICT DO NOTHING",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    pool.prepare(&crate::access::repository::CompanyMembers {
        created_by: USER,
        members: Vec::new(),
    })
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO users (id, email, kind) VALUES ($1, 'shop@integrations.invalid', 'integration')
         ON CONFLICT DO NOTHING",
    )
    .bind(INTEGRATION)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id)
         SELECT $1, id FROM roles WHERE key = 'bedrijfsbeheerder' ON CONFLICT DO NOTHING",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id)
         SELECT $1, id FROM roles WHERE key = 'verkoper' ON CONFLICT DO NOTHING",
    )
    .bind(INTEGRATION)
    .execute(&pool)
    .await
    .unwrap();
    Some(pool)
}

fn checker(pool: &PgPool) -> crate::access::check::Checker {
    let repo: Arc<dyn crate::access::repository::AccessRepository + Send + Sync> =
        Arc::new(pool.clone());
    crate::access::check::Checker {
        members: Arc::new(AllMembers),
        company: Arc::new(move |_| Ok(repo.clone())),
        self_service_companies: true,
        two_factor: crate::access::check::TwoFactorPolicy::off(),
    }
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
    (
        StatusCode::CREATED,
        [("location", format!("/api/v1/customers/get?uuid={id}"))],
        axum::Json(json!({ "id": id })),
    )
        .into_response()
}

/// The claims of the user token, as `require_auth` puts them in the
/// request (a key's claims are put there by the test, as the key layer
/// does).
async fn token_claims(
    mut request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if request.extensions().get::<Claims>().is_none()
        && let Some(token) = request
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
    {
        let config = test_app_config_builder().build().unwrap();
        let auth = config.auth();
        if let Ok(claims) = Claims::from_token(
            token,
            auth,
            auth.jwt_issuer(),
            &format!("{}-api", auth.jwt_audience()),
        ) {
            request.extensions_mut().insert(claims);
        }
    }
    next.run(request).await
}

/// Answers with a one-time secret, as `integrations/keys/create`.
async fn new_key() -> Response {
    (
        StatusCode::CREATED,
        axum::Json(json!({ "token": "obv_one_time_secret" })),
    )
        .into_response()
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
    // As in the application: the route's permission layer is inside the
    // idempotency layer (it serves the replays).
    let permission = crate::access::layer::with_checker(
        crate::access::Permission::Grant(
            crate::access::Module::Contacts,
            crate::access::Action::Create,
        ),
        checker(&pool),
    );
    Router::new()
        .route("/customers/create", post(create).route_layer(permission))
        .route("/integrations/keys/create", post(new_key))
        .with_state(pool)
        .layer(axum::middleware::from_fn(token_claims))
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
    send_to(app, "/customers/create", key, claims, body).await.0
}

async fn send_to(
    app: &Router,
    uri: &str,
    key: Option<&str>,
    claims: Option<Claims>,
    body: Value,
) -> ((StatusCode, bool, Value), Option<String>) {
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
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
    let location = response
        .headers()
        .get("location")
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    ((status, replayed, value), location)
}

async fn contacts(pool: &PgPool, name: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM customers WHERE name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn key_claims(integration: Uuid) -> Claims {
    key_claims_with(integration, &[("contacts", "create")])
}

fn key_claims_with(integration: Uuid, scopes: &[(&str, &str)]) -> Claims {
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
            scopes: scopes
                .iter()
                .map(|(m, a)| (m.to_string(), a.to_string()))
                .collect(),
            channel: crate::integrations::Channel::Api,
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
    let integration = INTEGRATION;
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
async fn an_expired_key_is_taken_over_and_a_stale_one_never_runs_again() {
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
    // Its outcome is unknown: never run again under this key.
    let (status, _, error) = send(&app, Some("k-crash"), None, body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "idempotency_outcome_unknown");
    assert_eq!(contacts(&pool, "Expiry BV").await, 2);

    assert_eq!(sweep(&pool).await.unwrap(), 0);
    sqlx::query("UPDATE idempotency_keys SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(sweep(&pool).await.unwrap() >= 2);
}

/// Review of 25 Dec 2026. A replay passes the route's permission: once
/// the integration lost its role, its replay is refused like the request.
/// The replay keeps the Location header. A response with a one-time
/// secret (not an operation of version 1) is never stored.
#[tokio::test]
#[ignore]
async fn a_replay_needs_the_permission_and_secrets_are_never_stored() {
    let Some(pool) = pool().await else { return };
    let app = router(pool.clone());
    let body = json!({ "name": "Replay NV" });
    let (first, location) = send_to(
        &app,
        "/customers/create",
        Some("k-r"),
        Some(key_claims(INTEGRATION)),
        body.clone(),
    )
    .await;
    assert_eq!((first.0, first.1), (StatusCode::CREATED, false));
    let (again, replayed_location) = send_to(
        &app,
        "/customers/create",
        Some("k-r"),
        Some(key_claims(INTEGRATION)),
        body.clone(),
    )
    .await;
    assert_eq!((again.0, again.1), (StatusCode::CREATED, true));
    assert!(location.is_some());
    assert_eq!(replayed_location, location);
    // A key without the scope gets no replay.
    let (status, replayed, _) = send(
        &app,
        Some("k-r"),
        Some(key_claims_with(INTEGRATION, &[("contacts", "view")])),
        body.clone(),
    )
    .await;
    assert_eq!((status, replayed), (StatusCode::FORBIDDEN, false));
    // The role taken away: refused too, nothing run.
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
        .bind(INTEGRATION)
        .execute(&pool)
        .await
        .unwrap();
    let (status, replayed, _) = send(&app, Some("k-r"), Some(key_claims(INTEGRATION)), body).await;
    assert_eq!((status, replayed), (StatusCode::FORBIDDEN, false));
    assert_eq!(contacts(&pool, "Replay NV").await, 1);

    // A new API key, sent with an idempotency key: not stored.
    let (created, _) = send_to(
        &app,
        "/integrations/keys/create",
        Some("k-secret"),
        None,
        json!({}),
    )
    .await;
    assert_eq!(created.0, StatusCode::CREATED);
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM idempotency_keys WHERE key = 'k-secret' OR path LIKE '/integrations/%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 0);
}
