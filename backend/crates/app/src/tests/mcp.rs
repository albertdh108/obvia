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

//! The MCP server (ADR 0020, `docs/mcp.md`) against the whole application:
//! every tool is an operation of version 1 with the permission its route
//! declares; what `tools/list` shows a key is what the route's checks
//! allow, for every role, key and inactive app; a refused tool call is
//! refused by the route itself; the endpoint's own checks; and, on a real
//! company database, the whole flow with real keys.

use crate::tests::access::{app, declared};
use crate::tests::enforce::{CompanyDb, checker, claims, grant, role};
use crate::tests::integrations::{every_pair, key, pilot_v1, send_as_key};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use obvia::access::Permission;
use obvia::access::check::{TestChecker, check};
use obvia::integrations::forbidden_for_keys;
use obvia::integrations::v1::PUBLIC_V1;
use obvia_mcp::tools::{self, Tool};
use obvia_mcp::transport;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

fn built_tools() -> Vec<Tool> {
    let doc = serde_json::to_value(crate::api_doc_v1()).unwrap();
    tools::build(
        &doc,
        transport::paging(&obvia::common::config::McpConfig::default()),
    )
}

/// Every tool is an operation of version 1 in this build, and its
/// permission is the one the route declares; every operation of version 1
/// in this build has its tool.
#[tokio::test]
async fn every_tool_is_a_v1_operation_with_the_permission_of_its_route() {
    let app = app();
    let tools = built_tools();
    let doc = serde_json::to_value(crate::api_doc_v1()).unwrap();
    let in_build = PUBLIC_V1
        .iter()
        .filter(|(m, p)| doc["paths"][format!("/api/v1{p}")].get(*m).is_some())
        .count();
    assert_eq!(tools.len(), in_build);
    for tool in &tools {
        assert!(
            PUBLIC_V1.contains(&(tool.method, tool.path)),
            "{} is not in version 1",
            tool.name
        );
        let route = declared(&app, tool.method, &format!("/api{}", tool.path)).await;
        assert_eq!(route, Ok(tool.permission), "{}", tool.name);
        // Nothing a key may never do has a tool; an operation on the key's
        // own records is open to every key (its handler restricts it).
        if tool.permission == Permission::Member {
            assert!(
                obvia_mcp::tools::OWN_RECORDS.contains(&(tool.method, tool.path)),
                "{}",
                tool.name
            );
            continue;
        }
        let Permission::Grant(module, action) = tool.permission else {
            panic!("{}: not a module permission", tool.name)
        };
        assert!(!forbidden_for_keys(module, action), "{}", tool.name);
    }
    if cfg!(feature = "full") {
        assert_eq!(tools.len(), PUBLIC_V1.len());
    }
}

/// What `tools/list` shows is what the route's own check allows: for every
/// standard role an integration may hold, for keys with every scope and
/// with one scope, with every app active and with the app of a tool off,
/// and with the write tools on and off. The bedrijfsbeheerder role (never
/// given to an integration) shows nothing, as every route refuses it.
#[tokio::test]
async fn the_tools_shown_are_those_the_routes_allow() {
    let tools = built_tools();
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let every = every_pair();
    let apps: Vec<&str> = obvia::modules::CATALOGUE.iter().map(|m| m.id).collect();
    let mut compared = 0;
    for standard in obvia::access::roles::STANDARD_ROLES {
        let granted = role(standard.key);
        let one_scope: Vec<(String, String)> = granted
            .pairs
            .iter()
            .find(|(m, a)| obvia::integrations::allowed_pair(m, a))
            .cloned()
            .into_iter()
            .collect();
        for scopes in [every.clone(), one_scope] {
            for inactive in std::iter::once(None).chain(apps.iter().map(Some)) {
                let off: Vec<&str> = inactive.into_iter().copied().collect();
                let company = CompanyDb::without(granted.clone(), &off);
                let checker = checker(company, &[]);
                let claims = claims(integration, Some(tenant)).with_key(key(integration, &scopes));
                for write in [false, true] {
                    let shown: BTreeSet<String> =
                        match transport::visible(&checker, &claims, &tools, write).await {
                            Ok(list) => list.into_iter().map(|t| t.name.clone()).collect(),
                            Err(_) => BTreeSet::new(),
                        };
                    let mut allowed = BTreeSet::new();
                    for tool in &tools {
                        if (write || !tool.writes())
                            && check(&checker, Some(&claims), tool.permission)
                                .await
                                .is_ok()
                        {
                            allowed.insert(tool.name.clone());
                        }
                    }
                    assert_eq!(
                        shown,
                        allowed,
                        "{} {:?} write {write} scopes {}",
                        standard.key,
                        off,
                        scopes.len()
                    );
                    if standard.all_permissions() {
                        assert!(shown.is_empty());
                    }
                    compared += 1;
                }
            }
        }
    }
    assert!(compared > 100);
}

