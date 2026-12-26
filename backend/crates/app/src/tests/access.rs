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
//!   OBVIA_UPDATE_PERMISSIONS=1 cargo test -p obvia-app --lib tests::access::
//!
//! and review the difference with `git diff backend/testing/permissions.txt`.

use obvia::access::layer::Probe;
use obvia::access::*;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use obvia::common::config::tests::test_app_config_builder;
use obvia::common::handler::tests::generate_valid_jwt;
use obvia::common::tests::MockAppState;
use pretty_assertions::assert_eq;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

const UPDATE: &str = "OBVIA_UPDATE_PERMISSIONS";

/// The `backend` folder: the workspace root.
fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The source folders of every crate of the workspace.
fn source_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![manifest().join("src")];
    let mut crates: Vec<PathBuf> = std::fs::read_dir(manifest().join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    crates.sort();
    dirs.extend(crates);
    dirs
}

/// Method and path of every operation in the OpenAPI document.
pub(crate) fn operations() -> Vec<(String, String)> {
    let document = serde_json::to_value(crate::api_doc()).unwrap();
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
pub(crate) fn app() -> Router {
    let mut state = MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    Router::new().nest("/api", crate::api_routes(Arc::new(state)))
}

/// The permission the route declares, or why there is none.
pub(crate) async fn declared(app: &Router, method: &str, path: &str) -> Result<Permission, String> {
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
        "the permissions of the routes changed; if intended, run {UPDATE}=1 cargo test -p obvia-app --lib \
         tests::access:: and review git diff {}",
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
                if let Permission::Grant(module, action)
                | Permission::InNamedCompany(module, action) = permission
                {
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

    // The table and the modules with routes are those of the full build.
    if !cfg!(feature = "full") {
        return;
    }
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

/// Routes outside the OpenAPI document on purpose: the MCP endpoint
/// (JSON-RPC, `docs/mcp.md`), served at `/mcp` outside `/api` (the source
/// reader gives every route the `/api` prefix). It has no permission of its
/// own: each tool call is a request to an operation of `/api/v1` through
/// that route's permission layer (`tests::mcp`).
const OUTSIDE_THE_DOCUMENT: &[(&str, &str)] = &[("post", "/api/mcp"), ("post", "/api/mcp/")];

/// A route missing from the OpenAPI document would escape the test above:
/// the routes in the source (method and path) must be the operations. The
/// source holds the routes of every build; in a build without some modules
/// or features (ADR 0017), a route of the source that the document leaves
/// out must not be served either, so the routes and the document agree in
/// each build.
#[tokio::test]
async fn every_route_in_the_source_is_in_the_api_document() {
    let mut in_source = BTreeSet::new();
    for dir in source_dirs() {
        let routes = crate::tests::route_source::routes_in(&dir)
            .unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
        for route in routes {
            assert!(in_source.insert(route.clone()), "{route:?} twice");
        }
    }
    for (method, path) in OUTSIDE_THE_DOCUMENT {
        in_source.remove(&(method.to_string(), path.to_string()));
    }
    let documented: BTreeSet<(String, String)> = operations().into_iter().collect();
    let not_in_source: Vec<_> = documented.difference(&in_source).collect();
    assert!(
        not_in_source.is_empty(),
        "operations without a route in the source: {not_in_source:?}"
    );
    let undocumented: Vec<_> = in_source.difference(&documented).collect();
    if cfg!(feature = "full") {
        assert!(
            undocumented.is_empty(),
            "routes not in the OpenAPI document: {undocumented:?}"
        );
    }
    let app = app();
    let mut served = Vec::new();
    for (method, path) in undocumented {
        if served_by(&app, method, path).await {
            served.push(format!("{method} {path}"));
        }
    }
    assert!(
        served.is_empty(),
        "routes served but not in the OpenAPI document of this build:\n{}",
        served.join("\n")
    );
}

/// Whether the router has the route: axum answers 404 (no path) or 405
/// (the path, but not this method) to a route it does not have.
async fn served_by(app: &Router, method: &str, path: &str) -> bool {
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
    match tokio::spawn(app.clone().oneshot(request)).await {
        // The handler ran (and its mocks panicked): served.
        Err(_) => true,
        Ok(response) => !matches!(
            response.unwrap().status(),
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
        ),
    }
}

/// The test above sees a route left out of a build: the Intervat XML files
/// are served exactly in the builds with `be-intervat`.
#[tokio::test]
async fn the_intervat_files_are_served_only_with_be_intervat() {
    let app = app();
    for path in [
        "/api/vat_returns/xml",
        "/api/vat_listings/clients_xml",
        "/api/vat_listings/intra_xml",
    ] {
        assert_eq!(
            served_by(&app, "get", path).await,
            cfg!(feature = "be-intervat"),
            "{path}"
        );
        assert_eq!(
            operations().contains(&("get".to_string(), path.to_string())),
            cfg!(feature = "be-intervat"),
            "{path}"
        );
    }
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
    assert_eq!(modules.len(), 38);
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
