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

//! The route test of `docs/access-control.md`: every route of the API
//! declares a permission from the catalogue, and the table of route and
//! permission is compared with `backend/testing/permissions.txt`.
//!
//! To write the table again after an intended change:
//!
//!   OBVIA_UPDATE_PERMISSIONS=1 cargo test --lib access::
//!
//! and review the difference with `git diff backend/testing/permissions.txt`.

use super::layer::{Probe, would_refuse};
use super::*;
use crate::common::api_docs::ApiDoc;
use crate::common::config::tests::test_app_config_builder;
use crate::common::handler::tests::generate_valid_jwt;
use crate::common::tests::MockAppState;
use crate::manager::auth::dto::claims::Claims;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use pretty_assertions::assert_eq;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

const UPDATE: &str = "OBVIA_UPDATE_PERMISSIONS";

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Method and path of every operation in the OpenAPI document.
fn operations() -> Vec<(String, String)> {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut operations = Vec::new();
    for (path, item) in document["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            operations.push((method.clone(), path.clone()));
        }
    }
    operations.sort();
    operations
}

/// The full API router. `require_feature` lets a probe through whatever the
/// pack, so no company data is needed.
fn app() -> Router {
    let mut state = MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    Router::new().nest("/api", crate::common::init::api_routes(Arc::new(state)))
}

/// The permission the route declares, or why there is none.
async fn declared(app: &Router, method: &str, path: &str) -> Result<Permission, String> {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.to_uppercase().as_bytes()).unwrap())
        .uri(path)
        .header(
            "Authorization",
            format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
        )
        .body(Body::empty())
        .unwrap();
    request.extensions_mut().insert(Probe);
    // A route without the layer runs its handler, whose mocks may panic.
    let response = tokio::spawn(app.clone().oneshot(request))
        .await
        .map_err(|_| "no permission (the handler ran)".to_string())?
        .unwrap();
    match response.extensions().get::<Permission>() {
        Some(permission) if response.status() == StatusCode::NO_CONTENT => Ok(*permission),
        _ => Err(format!("no permission (status {})", response.status())),
    }
}

