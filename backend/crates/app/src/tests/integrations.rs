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

pub(crate) fn key(integration: Uuid, scopes: &[(String, String)]) -> KeyGrant {
    KeyGrant {
        key_id: Uuid::now_v7(),
        integration_id: integration,
        name: "webshop".into(),
        scopes: scopes.iter().cloned().collect(),
        channel: obvia::integrations::Channel::Api,
    }
}

pub(crate) fn every_pair() -> Vec<(String, String)> {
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
pub(crate) async fn send_as_key(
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
        // The routes of the integrations module are not in every build.
        if uri.starts_with("/api/integrations/") && !cfg!(feature = "integrations") {
            continue;
        }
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
        // Set by testing/builds/v1_baseline.sh only when a baseline exists:
        // then it must be read.
        Some(file) => std::fs::read_to_string(&file)
            .unwrap_or_else(|e| panic!("the baseline {file:?} cannot be read: {e}")),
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
        // A module permission, or an operation on the key's own records
        // (its handler restricts it to them).
        assert!(
            matches!(under_v1, Permission::Grant(..))
                || *path == obvia::integrations::approval::STATUS_PATH,
            "{method} {path}"
        );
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

// ---------------------------------------------------------------------------
// The pilot of issue 10: one operation through every build and company
// state (docs/integrations.md, "Why a published operation is not access")
// ---------------------------------------------------------------------------

const PILOT: &str = "/purchase_orders/list";

/// The expectation of the pilot, from the build alone: neither the router
/// nor the OpenAPI document decides it, so leaving the module out of both
/// in the same way still fails.
fn pilot_built() -> bool {
    cfg!(feature = "purchase-orders")
}

/// A key in front of the pilot's router: claims as the key layer leaves
/// them, the company `company` behind the checker. The database is not in
/// this test, so a request that passes every check reaches the handler,
/// which answers that the company database is not there.
async fn pilot_send(
    v1: &Router,
    company: std::sync::Arc<CompanyDb>,
    scopes: &[(&str, &str)],
) -> (StatusCode, Value) {
    let (integration, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let claims = claims_with(integration, tenant, scopes);
    send_as_key(v1, company, "GET", &format!("/api/v1{PILOT}"), claims).await
}

pub(crate) fn pilot_v1() -> Router {
    use obvia::common::config::tests::test_app_config_builder;
    use obvia::common::error::RepositoryError;
    let mut state = obvia::common::tests::MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    state.expect_get_tenant_pool().returning(|_| {
        Err(RepositoryError::Custom(
            "no company database in this test".into(),
        ))
    });
    // The handler reports the missing database to the administrator.
    state.expect_send().returning(|_| Ok(None));
    Router::new().nest("/api/v1", crate::v1_routes(std::sync::Arc::new(state)))
}

/// Past the gate, the permission and the key: the handler ran and found
/// no company database (this test has none), so it answers 500.
fn passed(status: StatusCode, body: &Value) -> bool {
    status == StatusCode::INTERNAL_SERVER_ERROR && body["error"]["code"] != "module_inactive"
}

/// `GET /api/v1/purchase_orders/list` in this build (CI runs it in the core
/// build, in core plus purchase orders without integrations, and in the
/// full build):
///
/// | Build and company state | Expected |
/// |---|---|
/// | without purchase orders | 404, absent from both OpenAPI documents |
/// | with purchase orders, off in A, on in B | A 404 `module_inactive`, B passes; the documents do not change |
/// | integrations not built, or off for A | A's key 401 (`keys::verify`); a user token passes |
/// | key without the read scope | 403; with the scope it passes |
///
/// The listing of B's orders only, a real key, and deactivation and
/// reactivation keeping the data: `pilot_on_two_company_databases`.
#[tokio::test]
async fn pilot_matrix() {
    crate::register_hooks();
    let built = pilot_built();
    assert!(
        obvia::integrations::v1::PUBLIC_V1.contains(&("get", PILOT)),
        "the pilot is a frozen operation"
    );
    // The documents.
    let full = serde_json::to_value(crate::api_doc()).unwrap();
    let in_api = full["paths"]
        .get(format!("/api{PILOT}"))
        .and_then(|i| i.get("get"))
        .is_some();
    let in_v1 = v1_json()["paths"]
        .get(format!("/api/v1{PILOT}"))
        .and_then(|i| i.get("get"))
        .is_some();
    assert_eq!((in_api, in_v1), (built, built), "the OpenAPI documents");
    // The routers.
    let v1 = pilot_v1();
    let view = Permission::Grant(Module::PurchaseOrders, Action::View);
    let expected = if built { Ok(view) } else { Err(()) };
    for (router, path) in [
        (&app(), format!("/api{PILOT}")),
        (&v1, format!("/api/v1{PILOT}")),
    ] {
        let found = declared(router, "get", &path).await.map_err(|_| ());
        assert_eq!(found, expected, "{path}");
    }
    let grant_view = || grant(&[("purchase_orders", "view")]);
    let scope = [("purchase_orders", "view")];
    if !built {
        // Without the module the route is not there, whatever the company.
        let (status, _) = pilot_send(&v1, CompanyDb::new(grant_view()), &scope).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    } else {
        // Off in company A, on in company B.
        let (status, body) = pilot_send(
            &v1,
            CompanyDb::without(grant_view(), &["purchase_orders"]),
            &scope,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["error"]["code"], "module_inactive");
        let (status, body) = pilot_send(&v1, CompanyDb::new(grant_view()), &scope).await;
        assert!(passed(status, &body), "company B: {status} {body}");
        // The documents do not depend on a company.
        assert_eq!(serde_json::to_value(crate::api_doc()).unwrap(), full);
        // The scopes of the key.
        let (status, body) =
            pilot_send(&v1, CompanyDb::new(grant_view()), &[("contacts", "view")]).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["permission"], view.to_string());
        // A user token of company A, no key.
        let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
        let token = obvia::common::handler::tests::generate_valid_jwt(Some(user), Some(tenant));
        let (status, body) = crate::tests::enforce::send_token(
            &v1,
            checker(CompanyDb::new(grant_view()), &[(user, tenant)]),
            "GET",
            &format!("/api/v1{PILOT}"),
            &token,
            None,
        )
        .await;
        assert!(passed(status, &body), "user token: {status} {body}");
    }
    // The key itself: refused when the integrations module is not in the
    // build or is off for the company, whatever the operation.
    use obvia::integrations::keys::{KeyRow, hash, verify};
    let row = |module_active| KeyRow {
        id: Uuid::now_v7(),
        integration_id: Uuid::now_v7(),
        integration_name: "shop".into(),
        secret_hash: hash("s"),
        scopes: vec!["purchase_orders:view".into()],
        ip_allowlist: Vec::new(),
        expires_at: None,
        revoked_at: None,
        integration_active: true,
        module_active,
    };
    let ip = std::net::IpAddr::from([192, 0, 2, 1]);
    let now = chrono::Utc::now();
    let integrations_built = cfg!(feature = "integrations");
    assert_eq!(verify(&row(true), "s", ip, now).is_ok(), integrations_built);
    assert_eq!(
        verify(&row(false), "s", ip, now),
        Err(obvia::integrations::keys::Rejected::ModuleInactive)
    );
}

/// Every user is a member (the main database is not in the pilot).
#[cfg(all(feature = "purchase-orders", feature = "integrations"))]
struct AllMembers;

#[cfg(all(feature = "purchase-orders", feature = "integrations"))]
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
            created_by: PILOT_USER,
            members: Vec::new(),
        })
    }
}

