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

// The counts are checked in the full build only.
#![cfg_attr(not(feature = "full"), allow(dead_code))]

//! The integration API across the whole application: API keys against
//! every route (decision 32), the key layer, and version 1 (ADR 0018).

use crate::tests::access::{app, declared};
use crate::tests::enforce::{CompanyDb, checker, claims, grant, role, routes};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use obvia::access::check::{Refusal, TestChecker, check};
use obvia::access::roles::{Granted, catalogue_pairs};
use obvia::access::{Action, Module, Permission};
use obvia::integrations::{KeyGrant, forbidden_for_keys};
use pretty_assertions::assert_eq;
use serde_json::Value;
use std::collections::BTreeSet;
use tower::ServiceExt;
use uuid::Uuid;

fn key(integration: Uuid, scopes: &[(String, String)]) -> KeyGrant {
    KeyGrant {
        key_id: Uuid::now_v7(),
        integration_id: integration,
        name: "webshop".into(),
        scopes: scopes.iter().cloned().collect(),
    }
}

fn every_pair() -> Vec<(String, String)> {
    catalogue_pairs()
        .map(|(m, a)| (m.key().to_string(), a.key().to_string()))
        .collect()
}

/// A key whose scopes and roles hold every pair of the catalogue still
/// reaches no user, role, integration or company administration, no
/// two-factor, self-service or instance route, and no other company.
#[tokio::test]
async fn a_key_never_reaches_admin_routes_whatever_its_scopes() {
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let pairs = every_pair();
    let everything = Granted {
        all: false,
        pairs: pairs.iter().cloned().collect(),
    };
    // No membership in the main database: a key does not need one.
    let checker = checker(CompanyDb::new(everything), &[]);
    let claims = claims(integration, Some(tenant)).with_key(key(integration, &pairs));
    let (mut allowed, mut refused) = (0, 0);
    for (method, path, permission) in routes().await {
        let outcome = check(&checker, Some(&claims), permission).await;
        let expected = match permission {
            Permission::Grant(module, action) => !forbidden_for_keys(module, action),
            Permission::Member | Permission::Derived => true,
            _ => false,
        };
        assert_eq!(outcome.is_ok(), expected, "{method} {path} {permission}");
        if expected {
            allowed += 1;
            // The handler sees only the key's permissions.
            assert!(!outcome.unwrap().granted.all);
        } else {
            assert_eq!(
                outcome,
                Err(Refusal::Missing(permission)),
                "{method} {path}"
            );
            refused += 1;
        }
    }
    assert!(allowed > 0 && refused > 0);
    for path in [
        "/api/members/",
        "/api/roles/",
        "/api/integrations/",
        "/api/users/",
    ] {
        let any = routes()
            .await
            .into_iter()
            .filter(|(_, p, _)| p.starts_with(path))
            .count();
        assert!(any > 0 || !cfg!(feature = "full"), "{path}");
    }
}

/// An integration with the bedrijfsbeheerder role (never granted, but if
/// the database said so) gets nothing through a key.
#[tokio::test]
async fn a_key_of_an_integration_with_every_permission_is_refused() {
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let checker = checker(CompanyDb::new(Granted::everything()), &[]);
    let scopes = vec![("contacts".to_string(), "view".to_string())];
    let claims = claims(integration, Some(tenant)).with_key(key(integration, &scopes));
    let permission = Permission::Grant(Module::Contacts, Action::View);
    assert_eq!(
        check(&checker, Some(&claims), permission).await,
        Err(Refusal::Missing(permission))
    );
}

/// Every standard role an integration may hold, with a key scoped to
/// every pair: allowed exactly when the role holds it and keys may.
#[tokio::test]
async fn every_role_of_an_integration_against_every_route() {
    let routes = routes().await;
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let pairs = every_pair();
    for standard in obvia::access::roles::STANDARD_ROLES {
        if standard.all_permissions() {
            continue;
        }
        let granted = role(standard.key);
        let checker = checker(CompanyDb::new(granted.clone()), &[]);
        let claims = claims(integration, Some(tenant)).with_key(key(integration, &pairs));
        for (method, path, permission) in &routes {
            let Permission::Grant(module, action) = *permission else {
                continue;
            };
            let expected = granted.allows(*permission) && !forbidden_for_keys(module, action);
            let outcome = check(&checker, Some(&claims), *permission).await;
            assert_eq!(
                outcome.is_ok(),
                expected,
                "{} {method} {path}",
                standard.key
            );
        }
    }
}