/// A tool call the key may not make is refused by the route, with the
/// same answer as the same request to `/api/v1`: the permission layer of
/// the route, not the MCP server, decides.
#[tokio::test]
async fn a_refused_tool_call_answers_as_its_route() {
    let v1 = pilot_v1();
    let tools = built_tools();
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let company = CompanyDb::new(grant(&[("contacts", "view")]));
    let scopes = vec![("contacts".to_string(), "view".to_string())];
    let mut refused = 0;
    for tool in &tools {
        // contacts:view is held; an operation on the key's own records
        // has no permission to miss.
        if tool.permission.to_string() == "contacts:view" || tool.permission == Permission::Member {
            continue;
        }
        let args = if tool.writes() {
            json!({"body": {}})
        } else if tool.params.iter().any(|p| p.name == "uuid") {
            json!({"uuid": Uuid::nil()})
        } else {
            json!({})
        };
        let call = tools::call(
            tool,
            args.as_object().unwrap(),
            transport::paging(&obvia::common::config::McpConfig::default()),
        )
        .unwrap();
        let base = claims(integration, Some(tenant)).with_key(key(integration, &scopes));
        let mut extensions = axum::http::Extensions::new();
        extensions.insert(TestChecker(checker(company.clone(), &[])));
        let answer = transport::dispatch(
            &v1,
            tool,
            call,
            transport::mcp_claims(&base).unwrap(),
            extensions,
            None,
        )
        .await;
        let (status, body) = send_as_key(
            &v1,
            company.clone(),
            &tool.method.to_uppercase(),
            &format!("/api/v1{}", tool.path),
            base,
        )
        .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", tool.name);
        assert_eq!(answer.status, status, "{}", tool.name);
        let via_mcp: Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(via_mcp["error"], body["error"], "{}", tool.name);
        assert_eq!(
            via_mcp["error"]["permission"],
            tool.permission.to_string(),
            "{}",
            tool.name
        );
        // The tool result reports the refusal to the model.
        let result = transport::tool_result(tool, &answer, 1 << 20);
        assert_eq!(result["isError"], true);
        refused += 1;
    }
    assert!(refused > 0);
}

fn endpoint() -> Router {
    use obvia::common::config::tests::test_app_config_builder;
    use obvia::common::error::RepositoryError;
    let mut state = obvia::common::tests::MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    state
        .expect_get_tenant_pool()
        .returning(|_| Err(RepositoryError::Custom("no company database".into())));
    state.expect_send().returning(|_| Ok(None));
    crate::mcp_routes(Arc::new(state))
}