#[cfg(all(feature = "purchase-orders", feature = "integrations"))]
const PILOT_USER: Uuid = Uuid::from_u128(0x5e);

/// One company of the pilot: a bedrijfsbeheerder, an integration with the
/// Aankoper role, one supplier and one order whose vendor reference names
/// the company. Returns a key with the read scope and one without.
#[cfg(all(feature = "purchase-orders", feature = "integrations"))]
async fn pilot_company(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> (String, String) {
    use obvia::access::repository::AccessRepository;
    let integration = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, email) VALUES ($1, 'user@example.com')")
        .bind(PILOT_USER)
        .execute(pool)
        .await
        .unwrap();
    pool.prepare(&obvia::access::repository::CompanyMembers {
        created_by: PILOT_USER,
        members: Vec::new(),
    })
    .await
    .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO user_roles (user_id, role_id)
           SELECT '{PILOT_USER}', id FROM roles WHERE key = 'bedrijfsbeheerder' ON CONFLICT DO NOTHING;
         INSERT INTO users (id, email, kind)
           VALUES ('{integration}', 'shop@integrations.invalid', 'integration');
         INSERT INTO integrations (id, name, created_by_id) VALUES ('{integration}', 'Shop', '{PILOT_USER}');
         INSERT INTO user_roles (user_id, role_id)
           SELECT '{integration}', id FROM roles WHERE key = 'aankoper';
         INSERT INTO customers (id, name, status, customer_type, is_customer, is_supplier, created_by_id)
           VALUES ('{integration}', 'Supplier {name}', 'active', 'legal', false, true, '{PILOT_USER}');
         INSERT INTO purchase_orders (number, year, supplier_id, order_date, planned_date,
                                      vendor_reference, currency_code, language, created_by_id)
           VALUES (1, 2027, '{integration}', '2027-01-04', '2027-01-11', 'order of {name}',
                   'EUR', 'nl', '{PILOT_USER}');"
    )))
    .execute(pool)
    .await
    .unwrap();
    let mut tokens = Vec::new();
    for scopes in ["{purchase_orders:view}", "{contacts:view}"] {
        let key = obvia::integrations::keys::generate(tenant);
        sqlx::query(
            "INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, created_by_id)
             VALUES ($1, 'pilot', $2, $3, $4::text[], $5)",
        )
        .bind(integration)
        .bind(&key.prefix)
        .bind(&key.hash)
        .bind(scopes)
        .bind(PILOT_USER)
        .execute(pool)
        .await
        .unwrap();
        tokens.push(key.token);
    }
    (tokens[0].clone(), tokens[1].clone())
}