/// The scopes narrow the roles: a key with contacts:view only cannot
/// create a contact, though its integration may.
#[tokio::test]
async fn scopes_narrow_the_roles_of_the_integration() {
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let checker = checker(
        CompanyDb::new(grant(&[("contacts", "view"), ("contacts", "create")])),
        &[],
    );
    let scopes = vec![("contacts".to_string(), "view".to_string())];
    let claims = claims(integration, Some(tenant)).with_key(key(integration, &scopes));
    let view = Permission::Grant(Module::Contacts, Action::View);
    let create = Permission::Grant(Module::Contacts, Action::Create);
    let access = check(&checker, Some(&claims), view).await.unwrap();
    assert!(access.allows(Module::Contacts, Action::View));
    assert!(!access.allows(Module::Contacts, Action::Create));
    assert_eq!(
        check(&checker, Some(&claims), create).await,
        Err(Refusal::Missing(create))
    );
    // A scope the roles lack gives nothing either.
    let quotes = Permission::Grant(Module::Quotes, Action::View);
    let claims = claims_with(integration, tenant, &[("quotes", "view")]);
    assert_eq!(
        check(&checker, Some(&claims), quotes).await,
        Err(Refusal::Missing(quotes))
    );
}

fn claims_with(
    integration: Uuid,
    tenant: Uuid,
    scopes: &[(&str, &str)],
) -> obvia::manager::auth::dto::claims::Claims {
    let scopes: Vec<(String, String)> = scopes
        .iter()
        .map(|(m, a)| (m.to_string(), a.to_string()))
        .collect();
    claims(integration, Some(tenant)).with_key(key(integration, &scopes))
}

/// A request as the key layer leaves it: the key's claims in the request.
async fn send_as_key(
    app: &Router,
    company: std::sync::Arc<CompanyDb>,
    method: &str,
    uri: &str,
    claims: obvia::manager::auth::dto::claims::Claims,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", "Bearer from-the-key-layer")
        .body(Body::empty())
        .unwrap();
    request.extensions_mut().insert(claims);
    request
        .extensions_mut()
        .insert(TestChecker(checker(company, &[])));
    let response = tokio::spawn(app.clone().oneshot(request))
        .await
        .expect("the handler ran")
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Through the routes: the permission layer refuses a key on the admin
/// routes and the self-service routes with 403, the handler never runs.
#[tokio::test]
async fn the_routes_refuse_keys_on_admin_and_self_service_routes() {
    let app = app();
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let pairs = every_pair();
    let company = CompanyDb::new(Granted {
        all: false,
        pairs: pairs.iter().cloned().collect(),
    });
    let mut checked = 0;
    for (method, path, permission) in routes().await {
        let refused = match permission {
            Permission::Grant(module, action) => forbidden_for_keys(module, action),
            Permission::Member | Permission::Derived => false,
            _ => true,
        };
        if !refused {
            continue;
        }
        let claims = claims(integration, Some(tenant)).with_key(key(integration, &pairs));
        let (status, body) =
            send_as_key(&app, company.clone(), &method.to_uppercase(), &path, claims).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(body["error"]["permission"], permission.to_string());
        checked += 1;
    }
    assert!(checked > 10);
}

/// The key layer of `/api/v1`: a malformed key or a key of an unknown
/// company gets 401 with one message, whatever the reason. Under `/api`
/// (the screens' routes) any key is refused with 403 before it is looked
/// up.
#[tokio::test]
async fn the_key_layer_refuses_unknown_and_malformed_keys() {
    use obvia::common::config::tests::test_app_config_builder;
    use obvia::common::error::RepositoryError;
    let mut state = obvia::common::tests::MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    state
        .expect_get_tenant_pool()
        .returning(|_| Err(RepositoryError::Custom("no such company".into())));
    let state = std::sync::Arc::new(state);
    let app = Router::new()
        .nest("/api/v1", crate::v1_routes(state.clone()))
        .nest("/api", crate::api_routes(state));
    let well_formed = obvia::integrations::keys::generate(Uuid::now_v7()).token;
    for (uri, status, code) in [
        (
            "/api/v1/customers/list",
            StatusCode::UNAUTHORIZED,
            "invalid_api_key",
        ),
        (
            "/api/customers/list",
            StatusCode::FORBIDDEN,
            "api_key_only_v1",
        ),
        (
            "/api/integrations/list",
            StatusCode::FORBIDDEN,
            "api_key_only_v1",
        ),
    ] {
        for token in ["obv_nonsense", well_formed.as_str()] {
            let request = Request::builder()
                .uri(uri)
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status, "{uri} {token}");
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["error"]["code"], code, "{uri}");
        }
    }
}

// ---------------------------------------------------------------------------
// Version 1 (ADR 0018)
// ---------------------------------------------------------------------------

fn v1_json() -> Value {
    serde_json::to_value(crate::api_doc_v1()).unwrap()
}

const SNAPSHOT: &str = "testing/openapi-v1.json";
const UPDATE: &str = "OBVIA_UPDATE_OPENAPI_V1";
/// CI points this at the snapshot of `main`, so a change that removes or
/// changes an operation of version 1 fails even when the snapshot of the
/// branch was rewritten.
const BASE: &str = "OBVIA_V1_BASE";

fn snapshot_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(SNAPSHOT)
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap();
    text.push('\n');
    text
}