async fn post(
    router: &Router,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut request = Request::builder().method("POST").uri("/mcp");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
const JSON: (&str, &str) = ("content-type", "application/json");
const HOST: (&str, &str) = ("host", "example.com");

/// The endpoint's own checks, before any tool: DNS rebinding (Host,
/// Origin), JSON only, a key required (with `WWW-Authenticate`), a login
/// token refused, POST only.
#[tokio::test]
async fn the_endpoint_wants_a_key_from_this_host() {
    crate::register_hooks();
    let router = endpoint();
    let (status, headers, body) = post(&router, &[HOST, JSON], PING).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert!(headers.contains_key("www-authenticate"));
    assert_eq!(body["error"]["code"], obvia_mcp::protocol::UNAUTHORIZED);
    assert_eq!(body["id"], 1);
    let (status, _, _) = post(&router, &[("host", "evil.example"), JSON], PING).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = post(
        &router,
        &[HOST, ("origin", "https://evil.example"), JSON],
        PING,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = post(
        &router,
        &[HOST, ("origin", "https://example.com"), JSON],
        PING,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = post(&router, &[HOST, ("content-type", "text/plain")], PING).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // A key that does not pass: the key layer of the API answers.
    let bad = obvia::integrations::keys::generate(Uuid::now_v7()).token;
    let auth = format!("Bearer {bad}");
    let (status, headers, _) = post(&router, &[HOST, JSON, ("authorization", &auth)], PING).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers.contains_key("www-authenticate"));
    // A person's login token is not an API key.
    let token = obvia::common::handler::tests::generate_valid_jwt(
        Some(Uuid::now_v7()),
        Some(Uuid::now_v7()),
    );
    let auth = format!("Bearer {token}");
    let (status, _, body) = post(&router, &[HOST, JSON, ("authorization", &auth)], PING).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    // A batch: only in 2025-03-26 (no version header), still with a key.
    const VERSION: (&str, &str) = ("mcp-protocol-version", "2025-06-18");
    let (status, _, body) = post(&router, &[HOST, JSON, VERSION], "[1, 2]").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], obvia_mcp::protocol::INVALID_REQUEST);
    let (status, headers, _) = post(&router, &[HOST, JSON], &format!("[{PING}]")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers.contains_key("www-authenticate"));
    // Not JSON-RPC.
    let (status, _, body) = post(&router, &[HOST, JSON], "\"text\"").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], obvia_mcp::protocol::INVALID_REQUEST);
    // With a trailing slash too.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp/")
                .header("host", "example.com")
                .header("content-type", "application/json")
                .body(Body::from(PING))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    // POST only.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/mcp")
                .header("host", "example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

// ---------------------------------------------------------------------------
// On a company database
// ---------------------------------------------------------------------------

const ADMIN: Uuid = Uuid::from_u128(0x4d);

/// Every user is a member (the main database is not in this test).
struct AllMembers;

#[async_trait::async_trait]
impl obvia::access::repository::MembershipRepository for AllMembers {
    async fn is_active_member(
        &self,
        _user_id: Uuid,
        _tenant_id: Uuid,
    ) -> obvia::common::error::RepositoryResult<bool> {
        Ok(true)
    }
    async fn company_members(
        &self,
        _tenant_id: Uuid,
    ) -> obvia::common::error::RepositoryResult<obvia::access::repository::CompanyMembers> {
        Ok(obvia::access::repository::CompanyMembers {
            created_by: ADMIN,
            members: Vec::new(),
        })
    }
}

async fn new_key(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    integration: Uuid,
    scopes: &str,
) -> (Uuid, String) {
    let key = obvia::integrations::keys::generate(tenant);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, created_by_id)
         VALUES ($1, 'mcp', $2, $3, $4::text[], $5) RETURNING id",
    )
    .bind(integration)
    .bind(&key.prefix)
    .bind(&key.hash)
    .bind(scopes)
    .bind(ADMIN)
    .fetch_one(pool)
    .await
    .unwrap();
    (id, key.token)
}

