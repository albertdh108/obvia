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
use std::collections::{BTreeMap, BTreeSet};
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

/// The full API router for a member of a Belgian company (every feature of
/// a pack is present, so `require_feature` lets the probe through).
fn app() -> Router {
    let mut state = MockAppState::new();
    crate::countries::repository::tests::with_country(&mut state, Some("BE"));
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

/// Method routes written in the `routes.rs` files: `get(handler::…)`,
/// `.put(super::onboarding::…)` and the like.
fn count_method_routes(source: &str) -> usize {
    let mut count = 0;
    for method in ["get", "post", "put", "delete", "patch"] {
        let needle = format!("{method}(");
        let mut rest = source;
        while let Some(at) = rest.find(&needle) {
            let before = rest[..at].chars().next_back();
            let after = &rest[at + needle.len()..];
            if !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                && (after.starts_with("handler::") || after.starts_with("super::"))
            {
                count += 1;
            }
            rest = after;
        }
    }
    count
}

fn routes_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            routes_files(&path, files);
        } else if path.file_name().is_some_and(|name| name == "routes.rs") {
            files.push(path);
        }
    }
}

/// A route missing from the OpenAPI document would escape the test above.
#[test]
fn every_route_in_the_source_is_in_the_api_document() {
    let mut files = Vec::new();
    routes_files(&manifest().join("src"), &mut files);
    let per_file: BTreeMap<String, usize> = files
        .iter()
        .map(|file| {
            (
                file.display().to_string(),
                count_method_routes(&std::fs::read_to_string(file).unwrap()),
            )
        })
        .collect();
    let in_source: usize = per_file.values().sum();
    assert_eq!(in_source, operations().len(), "{per_file:#?}");
}

#[test]
fn count_method_routes_reads_chained_methods() {
    let source = r#".route("/a", get(handler::a::<A>).put(handler::b::<A>))
        .route("/b", post(super::onboarding::c::<A>))
        .route("/c", get(handler_like::d))"#;
    assert_eq!(count_method_routes(source), 3);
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
    assert_eq!(modules.len(), 25);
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

/// Report mode refuses nothing: without a company the handler still runs
/// (and answers as it did before R0).
#[tokio::test]
async fn report_mode_runs_the_handler() {
    let response = app()
        .oneshot(
            Request::builder()
                .uri("/api/users/get_claims")
                .header(
                    "Authorization",
                    format!("Bearer {}", generate_valid_jwt(None, None)),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.extensions().get::<Permission>().is_none());
}