fn compare_or_write(file: &Path, actual: &str) {
    if std::env::var_os(UPDATE).is_some() {
        std::fs::write(file, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(file).unwrap_or_default();
    assert_eq!(
        expected,
        actual,
        "the permissions of the routes changed; if intended, run {UPDATE}=1 cargo test --lib \
         access:: and review git diff {}",
        file.display()
    );
}

#[tokio::test]
async fn every_route_declares_a_permission_from_the_catalogue() {
    let app = app();
    let public: BTreeSet<(String, String)> = PUBLIC_ROUTES
        .iter()
        .map(|(m, p)| (m.to_string(), p.to_string()))
        .collect();
    let operations = operations();
    for route in &public {
        assert!(
            operations.contains(route),
            "public route not in the API: {route:?}"
        );
    }

    let mut missing = Vec::new();
    let mut table = String::new();
    let mut modules = BTreeSet::new();
    for (method, path) in &operations {
        if public.contains(&(method.clone(), path.clone())) {
            continue;
        }
        match declared(&app, method, path).await {
            Ok(permission) => {
                if let Permission::Grant(module, action) = permission {
                    assert!(
                        in_catalogue(module, action),
                        "{method} {path}: {permission} is not in the catalogue"
                    );
                    modules.insert(module);
                }
                table.push_str(&format!(
                    "{:<6} {path} {permission}\n",
                    method.to_uppercase()
                ));
            }
            Err(why) => missing.push(format!("{method} {path}: {why}")),
        }
    }
    assert!(
        missing.is_empty(),
        "routes without a permission:\n{}",
        missing.join("\n")
    );

    for (module, _) in CATALOGUE {
        assert_eq!(
            modules.contains(module),
            !MODULES_WITHOUT_ROUTES_YET.contains(module),
            "{} has routes: {}",
            module.key(),
            modules.contains(module)
        );
    }

    compare_or_write(&manifest().join("testing/permissions.txt"), &table);
}

/// A route missing from the OpenAPI document would escape the test above:
/// the routes in the source (method and path) must be the operations.
#[test]
fn every_route_in_the_source_is_in_the_api_document() {
    let in_source = super::route_source::routes_in(&manifest().join("src"))
        .unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    let documented: BTreeSet<(String, String)> = operations().into_iter().collect();
    let undocumented: Vec<_> = in_source.difference(&documented).collect();
    let not_in_source: Vec<_> = documented.difference(&in_source).collect();
    assert!(
        undocumented.is_empty() && not_in_source.is_empty(),
        "routes not in the OpenAPI document: {undocumented:?}\n\
         operations without a route in the source: {not_in_source:?}"
    );
}

#[test]
fn catalogue_lists_each_module_once_and_each_action_once() {
    let mut modules = BTreeSet::new();
    for (module, actions) in CATALOGUE {
        assert!(modules.insert(module.key()), "{} twice", module.key());
        let unique: BTreeSet<_> = actions.iter().collect();
        assert_eq!(unique.len(), actions.len(), "{}", module.key());
        assert!(!actions.is_empty(), "{}", module.key());
    }
    assert_eq!(modules.len(), 26);
    for module in MODULES_WITHOUT_ROUTES_YET {
        assert!(modules.contains(module.key()));
    }
}

#[test]
fn permissions_read_as_module_and_action() {
    assert_eq!(
        Permission::Grant(Module::VatReturns, Action::Close).to_string(),
        "vat_returns:close"
    );
    assert_eq!(Permission::SelfService.to_string(), "self");
    assert!(in_catalogue(Module::Fiches28150, Action::File));
    assert!(!in_catalogue(Module::YearEnd, Action::Post));
}

fn claims(active_tenant: Option<Uuid>) -> Claims {
    let token = generate_valid_jwt(None, active_tenant);
    let config = test_app_config_builder().build().unwrap();
    let auth = config.auth();
    Claims::from_token(
        &token,
        auth.jwt_secret().as_bytes(),
        auth.jwt_issuer(),
        &format!("{}-api", auth.jwt_audience()),
    )
    .unwrap()
}

#[test]
fn report_mode_would_refuse_only_without_login_or_company() {
    let grant = Permission::Grant(Module::JournalEntries, Action::Post);
    let with_company = claims(Some(Uuid::now_v7()));
    let without_company = claims(None);
    assert_eq!(would_refuse(None, grant), Some("not logged in"));
    assert_eq!(would_refuse(Some(&with_company), grant), None);
    assert_eq!(
        would_refuse(Some(&without_company), grant),
        Some("no active company")
    );
    for permission in [Permission::Member, Permission::Derived] {
        assert!(would_refuse(Some(&without_company), permission).is_some());
    }
    for permission in [Permission::SelfService, Permission::Instance] {
        assert_eq!(would_refuse(Some(&without_company), permission), None);
    }
}

/// Report mode refuses nothing: a module route without an active company
/// (a would-be refusal) still runs its handler, which answers as before R0.
#[tokio::test]
async fn report_mode_runs_the_handler() {
    let response = app()
        .oneshot(
            Request::builder()
                .uri("/api/journal_entries/list")
                .header(
                    "Authorization",
                    format!("Bearer {}", generate_valid_jwt(None, None)),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        would_refuse(
            Some(&claims(None)),
            Permission::Grant(Module::JournalEntries, Action::View)
        )
        .is_some()
    );
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.extensions().get::<Permission>().is_none());
}

/// A company database where the user holds exactly these roles' rights,
/// set up or not.
struct Fixed(crate::access::roles::Granted, bool);

#[async_trait::async_trait]
impl crate::access::repository::AccessRepository for Fixed {
    async fn granted(
        &self,
        _user_id: Uuid,
    ) -> crate::common::error::RepositoryResult<crate::access::roles::Granted> {
        Ok(self.0.clone())
    }
    async fn prepare(
        &self,
        _company: &crate::access::repository::CompanyMembers,
    ) -> crate::common::error::RepositoryResult<crate::access::repository::PrepareReport> {
        Ok(Default::default())
    }
    async fn setup(
        &self,
    ) -> crate::common::error::RepositoryResult<Option<crate::access::repository::SetupState>> {
        Ok(Some(crate::access::repository::SetupState {
            complete: self.1,
            problems: Vec::new(),
        }))
    }
}

/// The log lines written while `f` runs.
#[derive(Clone, Default)]
struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Report mode by role: a boekhouder (no vat_returns:close) closing a VAT
/// period is logged as a would-be refusal with route, permission, user and
/// reason, and still reaches the handler; a role with the permission logs
/// nothing.
#[tokio::test]
async fn report_mode_logs_a_role_without_the_permission() {
    use crate::access::layer::with_access;
    use crate::access::roles::{Granted, standard_role};
    use axum::routing::post;

    let boekhouder = Granted {
        all: false,
        pairs: standard_role("boekhouder")
            .unwrap()
            .pairs()
            .into_iter()
            .map(|(m, a)| (m.key().to_string(), a.key().to_string()))
            .collect(),
    };
    let close = Permission::Grant(Module::VatReturns, Action::Close);
    let user = Uuid::now_v7();
    let tenant = Uuid::now_v7();
    let run = |granted: Granted, complete: bool| async move {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let app = Router::new().route(
            "/api/vat_returns/close",
            post(|| async { "closed" })
                .route_layer(with_access(close, Arc::new(Fixed(granted, complete)))),
        );
        let mut request = Request::builder()
            .method("POST")
            .uri("/api/vat_returns/close?period=secret")
            .body(Body::empty())
            .unwrap();
        let token = generate_valid_jwt(Some(user), Some(tenant));
        let config = test_app_config_builder().build().unwrap();
        let auth = config.auth();
        request.extensions_mut().insert(
            Claims::from_token(
                &token,
                auth.jwt_secret().as_bytes(),
                auth.jwt_issuer(),
                &format!("{}-api", auth.jwt_audience()),
            )
            .unwrap(),
        );
        let response = app.oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        (status, body, log)
    };

    let (status, body, log) = run(boekhouder.clone(), true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&body[..], b"closed");
    assert!(log.contains("access would be refused"), "{log}");
    assert!(log.contains("WARN"), "{log}");
    assert!(log.contains("permission=vat_returns:close"), "{log}");
    assert!(log.contains("route=\"/api/vat_returns/close\""), "{log}");
    assert!(log.contains(&format!("user=Some({user})")), "{log}");
    assert!(
        log.contains("reason=\"no role with the permission\""),
        "{log}"
    );
    assert!(!log.contains("secret"), "query string in the log: {log}");
    assert_eq!(log.lines().count(), 1, "{log}");

    let (status, _, log) = run(Granted::everything(), true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(log.is_empty(), "{log}");

    // A company whose roles are not set up: one error, not one per request.
    let (status, _, log) = run(boekhouder.clone(), false).await;
    assert_eq!(status, StatusCode::OK);
    assert!(log.contains("ERROR"), "{log}");
    assert!(log.contains("not set up"), "{log}");
    assert!(log.contains(&tenant.to_string()), "{log}");
    let (status, _, log) = run(boekhouder, false).await;
    assert_eq!(status, StatusCode::OK);
    assert!(log.is_empty(), "logged again: {log}");
}