#[cfg(all(feature = "purchase-orders", feature = "integrations"))]
async fn set_module(pool: &sqlx::PgPool, module: &str, active: bool) {
    sqlx::query(
        "INSERT INTO company_modules (module, active) VALUES ($1, $2)
         ON CONFLICT (module) DO UPDATE SET active = EXCLUDED.active",
    )
    .bind(module)
    .bind(active)
    .execute(pool)
    .await
    .unwrap();
}

/// The pilot on two real company databases (A and a copy, B), with real
/// keys through the key layer: each key lists only its own company's
/// orders; purchase orders off in A gives A 404 `module_inactive` and
/// leaves B alone, and switching it on again shows the same order;
/// integrations off in A refuses A's key with 401 while a user token of
/// A still lists; a key without the read scope gets 403.
#[cfg(all(feature = "purchase-orders", feature = "integrations"))]
#[tokio::test]
#[ignore = "needs a company database: backend/testing/db_tests.sh"]
async fn pilot_on_two_company_databases() {
    use obvia::common::config::tests::test_app_config_builder;
    use obvia::common::error::RepositoryError;
    use std::sync::Arc;
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::register_hooks();
    // Company B: a copy of A's empty database, made before A is opened.
    let (server, name_a) = url.rsplit_once('/').unwrap();
    let name_b = format!("{name_a}_b");
    let admin = sqlx::PgPool::connect(&format!("{server}/postgres"))
        .await
        .unwrap();
    for statement in [
        format!("DROP DATABASE IF EXISTS {name_b} WITH (FORCE)"),
        format!("CREATE DATABASE {name_b} TEMPLATE {name_a}"),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement))
            .execute(&admin)
            .await
            .unwrap();
    }
    let a = sqlx::PgPool::connect(&url).await.unwrap();
    let b = sqlx::PgPool::connect(&format!("{server}/{name_b}"))
        .await
        .unwrap();
    let (ta, tb) = (Uuid::now_v7(), Uuid::now_v7());
    let (key_a, key_a_contacts) = pilot_company(&a, ta, "A").await;
    let (key_b, _) = pilot_company(&b, tb, "B").await;

    let pools: Arc<Vec<(Uuid, sqlx::PgPool)>> = Arc::new(vec![(ta, a.clone()), (tb, b.clone())]);
    let mut state = obvia::common::tests::MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let found = pools.clone();
    state.expect_get_tenant_pool().returning(move |tenant| {
        found
            .iter()
            .find(|(id, _)| *id == tenant)
            .map(|(_, pool)| Arc::new(pool.clone()))
            .ok_or_else(|| RepositoryError::Custom("no such company".into()))
    });
    let v1 = Router::new().nest("/api/v1", crate::v1_routes(Arc::new(state)));
    let found = pools.clone();
    let checker = obvia::access::check::Checker {
        members: Arc::new(AllMembers),
        company: Arc::new(move |tenant| {
            found
                .iter()
                .find(|(id, _)| *id == tenant)
                .map(|(_, pool)| {
                    Arc::new(pool.clone())
                        as Arc<dyn obvia::access::repository::AccessRepository + Send + Sync>
                })
                .ok_or_else(|| RepositoryError::Custom("no such company".into()))
        }),
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
    };
    let list = |token: String| {
        let (v1, checker) = (v1.clone(), checker.clone());
        async move {
            let (status, body) = crate::tests::enforce::send_token(
                &v1,
                checker,
                "GET",
                &format!("/api/v1{PILOT}"),
                &token,
                None,
            )
            .await;
            let orders: Vec<String> = body["data"]
                .as_array()
                .map(|rows| {
                    rows.iter()
                        .map(|r| r["vendor_reference"].as_str().unwrap_or("?").to_string())
                        .collect()
                })
                .unwrap_or_default();
            (status, body["error"]["code"].clone(), orders)
        }
    };
    let ok = |orders: &[&str]| {
        (
            StatusCode::OK,
            Value::Null,
            orders.iter().map(|o| o.to_string()).collect::<Vec<_>>(),
        )
    };
    let user_a = obvia::common::handler::tests::generate_valid_jwt(Some(PILOT_USER), Some(ta));

    assert_eq!(list(key_a.clone()).await, ok(&["order of A"]));
    assert_eq!(list(key_b.clone()).await, ok(&["order of B"]));
    let (status, code, _) = list(key_a_contacts).await;
    assert_eq!((status, code), (StatusCode::FORBIDDEN, Value::Null));

    // Purchase orders off in A, on in B; on again keeps A's order.
    set_module(&a, "purchase_orders", false).await;
    let (status, code, _) = list(key_a.clone()).await;
    assert_eq!(
        (status, code),
        (StatusCode::NOT_FOUND, Value::from("module_inactive"))
    );
    assert_eq!(list(key_b.clone()).await, ok(&["order of B"]));
    set_module(&a, "purchase_orders", true).await;
    assert_eq!(list(key_a.clone()).await, ok(&["order of A"]));

    // Integrations off in A: A's key is refused, a user token is not.
    set_module(&a, "integrations", false).await;
    let (status, code, _) = list(key_a.clone()).await;
    assert_eq!(
        (status, code),
        (StatusCode::UNAUTHORIZED, Value::from("invalid_api_key"))
    );
    assert_eq!(list(user_a.clone()).await, ok(&["order of A"]));
    assert_eq!(list(key_b.clone()).await, ok(&["order of B"]));
    set_module(&a, "integrations", true).await;
    assert_eq!(list(key_a).await, ok(&["order of A"]));

    a.close().await;
    b.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE IF EXISTS {name_b} WITH (FORCE)"
    )))
    .execute(&admin)
    .await
    .unwrap();
}
