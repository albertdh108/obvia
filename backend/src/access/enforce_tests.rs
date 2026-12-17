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

//! Enforcement (R2): deny by default, membership per request, roles,
//! companies that are not set up, the audit of refusals, cross-tenant
//! requests and every standard role against every route.

use super::check::{
    Checker, NO_PERMISSION, NOT_A_MEMBER, NOT_SET_UP, Refusal, TestChecker, check_in,
};
use super::repository::{
    AccessRepository, CompanyMembers, MembershipRepository, PrepareReport, SetupState,
};
use super::roles::{BEDRIJFSBEHEERDER, Granted, LID_OVERGANG, STANDARD_ROLES, standard_role};
use super::tests::{app, declared, operations};
use super::{Action, Module, PUBLIC_ROUTES, Permission};
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::common::handler::tests::generate_valid_jwt;
use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use pretty_assertions::assert_eq;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use uuid::Uuid;

/// A company database with fixed roles for every user.
struct CompanyDb {
    granted: Granted,
    complete: Mutex<Option<bool>>,
    /// Whether running the setup again completes it.
    setup_heals: bool,
    prepares: AtomicUsize,
    denied: Mutex<Vec<Value>>,
}

impl CompanyDb {
    fn new(granted: Granted) -> Arc<Self> {
        Arc::new(CompanyDb {
            granted,
            complete: Mutex::new(Some(true)),
            setup_heals: false,
            prepares: AtomicUsize::new(0),
            denied: Mutex::new(Vec::new()),
        })
    }
    fn not_set_up(granted: Granted, setup_heals: bool) -> Arc<Self> {
        Arc::new(CompanyDb {
            granted,
            complete: Mutex::new(Some(false)),
            setup_heals,
            prepares: AtomicUsize::new(0),
            denied: Mutex::new(Vec::new()),
        })
    }
}

#[async_trait]
impl AccessRepository for CompanyDb {
    async fn granted(&self, _user_id: Uuid) -> RepositoryResult<Granted> {
        Ok(self.granted.clone())
    }
    async fn prepare(&self, _company: &CompanyMembers) -> RepositoryResult<PrepareReport> {
        self.prepares.fetch_add(1, Ordering::SeqCst);
        if self.setup_heals {
            *self.complete.lock().unwrap() = Some(true);
            Ok(PrepareReport::default())
        } else {
            Ok(PrepareReport {
                problems: vec!["a member has no role".into()],
                ..Default::default()
            })
        }
    }
    async fn setup(&self) -> RepositoryResult<Option<SetupState>> {
        Ok(self.complete.lock().unwrap().map(|complete| SetupState {
            complete,
            problems: Vec::new(),
        }))
    }
    async fn check(&self, _user_id: Uuid) -> RepositoryResult<(Granted, Option<bool>)> {
        Ok((self.granted.clone(), *self.complete.lock().unwrap()))
    }
    async fn record_denied(&self, _user_id: Uuid, detail: Value) -> RepositoryResult<()> {
        self.denied.lock().unwrap().push(detail);
        Ok(())
    }
}

/// The main database: who is an active member of which company.
struct Members(HashSet<(Uuid, Uuid)>, bool);

#[async_trait]
impl MembershipRepository for Members {
    async fn is_active_member(&self, user_id: Uuid, tenant_id: Uuid) -> RepositoryResult<bool> {
        if self.1 {
            return Err(RepositoryError::Custom("main database down".into()));
        }
        Ok(self.0.contains(&(user_id, tenant_id)))
    }
    async fn company_members(&self, _tenant_id: Uuid) -> RepositoryResult<CompanyMembers> {
        Ok(CompanyMembers {
            created_by: Uuid::nil(),
            members: Vec::new(),
        })
    }
}

fn checker(company: Arc<CompanyDb>, memberships: &[(Uuid, Uuid)]) -> Checker {
    Checker {
        members: Arc::new(Members(memberships.iter().copied().collect(), false)),
        company: Arc::new(move |_| Ok(company.clone() as Arc<dyn AccessRepository + Send + Sync>)),
    }
}

fn role(key: &str) -> Granted {
    let role = standard_role(key).unwrap();
    Granted {
        all: role.all_permissions(),
        pairs: role
            .pairs()
            .into_iter()
            .map(|(m, a)| (m.key().to_string(), a.key().to_string()))
            .collect(),
    }
}

/// Every route with its declared permission (the probe of the route test).
async fn routes() -> Vec<(String, String, Permission)> {
    let app = app();
    let mut routes = Vec::new();
    for (method, path) in operations() {
        if PUBLIC_ROUTES.contains(&(method.as_str(), path.as_str())) {
            continue;
        }
        let permission = declared(&app, &method, &path).await.unwrap();
        routes.push((method, path, permission));
    }
    routes
}