async fn set_mcp(pool: &sqlx::PgPool, integration: Uuid, enabled: bool, write_tools: bool) {
    let mut tx = pool.begin().await.unwrap();
    obvia_mcp::settings::save(
        &mut tx,
        ADMIN,
        &obvia_mcp::settings::SettingInput {
            integration_id: integration,
            enabled,
            write_tools,
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

async fn scalar(pool: &sqlx::PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

fn customer(name: &str) -> Value {
    json!({
        "id": null,
        "customer_type": "legal",
        "name": name,
        "contact_name": "Roos Claes",
        "email": "roos@roos.example",
        "phone_number": "+3250000000",
        "vat_number": "",
        "status": "active",
        "is_customer": "true",
        "is_supplier": "false",
        "iban": "",
        "bic": "",
        "billing_address": {
            "id": null, "type": "full_address", "country_code": "BE",
            "postal_code": "8000", "settlement": "Brugge", "mailbox": "",
            "topographic_number": "", "name_of_public_space": "Marktplein",
            "type_of_public_space": "", "house_number": "3", "building": "",
            "stairway": "", "floor": "", "door": "", "parcel_number": ""
        },
        "mailing_address": null,
    })
}

/// The whole flow on a real company database, with real keys through the
/// key layer: MCP off for the integration refuses; the handshake; a read
/// key lists and calls its read tools only; a write tool is refused while
/// the write tools are off and works when on, with an idempotent replay
/// and an audit entry; a key without the scope is refused by the route
/// (audited with the channel); the app off refuses; a revoked key gets 401.
#[tokio::test]
#[ignore = "needs a company database: backend/testing/db_tests.sh"]
async fn mcp_on_a_company_database() {
    use obvia::access::repository::AccessRepository;
    use obvia::common::config::tests::test_app_config_builder;
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::register_hooks();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let tenant = Uuid::now_v7();
    let integration = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, email) VALUES ($1, 'admin@example.com')")
        .bind(ADMIN)
        .execute(&pool)
        .await
        .unwrap();
    pool.prepare(&obvia::access::repository::CompanyMembers {
        created_by: ADMIN,
        members: Vec::new(),
    })
    .await
    .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO user_roles (user_id, role_id)
           SELECT '{ADMIN}', id FROM roles WHERE key = 'bedrijfsbeheerder';
         INSERT INTO users (id, email, first_name, last_name, status, kind)
           VALUES ('{integration}', 'assistant@integrations.invalid', 'Integration',
                   'Assistent', 'active', 'integration');
         INSERT INTO integrations (id, name, created_by_id) VALUES ('{integration}', 'Assistent', '{ADMIN}');
         INSERT INTO user_roles (user_id, role_id)
           SELECT '{integration}', id FROM roles WHERE key = 'verkoper';"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let (read_id, read_key) = new_key(&pool, tenant, integration, "{contacts:view}").await;
    let (_, write_key) = new_key(
        &pool,
        tenant,
        integration,
        "{contacts:view,contacts:create}",
    )
    .await;

    let mut state = obvia::common::tests::MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let found = pool.clone();
    state
        .expect_get_tenant_pool()
        .returning(move |_| Ok(Arc::new(found.clone())));
    // The mock does not derive the repositories from the pool by itself.
    let found = pool.clone();
    state.expect_customers_repo().returning(move |_| {
        Ok(Arc::new(found.clone())
            as Arc<
                dyn obvia::tenant::customers::repository::CustomersRepository + Send + Sync,
            >)
    });
    let found = pool.clone();
    state.expect_address_repo().returning(move |_| {
        Ok(Arc::new(found.clone())
            as Arc<
                dyn obvia::tenant::address::repository::AddressRepository + Send + Sync,
            >)
    });
    state.expect_send().returning(|_| Ok(None));
    let router = crate::mcp_routes(Arc::new(state));
    let real = pool.clone();
    let checker = obvia::access::check::Checker {
        members: Arc::new(AllMembers),
        company: Arc::new(move |_| {
            Ok(Arc::new(real.clone())
                as Arc<
                    dyn obvia::access::repository::AccessRepository + Send + Sync,
                >)
        }),
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
    };
    let next_id = std::sync::atomic::AtomicI64::new(1);
    // A modern request (2026-07-28), or a legacy one without metadata.
    let call = |token: &str, method: &str, params: Value, modern: bool| {
        let (router, checker) = (router.clone(), checker.clone());
        let id = next_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let token = token.to_string();
        let method = method.to_string();
        async move {
            let mut params = params;
            let mut request = Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("host", "example.com")
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header("authorization", format!("Bearer {token}"));
            if modern {
                params["_meta"] = json!({
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientCapabilities": {},
                });
                request = request
                    .header("mcp-protocol-version", "2026-07-28")
                    .header("mcp-method", method.as_str());
                if let Some(name) = params["name"].as_str() {
                    request = request.header("mcp-name", name);
                }
            }
            let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
            let mut request = request.body(Body::from(body.to_string())).unwrap();
            request.extensions_mut().insert(TestChecker(checker));
            let response = tokio::spawn(router.oneshot(request))
                .await
                .unwrap()
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    // A body as it is, without the version header (2025-03-26): batches.
    let raw = |token: &str, body: String, headers: Vec<(&'static str, &'static str)>| {
        let (router, checker) = (router.clone(), checker.clone());
        let token = token.to_string();
        async move {
            let mut request = Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("host", "example.com")
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header("authorization", format!("Bearer {token}"));
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let mut request = request.body(Body::from(body)).unwrap();
            request.extensions_mut().insert(TestChecker(checker));
            let response = tokio::spawn(router.oneshot(request))
                .await
                .unwrap()
                .unwrap();
            let status = response.status();
            let content_type = response
                .headers()
                .get("content-type")
                .map(|v| v.to_str().unwrap().to_string())
                .unwrap_or_default();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (
                status,
                content_type,
                String::from_utf8(bytes.to_vec()).unwrap(),
            )
        }
    };
    let names = |body: &Value| -> Vec<String> {
        body["result"]["tools"]
            .as_array()
            .unwrap_or(&Vec::new())
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };

    // MCP is off for the integration until the bedrijfsbeheerder says so.
    let (status, body) = call(&read_key, "tools/list", json!({}), true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["data"]["code"], "mcp_not_enabled");
    set_mcp(&pool, integration, true, false).await;

    // The legacy handshake, and ping.
    let (status, body) = call(
        &read_key,
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {},
               "clientInfo": {"name": "test", "version": "1"}}),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["protocolVersion"], "2025-06-18");
    let (status, body) = call(&read_key, "ping", json!({}), false).await;
    assert_eq!(
        (status, body["result"].clone()),
        (StatusCode::OK, json!({}))
    );
    let (status, body) = call(&read_key, "server/discover", json!({}), true).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["supportedVersions"][0], "2026-07-28");

    // The read key: its read tools only.
    let (status, body) = call(&read_key, "tools/list", json!({}), true).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        names(&body),
        ["customers_list", "customers_get", "approvals_get"]
    );
    assert_eq!(body["result"]["resultType"], "complete");
    let (_, body) = call(
        &read_key,
        "tools/call",
        json!({"name": "customers_list", "arguments": {"page_size": 10}}),
        true,
    )
    .await;
    assert_eq!(body["result"]["isError"], false, "{body}");
    assert!(body["result"]["structuredContent"]["data"].is_array());

    // A batch (2025-03-26): each request on its own, through the same
    // checks; initialize may not be in one; a notification gets no answer.
    let rpc = |id: i64, method: &str, params: Value| json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let batch = json!([
        rpc(901, "tools/list", json!({})),
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        rpc(902, "tools/call", json!({"name": "customers_list", "arguments": {}})),
        rpc(903, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}})),
        rpc(904, "tools/call", json!({"name": "customers_create", "arguments": {"body": customer("Batch BV")}})),
    ]);
    let (status, _, text) = raw(&read_key, batch.to_string(), vec![]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let answers: Vec<Value> = serde_json::from_str(&text).unwrap();
    let ids: Vec<i64> = answers.iter().map(|a| a["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, [901, 902, 903, 904]);
    assert_eq!(
        names(&answers[0]),
        ["customers_list", "customers_get", "approvals_get"]
    );
    assert_eq!(answers[1]["result"]["isError"], false, "{text}");
    assert_eq!(
        answers[2]["error"]["code"],
        obvia_mcp::protocol::INVALID_REQUEST
    );
    assert_eq!(
        answers[3]["error"]["data"]["reason"],
        "write_tools_disabled"
    );
    let too_many = Value::Array((0..21).map(|i| rpc(i, "ping", json!({}))).collect());
    let (status, _, _) = raw(&read_key, too_many.to_string(), vec![]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = raw(
        &read_key,
        json!([rpc(1, "ping", json!({}))]).to_string(),
        vec![("mcp-protocol-version", "2025-06-18")],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A page larger than the cap cannot be asked for through q.
    for q in [
        "paging:1-1000",
        "xpaging:1-100000",
        "filtering:name-|x paging:1-100000|",
    ] {
        let (_, body) = call(
            &read_key,
            "tools/call",
            json!({"name": "customers_list", "arguments": {"q": q}}),
            true,
        )
        .await;
        assert_eq!(body["result"]["isError"], true, "{q}: {body}");
    }
    // subscriptions/listen (2026-07-28): acknowledged without notification
    // types and closed at once, as one short stream.
    let listen = json!({
        "jsonrpc": "2.0", "id": 77, "method": "subscriptions/listen",
        "params": {
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
            },
            "notifications": {"toolsListChanged": true},
        },
    });
    let (status, content_type, text) = raw(
        &read_key,
        listen.to_string(),
        vec![
            ("mcp-protocol-version", "2026-07-28"),
            ("mcp-method", "subscriptions/listen"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(content_type, "text/event-stream");
    let events: Vec<Value> = text
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .map(|d| serde_json::from_str(d).unwrap())
        .collect();
    assert_eq!(
        events[0]["method"],
        "notifications/subscriptions/acknowledged"
    );
    assert_eq!(events[0]["params"]["notifications"], json!({}));
    assert_eq!(events[1]["id"], 77);
    assert_eq!(events[1]["result"]["resultType"], "complete");

    // The write tools are off: not listed, and refused as unknown.
    let (_, body) = call(&write_key, "tools/list", json!({}), true).await;
    assert_eq!(
        names(&body),
        ["customers_list", "customers_get", "approvals_get"]
    );
    let create = json!({"name": "customers_create",
                        "arguments": {"body": customer("Klant MCP BV"), "idempotency_key": "mcp-test-1"}});
    let (_, body) = call(&write_key, "tools/call", create.clone(), true).await;
    assert_eq!(
        body["error"]["code"],
        obvia_mcp::protocol::INVALID_PARAMS,
        "{body}"
    );
    assert_eq!(body["error"]["data"]["reason"], "write_tools_disabled");
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Klant MCP BV'"
        )
        .await,
        0
    );

    // On: the write key creates the contact once, a retry is replayed.
    set_mcp(&pool, integration, true, true).await;
    let (_, body) = call(&write_key, "tools/list", json!({}), true).await;
    assert_eq!(
        names(&body),
        [
            "customers_list",
            "customers_get",
            "customers_create",
            "approvals_get"
        ]
    );
    let (_, body) = call(&write_key, "tools/call", create.clone(), true).await;
    assert_eq!(body["result"]["isError"], false, "{body}");
    assert_eq!(body["result"]["_meta"]["obvia/httpStatus"], 201);
    assert_eq!(body["result"]["_meta"]["obvia/idempotentReplayed"], false);
    let id = body["result"]["structuredContent"]["data"]["id"].clone();
    let (_, again) = call(&write_key, "tools/call", create.clone(), false).await;
    assert_eq!(
        again["result"]["_meta"]["obvia/idempotentReplayed"], true,
        "{again}"
    );
    assert_eq!(again["result"]["structuredContent"]["data"]["id"], id);
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Klant MCP BV'"
        )
        .await,
        1
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM access_audit WHERE event = 'mcp_tool_call'
               AND actor_kind = 'integration' AND detail->>'channel' = 'mcp'
               AND detail->>'tool' = 'customers_create'"
        )
        .await,
        2
    );
    let (_, body) = call(
        &read_key,
        "tools/call",
        json!({"name": "customers_list", "arguments": {}}),
        true,
    )
    .await;
    assert!(
        body["result"]["content"][1]["text"]
            .as_str()
            .is_some_and(|t| t.contains("Klant MCP BV")),
        "{body}"
    );

    // A batch with the same write twice under one idempotency key: it
    // runs once, the second is replayed.
    let mut batch_customer = customer("Batch BV");
    batch_customer["email"] = json!("batch@batch.example");
    let create = |id: i64| {
        rpc(
            id,
            "tools/call",
            json!({"name": "customers_create",
            "arguments": {"body": batch_customer.clone(), "idempotency_key": "mcp-batch-1"}}),
        )
    };
    let (status, _, text) = raw(
        &write_key,
        json!([create(1), create(2)]).to_string(),
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let answers: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(
        answers[0]["result"]["_meta"]["obvia/idempotentReplayed"], false,
        "{text}"
    );
    assert_eq!(
        answers[1]["result"]["_meta"]["obvia/idempotentReplayed"], true,
        "{text}"
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Batch BV'"
        )
        .await,
        1
    );

    // A key without the scope: the route refuses, and the audit log names
    // the channel.
    let (_, body) = call(
        &read_key,
        "tools/call",
        json!({"name": "customers_create", "arguments": {"body": customer("Niet BV")}}),
        true,
    )
    .await;
    assert_eq!(body["result"]["isError"], true, "{body}");
    assert_eq!(body["result"]["structuredContent"]["status"], 403);
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM access_audit WHERE event = 'denied'
               AND detail->>'channel' = 'mcp' AND detail->>'permission' = 'contacts:create'"
        )
        .await,
        1
    );

    // The app off for the company.
    sqlx::query("UPDATE company_modules SET active = false WHERE module = 'mcp'")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(&read_key, "tools/list", json!({}), true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["data"]["code"], "module_inactive");
    sqlx::query("UPDATE company_modules SET active = true WHERE module = 'mcp'")
        .execute(&pool)
        .await
        .unwrap();

    // A revoked key.
    sqlx::query("UPDATE api_keys SET revoked_at = now(), revoked_by_id = $2 WHERE id = $1")
        .bind(read_id)
        .bind(ADMIN)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(&read_key, "tools/list", json!({}), true).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&write_key, "tools/list", json!({}), true).await;
    assert_eq!(status, StatusCode::OK);
    pool.close().await;
}