#[test]
fn the_v1_document_matches_its_snapshot() {
    if !cfg!(feature = "full") {
        return;
    }
    let actual = pretty(&v1_json());
    let path = snapshot_path();
    if std::env::var_os(UPDATE).is_some() {
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        expected == actual,
        "the OpenAPI document of /api/v1 changed. Only additive changes are allowed \
         (docs/integrations.md, \"Versioning\"); if intended, run {UPDATE}=1 cargo test -p \
         obvia-app --lib tests::integrations:: and review git diff backend/{SNAPSHOT}"
    );
}

#[test]
fn v1_has_no_breaking_change() {
    if !cfg!(feature = "full") {
        return;
    }
    let base = match std::env::var_os(BASE) {
        Some(file) => match std::fs::read_to_string(&file) {
            Ok(text) => text,
            // The base branch has no snapshot yet.
            Err(_) => return,
        },
        None => std::fs::read_to_string(snapshot_path()).unwrap(),
    };
    let base: Value = serde_json::from_str(&base).unwrap();
    let found = obvia::integrations::v1::breaking_changes(&base, &v1_json());
    assert!(
        found.is_empty(),
        "breaking changes to /api/v1 (a new version is needed, docs/integrations.md):\n{}",
        found.join("\n")
    );
}

/// Every operation of version 1 exists in the full build, declares a
/// module permission, and is reached under `/api/v1` with that
/// permission; any other route answers 404 there.
#[tokio::test]
async fn v1_serves_its_routes_and_no_other() {
    let doc = serde_json::to_value(crate::api_doc()).unwrap();
    let mut state = obvia::common::tests::MockAppState::new();
    state.expect_config().return_const(
        obvia::common::config::tests::test_app_config_builder()
            .build()
            .unwrap(),
    );
    let state = std::sync::Arc::new(state);
    let v1 = Router::new().nest("/api/v1", crate::v1_routes(state.clone()));
    let api = app();
    let mut served = 0;
    for (method, path) in obvia::integrations::v1::PUBLIC_V1 {
        let full = format!("/api{path}");
        if doc["paths"]
            .get(&full)
            .and_then(|i| i.get(*method))
            .is_none()
        {
            // A reduced build lacks the routes of the modules left out.
            let full_build = cfg!(feature = "full");
            assert!(!full_build, "{method} {path} is not in the API");
            continue;
        }
        let under_api = declared(&api, method, &full).await.unwrap();
        let under_v1 = declared(&v1, method, &format!("/api/v1{path}"))
            .await
            .unwrap();
        assert_eq!(under_api, under_v1, "{method} {path}");
        assert!(matches!(under_v1, Permission::Grant(..)), "{method} {path}");
        served += 1;
    }
    assert!(served > 0);
    for (method, path) in [("GET", "/roles/list"), ("POST", "/integrations/create")] {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    obvia::common::handler::tests::generate_valid_jwt(None, Some(Uuid::now_v7()))
                ),
            )
            .body(Body::empty())
            .unwrap();
        let response = v1.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
    // The document served is the one of the snapshot test.
    let request = Request::builder()
        .uri("/api/v1/openapi.json")
        .body(Body::empty())
        .unwrap();
    let response = crate::docs_routes().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let served: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(served, v1_json());
    let paths: BTreeSet<String> = v1_json()["paths"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert!(paths.iter().all(|p| p.starts_with("/api/v1/")));
}

// ---------------------------------------------------------------------------
// Idempotency (docs/integrations.md)
// ---------------------------------------------------------------------------

/// The idempotency layer is in front of the create routes of contacts,
/// quotes, sales orders and invoices under `/api/v1` (a malformed key is
/// refused before anything runs), and not under `/api`, where no response
/// is ever stored. The layer itself is
/// tested on a company database (`obvia::integrations::idempotency`) and
/// in the E2E suite.
#[tokio::test]
async fn the_create_routes_pass_the_idempotency_layer() {
    use obvia::common::config::tests::test_app_config_builder;
    let state = std::sync::Arc::new({
        let mut state = obvia::common::tests::MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        state
    });
    let app = Router::new()
        .nest("/api/v1", crate::v1_routes(state.clone()))
        .nest("/api", crate::api_routes(state));
    let full_build = cfg!(feature = "full");
    for path in [
        "/customers/create",
        "/quotes/create",
        "/sales_orders/create",
        "/invoices/create",
    ] {
        for prefix in ["/api", "/api/v1"] {
            let request = Request::builder()
                .method("POST")
                .uri(format!("{prefix}{path}"))
                .header("Idempotency-Key", "not valid")
                .header("Content-Type", "application/json")
                .body(Body::from("{}"))
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            if !full_build && response.status() == StatusCode::NOT_FOUND {
                continue;
            }
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            if prefix == "/api/v1" {
                assert_eq!(status, StatusCode::BAD_REQUEST, "{prefix}{path}");
                assert_eq!(body["error"]["code"], "invalid_idempotency_key");
            } else {
                assert_ne!(
                    body["error"]["code"], "invalid_idempotency_key",
                    "{prefix}{path}"
                );
            }
        }
    }
}