async fn send(
    app: &Router,
    checker: Checker,
    method: &str,
    uri: &str,
    user: Uuid,
    tenant: Option<Uuid>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(uri)
        .header(
            "Authorization",
            format!("Bearer {}", generate_valid_jwt(Some(user), tenant)),
        );
    if body.is_some() {
        request = request.header("Content-Type", "application/json");
    }
    let mut request = request
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    request.extensions_mut().insert(TestChecker(checker));
    // A handler that runs would call a mock without expectations and panic.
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

/// Deny by default: a member without roles gets 403 on every route with a
/// module permission, and its handler never runs.
#[tokio::test]
async fn a_member_without_roles_is_refused_every_module_route() {
    let app = app();
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let company = CompanyDb::new(Granted::default());
    let mut refused = 0;
    for (method, path, permission) in routes().await {
        if !matches!(permission, Permission::Grant(..)) {
            continue;
        }
        let (status, body) = send(
            &app,
            checker(company.clone(), &[(user, tenant)]),
            &method.to_uppercase(),
            &path,
            user,
            Some(tenant),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(body["error"]["message"], NO_PERMISSION, "{method} {path}");
        assert_eq!(body["error"]["permission"], permission.to_string());
        refused += 1;
    }
    assert_eq!(refused, 206);
}

/// Every standard role against every route: allowed exactly when the role
/// holds the permission.
#[tokio::test]
async fn every_standard_role_against_every_route() {
    let routes = routes().await;
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    for standard in STANDARD_ROLES {
        let granted = role(standard.key);
        let checker = checker(CompanyDb::new(granted.clone()), &[(user, tenant)]);
        for (method, path, permission) in &routes {
            let (Permission::Grant(module, action) | Permission::InNamedCompany(module, action)) =
                *permission
            else {
                continue;
            };
            let outcome = check_in(&checker, user, tenant, *permission).await;
            let expected = granted.allows(Permission::Grant(module, action));
            assert_eq!(
                outcome.is_ok(),
                expected,
                "{} {method} {path} {permission}",
                standard.key
            );
            if !expected {
                assert_eq!(outcome, Err(Refusal::Missing(*permission)));
            }
        }
    }
}

/// A sample per role, as the role table says.
#[tokio::test]
async fn sample_routes_per_role() {
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let allowed = |key: &str, module: Module, action: Action| {
        let checker = checker(CompanyDb::new(role(key)), &[(user, tenant)]);
        async move {
            check_in(&checker, user, tenant, Permission::Grant(module, action))
                .await
                .is_ok()
        }
    };
    use Action::*;
    use Module::*;
    for (key, module, action, expected) in [
        (BEDRIJFSBEHEERDER, Users, Administer, true),
        (BEDRIJFSBEHEERDER, Company, Administer, true),
        ("financieel_directeur", YearEnd, Close, true),
        ("financieel_directeur", Company, Administer, false),
        ("boekhouder", VatReturns, Update, true),
        ("boekhouder", VatReturns, Close, false),
        ("boekhouder", YearEnd, Close, false),
        ("verkoper", SalesInvoices, Post, true),
        ("verkoper", JournalEntries, Post, false),
        ("verkoper", StockReservations, Create, true),
        ("verkoper", Stock, Create, false),
        ("aankoper", PurchaseInvoices, Create, true),
        ("aankoper", PurchaseInvoices, Post, false),
        ("magazijnmedewerker", Stock, Update, true),
        ("magazijnmedewerker", SalesInvoices, Create, false),
        ("auditor", JournalEntries, Export, true),
        ("auditor", VatReturns, File, false),
        ("externe_accountant", VatReturns, Close, true),
        ("externe_accountant", JournalEntries, Post, false),
        (LID_OVERGANG, VatReturns, Close, true),
        (LID_OVERGANG, Company, Administer, false),
        (LID_OVERGANG, Users, Administer, false),
    ] {
        assert_eq!(
            allowed(key, module, action).await,
            expected,
            "{key} {}:{}",
            module.key(),
            action.key()
        );
    }
}

/// Owners keep everything; lid (overgang) is refused only the user and
/// company administration routes; nothing a non-administrator can call
/// changes roles (there is no such route yet: no users:administer route).
#[tokio::test]
async fn owners_keep_everything_and_lid_loses_only_administration() {
    let routes = routes().await;
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let owner = checker(CompanyDb::new(role(BEDRIJFSBEHEERDER)), &[(user, tenant)]);
    let lid = checker(CompanyDb::new(role(LID_OVERGANG)), &[(user, tenant)]);
    let mut lid_refused = Vec::new();
    for (method, path, permission) in &routes {
        if !matches!(
            permission,
            Permission::Grant(..) | Permission::InNamedCompany(..)
        ) {
            continue;
        }
        assert!(
            check_in(&owner, user, tenant, *permission).await.is_ok(),
            "{path}"
        );
        if check_in(&lid, user, tenant, *permission).await.is_err() {
            lid_refused.push(format!("{} {path}", method.to_uppercase()));
        }
    }
    assert_eq!(
        lid_refused,
        [
            "POST /api/onboarding",
            "POST /api/onboarding/confirm",
            "POST /api/tenants/delete",
            "PUT /api/invoicing_settings/update",
            "PUT /api/owner_profile/update",
        ]
    );
    // Escalation: no route grants roles yet; nobody but a holder of
    // users:administer could reach one.
    assert!(routes.iter().all(|(_, _, p)| !matches!(
        p,
        Permission::Grant(Module::Users, _) | Permission::InNamedCompany(Module::Users, _)
    )));
    for standard in STANDARD_ROLES.iter().filter(|r| r.key != BEDRIJFSBEHEERDER) {
        assert!(
            !role(standard.key).allows(Permission::Grant(Module::Users, Action::Administer)),
            "{}",
            standard.key
        );
    }
}

/// A token for company A does not reach company B, nor a company the user
/// left; the systeembeheerder flag gives no access without membership
/// (the check reads only the membership and the roles).
#[tokio::test]
async fn cross_tenant_requests_are_refused() {
    let app = app();
    let (user, a, b) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let owner_in_a = || checker(CompanyDb::new(role(BEDRIJFSBEHEERDER)), &[(user, a)]);
    // Active company B, member of A only.
    let (status, body) = send(
        &app,
        owner_in_a(),
        "GET",
        "/api/customers/list",
        user,
        Some(b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["message"], NOT_A_MEMBER);
    // Delete by name: B named while A is active.
    let (status, body) = send(
        &app,
        owner_in_a(),
        "POST",
        "/api/tenants/delete",
        user,
        Some(a),
        Some(serde_json::json!({"uuid": b})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["message"], NOT_A_MEMBER);
    // A member of B without company:administer cannot delete B.
    let (status, body) = send(
        &app,
        checker(CompanyDb::new(role(LID_OVERGANG)), &[(user, a), (user, b)]),
        "POST",
        "/api/tenants/delete",
        user,
        Some(a),
        Some(serde_json::json!({"uuid": b})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["message"], NO_PERMISSION);
    // Left the company: the still valid token is refused at once.
    let (status, _) = send(
        &app,
        checker(CompanyDb::new(role(BEDRIJFSBEHEERDER)), &[]),
        "GET",
        "/api/countries/company",
        user,
        Some(a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Derived permissions: the activity feed of a task needs view on work.
#[tokio::test]
async fn the_activity_feed_needs_view_on_the_module_of_its_record() {
    let app = app();
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let (status, body) = send(
        &app,
        checker(CompanyDb::new(role("aankoper")), &[(user, tenant)]),
        "GET",
        &format!(
            "/api/activity_feed/list?resource_type=tasks&resource_id={}",
            Uuid::now_v7()
        ),
        user,
        Some(tenant),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["permission"], "work:view");
}

/// A company whose roles are not set up: the setup runs again at most once
/// a minute, then the request is refused with a clear message; a setup
/// that succeeds lets the request through.
#[tokio::test]
async fn a_company_that_is_not_set_up_is_refused_after_one_retry() {
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let company = CompanyDb::not_set_up(role(BEDRIJFSBEHEERDER), false);
    let checker_a = checker(company.clone(), &[(user, tenant)]);
    let permission = Permission::Grant(Module::Quotes, Action::View);
    for _ in 0..3 {
        assert_eq!(
            check_in(&checker_a, user, tenant, permission).await,
            Err(Refusal::NotSetUp)
        );
    }
    assert_eq!(company.prepares.load(Ordering::SeqCst), 1);
    assert_eq!(Refusal::NotSetUp.message(), NOT_SET_UP);

    let other = Uuid::now_v7();
    let healing = CompanyDb::not_set_up(role(BEDRIJFSBEHEERDER), true);
    let checker_b = checker(healing.clone(), &[(user, other)]);
    assert!(check_in(&checker_b, user, other, permission).await.is_ok());
    assert_eq!(healing.prepares.load(Ordering::SeqCst), 1);
}

/// Refusals are written to the audit log: one entry per user, route and
/// minute, with the route template and no query string.
#[tokio::test]
async fn refusals_are_audited_and_throttled() {
    let app = app();
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let company = CompanyDb::new(role("boekhouder"));
    for _ in 0..3 {
        let (status, _) = send(
            &app,
            checker(company.clone(), &[(user, tenant)]),
            "POST",
            "/api/vat_returns/close?secret=1",
            user,
            Some(tenant),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let denied = company.denied.lock().unwrap().clone();
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["route"], "/api/vat_returns/close");
    assert_eq!(denied[0]["method"], "POST");
    assert_eq!(denied[0]["permission"], "vat_returns:close");
    assert_eq!(denied[0]["reason"], "missing_permission");
    assert!(!denied[0].to_string().contains("secret"));
}

/// The roles or the membership cannot be read: refused (fail closed).
#[tokio::test]
async fn unreadable_access_fails_closed() {
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let company = CompanyDb::new(role(BEDRIJFSBEHEERDER));
    let checker = Checker {
        members: Arc::new(Members(HashSet::new(), true)),
        company: Arc::new(move |_| Ok(company.clone() as Arc<dyn AccessRepository + Send + Sync>)),
    };
    let refusal = check_in(
        &checker,
        user,
        tenant,
        Permission::Grant(Module::Quotes, Action::View),
    )
    .await
    .unwrap_err();
    assert!(matches!(refusal, Refusal::Unavailable(_)));
    assert_eq!(refusal.status(), StatusCode::SERVICE_UNAVAILABLE);
}
