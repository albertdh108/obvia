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

// The screens of the roles are checked in the full build only.
#![cfg_attr(not(feature = "full"), allow(dead_code))]

//! Enforcement (R2): deny by default, membership per request, roles,
//! companies that are not set up, the audit of refusals, cross-tenant
//! requests and every standard role against every route.

use crate::tests::access::{app, declared, operations};
use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use obvia::access::check::{
    Budget, COMPANY_GONE, Checker, DENIED_PER_USER_MINUTE, NO_PERMISSION, NOT_A_MEMBER, NOT_SET_UP,
    Refusal, TestChecker, Throttle, USER_INACTIVE, check, check_in, select_list_permission,
};
use obvia::access::repository::{
    AccessRepository, CompanyMembers, MembershipRepository, PrepareReport, SetupState, UserState,
};
use obvia::access::roles::{
    BEDRIJFSBEHEERDER, Granted, LID_OVERGANG, STANDARD_ROLES, standard_role,
};
use obvia::access::{Action, Module, PUBLIC_ROUTES, Permission};
use obvia::common::error::{RepositoryError, RepositoryResult};
use obvia::common::handler::tests::generate_valid_jwt;
use pretty_assertions::assert_eq;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use uuid::Uuid;

/// A company database with fixed roles for every user.
pub(crate) struct CompanyDb {
    granted: Granted,
    complete: Mutex<Option<bool>>,
    /// Whether running the setup again completes it.
    setup_heals: bool,
    prepares: AtomicUsize,
    denied: Mutex<Vec<Value>>,
    /// The modules (apps) that are not active for the company.
    inactive: Vec<String>,
}

impl CompanyDb {
    pub(crate) fn new(granted: Granted) -> Arc<Self> {
        Arc::new(CompanyDb {
            granted,
            complete: Mutex::new(Some(true)),
            setup_heals: false,
            prepares: AtomicUsize::new(0),
            denied: Mutex::new(Vec::new()),
            inactive: Vec::new(),
        })
    }
    pub(crate) fn without(granted: Granted, inactive: &[&str]) -> Arc<Self> {
        Arc::new(CompanyDb {
            granted,
            complete: Mutex::new(Some(true)),
            setup_heals: false,
            prepares: AtomicUsize::new(0),
            denied: Mutex::new(Vec::new()),
            inactive: inactive.iter().map(|m| m.to_string()).collect(),
        })
    }
    fn not_set_up(granted: Granted, setup_heals: bool) -> Arc<Self> {
        Arc::new(CompanyDb {
            granted,
            complete: Mutex::new(Some(false)),
            setup_heals,
            prepares: AtomicUsize::new(0),
            denied: Mutex::new(Vec::new()),
            inactive: Vec::new(),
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
    async fn inactive_modules(&self) -> RepositoryResult<Vec<String>> {
        Ok(self.inactive.clone())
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

pub(crate) fn checker(company: Arc<CompanyDb>, memberships: &[(Uuid, Uuid)]) -> Checker {
    Checker {
        members: Arc::new(Members(memberships.iter().copied().collect(), false)),
        company: Arc::new(move |_| Ok(company.clone() as Arc<dyn AccessRepository + Send + Sync>)),
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
    }
}

pub(crate) fn role(key: &str) -> Granted {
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
pub(crate) async fn routes() -> Vec<(String, String, Permission)> {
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
    let token = generate_valid_jwt(Some(user), tenant);
    send_token(app, checker, method, uri, &token, body).await
}

pub(crate) async fn send_token(
    app: &Router,
    checker: Checker,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(uri)
        .header("Authorization", format!("Bearer {token}"));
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
    // The count pins the full build; a reduced build has fewer routes.
    if cfg!(feature = "full") {
        assert_eq!(refused, 420);
    } else {
        assert!(refused > 0);
    }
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
        // Decision 26: the boekhouder closes too, but administers no users.
        ("boekhouder", VatReturns, Close, true),
        ("boekhouder", YearEnd, Close, true),
        ("boekhouder", Users, Administer, false),
        ("boekhouder", Users, View, false),
        ("boekhouder", Company, Administer, false),
        ("verkoper", SalesOrders, Post, true),
        ("verkoper", Accounts, View, false),
        ("verkoper", Journals, View, false),
        ("verkoper", SalesInvoices, Post, true),
        ("verkoper", JournalEntries, Post, false),
        ("verkoper", StockReservations, Create, true),
        ("verkoper", Stock, Create, false),
        ("aankoper", PurchaseInvoices, Create, true),
        ("aankoper", PurchaseInvoices, Post, false),
        ("magazijnmedewerker", Stock, Update, true),
        ("magazijnmedewerker", SalesInvoices, Create, false),
        ("magazijnmedewerker", Deliveries, Post, true),
        ("magazijnmedewerker", SalesOrders, View, false),
        ("magazijnmedewerker", Contacts, View, false),
        // Decision 31: purchase orders and receipts.
        ("aankoper", PurchaseOrders, Post, true),
        ("aankoper", PurchaseOrders, Approve, false),
        ("aankoper", Receipts, Post, true),
        ("magazijnmedewerker", Receipts, Post, true),
        ("magazijnmedewerker", Receipts, Delete, false),
        ("magazijnmedewerker", PurchaseOrders, View, false),
        ("boekhouder", PurchaseOrders, View, true),
        ("boekhouder", PurchaseOrders, Post, false),
        ("boekhouder", Receipts, Post, false),
        ("financieel_directeur", PurchaseOrders, Approve, true),
        ("verkoper", PurchaseOrders, View, false),
        ("verkoper", Receipts, View, false),
        ("auditor", PurchaseOrders, Export, true),
        ("auditor", Receipts, Update, false),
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

/// Decision 31: the magazijnmedewerker reaches the receipts
/// and returns (which carry no prices: `obvia-purchase-orders`
/// `model::tests`), and none of the routes of orders, vendor prices or
/// bills, where the prices are.
#[cfg(feature = "full")]
#[tokio::test]
async fn the_magazijnmedewerker_reaches_only_the_receipts_of_purchases() {
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let checker = checker(
        CompanyDb::new(role("magazijnmedewerker")),
        &[(user, tenant)],
    );
    let mut seen = 0;
    for (method, path, permission) in routes().await {
        let receipts = path.starts_with("/api/purchase_receipts/")
            || path == "/api/purchase_orders/to_receipt";
        let priced = path.starts_with("/api/purchase_orders/")
            || path.starts_with("/api/supplier_prices/")
            || path.starts_with("/api/purchase_invoices/");
        if !receipts && !priced {
            continue;
        }
        let allowed = check_in(&checker, user, tenant, permission).await.is_ok();
        let expected = receipts && !(method == "delete" || path.ends_with("/delete"));
        assert_eq!(allowed, expected, "{method} {path} {permission}");
        seen += 1;
    }
    assert!(seen > 40, "{seen}");
}

/// The purchase settings are administer; changing the approval of orders
/// in them also needs approve (decision 31, approved by the owner, 25 Dec 2026;
/// checked in the handler `save_settings`): the aankoper may save the
/// settings but not switch the approval off or raise its amount.
// The purchase settings route: the full build only.
#[cfg(feature = "full")]
#[tokio::test]
async fn only_who_may_approve_changes_the_approval_of_orders() {
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let settings = routes()
        .await
        .into_iter()
        .find(|(method, path, _)| *method == "put" && path == "/api/purchase_orders/settings")
        .map(|(_, _, p)| p)
        .unwrap();
    assert_eq!(
        settings,
        Permission::Grant(Module::PurchaseOrders, Action::Administer)
    );
    for (key, saves, approval) in [
        ("aankoper", true, false),
        ("financieel_directeur", true, true),
        (BEDRIJFSBEHEERDER, true, true),
        ("boekhouder", false, false),
        ("magazijnmedewerker", false, false),
    ] {
        let checker = checker(CompanyDb::new(role(key)), &[(user, tenant)]);
        let may = |action| {
            check_in(
                &checker,
                user,
                tenant,
                Permission::Grant(Module::PurchaseOrders, action),
            )
        };
        assert_eq!(may(Action::Administer).await.is_ok(), saves, "{key}");
        assert_eq!(
            saves && may(Action::Approve).await.is_ok(),
            approval,
            "{key}"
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
    let expected = [
        "DELETE /api/members/delete",
        "DELETE /api/roles/delete",
        "GET /api/data_export/download",
        "GET /api/data_export/list",
        "GET /api/data_import/errors_csv",
        "GET /api/data_import/example",
        "GET /api/data_import/get",
        "GET /api/data_import/list",
        "GET /api/data_import/odoo/connections",
        "GET /api/data_import/targets",
        "GET /api/data_import/templates",
        "GET /api/integrations/list",
        "GET /api/integrations/options",
        "GET /api/integrations/webhooks/deliveries",
        "GET /api/integrations/webhooks/list",
        "GET /api/mcp/settings",
        "POST /api/currencies/activate",
        "POST /api/currencies/deactivate",
        "POST /api/currencies/fetch",
        "POST /api/currencies/rates",
        "POST /api/currencies/rates/delete",
        "POST /api/data_export/start",
        "POST /api/data_import/delete",
        "POST /api/data_import/execute",
        "POST /api/data_import/odoo/connections/check",
        "POST /api/data_import/odoo/connections/delete",
        "POST /api/data_import/odoo/connections/save",
        "POST /api/data_import/odoo/fetch",
        "POST /api/data_import/templates/delete",
        "POST /api/data_import/templates/save",
        "POST /api/data_import/test",
        "POST /api/data_import/upload",
        "POST /api/integrations/create",
        "POST /api/integrations/keys/create",
        "POST /api/integrations/keys/revoke",
        "POST /api/integrations/webhooks/create",
        "POST /api/integrations/webhooks/delete",
        "POST /api/integrations/webhooks/resend",
        "POST /api/invitations/create",
        "POST /api/invitations/resend",
        "POST /api/invitations/revoke",
        "POST /api/members/reactivate",
        "POST /api/members/suspend",
        "POST /api/modules/activate",
        "POST /api/modules/deactivate",
        "POST /api/onboarding",
        "POST /api/onboarding/confirm",
        "POST /api/roles/create",
        "POST /api/tenants/delete",
        "PUT /api/currencies/settings",
        "PUT /api/data_import/mapping",
        "PUT /api/integrations/update",
        "PUT /api/integrations/webhooks/update",
        "PUT /api/invoicing_settings/update",
        "PUT /api/mcp/settings/update",
        "PUT /api/members/roles",
        "PUT /api/owner_profile/update",
        "PUT /api/payments/settings",
        "PUT /api/roles/update",
    ];
    // A reduced build lacks the routes of the modules left out.
    let expected: Vec<&str> = expected
        .into_iter()
        .filter(|e| {
            cfg!(feature = "full")
                || routes
                    .iter()
                    .any(|(m, p, _)| *e == format!("{} {p}", m.to_uppercase()))
        })
        .collect();
    assert_eq!(lid_refused, expected);
    // Escalation: the routes that grant roles or change members need
    // users:administer, which no standard role but the bedrijfsbeheerder
    // holds (the rules inside those routes: `admin.rs`, `db_tests.rs`).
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
    let company = CompanyDb::new(role("verkoper"));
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
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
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

/// The main database with deleted companies, inactive users and
/// systeembeheerders.
#[derive(Default)]
struct World {
    members: HashSet<(Uuid, Uuid)>,
    gone: HashSet<Uuid>,
    inactive: HashSet<Uuid>,
    admins: HashSet<Uuid>,
}

#[async_trait]
impl MembershipRepository for World {
    async fn is_active_member(&self, user_id: Uuid, tenant_id: Uuid) -> RepositoryResult<bool> {
        Ok(self.members.contains(&(user_id, tenant_id))
            && !self.gone.contains(&tenant_id)
            && !self.inactive.contains(&user_id))
    }
    async fn company_members(&self, _tenant_id: Uuid) -> RepositoryResult<CompanyMembers> {
        Ok(CompanyMembers {
            created_by: Uuid::nil(),
            members: Vec::new(),
        })
    }
    async fn company_exists(&self, tenant_id: Uuid) -> RepositoryResult<bool> {
        Ok(!self.gone.contains(&tenant_id))
    }
    async fn user_state(&self, user_id: Uuid) -> RepositoryResult<UserState> {
        Ok(UserState {
            active: !self.inactive.contains(&user_id),
            instance_admin: self.admins.contains(&user_id),
            ..UserState::default()
        })
    }
}

fn in_world(company: Arc<CompanyDb>, world: World, self_service_companies: bool) -> Checker {
    Checker {
        members: Arc::new(world),
        company: Arc::new(move |_| Ok(company.clone() as Arc<dyn AccessRepository + Send + Sync>)),
        self_service_companies,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
    }
}

pub(crate) fn claims(
    user: Uuid,
    tenant: Option<Uuid>,
) -> obvia::manager::auth::dto::claims::Claims {
    let config = obvia::common::config::tests::test_app_config_builder()
        .build()
        .unwrap();
    obvia::manager::auth::dto::claims::Claims::from_token(
        &generate_valid_jwt(Some(user), tenant),
        config.auth().jwt_secret().as_bytes(),
        config.auth().jwt_issuer(),
        &format!("{}-api", config.auth().jwt_audience()),
    )
    .unwrap()
}

pub(crate) fn grant(pairs: &[(&str, &str)]) -> Granted {
    Granted {
        all: false,
        pairs: pairs
            .iter()
            .map(|(m, a)| (m.to_string(), a.to_string()))
            .collect(),
    }
}

/// Decision 16: with self-service off only a systeembeheerder creates a
/// company; an inactive user gets nothing outside a company either.
#[tokio::test]
async fn company_creation_follows_the_instance_setting() {
    let (user, admin, blocked) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let world = || World {
        admins: [admin].into(),
        inactive: [blocked].into(),
        ..Default::default()
    };
    let company = CompanyDb::new(Granted::default());
    let closed = in_world(company.clone(), world(), false);
    let open = in_world(company.clone(), world(), true);
    let instance = Permission::Instance;
    assert_eq!(
        check(&closed, Some(&claims(user, None)), instance).await,
        Err(Refusal::Missing(instance))
    );
    assert!(
        check(&closed, Some(&claims(admin, None)), instance)
            .await
            .is_ok()
    );
    assert!(
        check(&open, Some(&claims(user, None)), instance)
            .await
            .is_ok()
    );
    for permission in [instance, Permission::SelfService] {
        assert_eq!(
            check(&open, Some(&claims(blocked, None)), permission).await,
            Err(Refusal::UserInactive)
        );
    }
    let (status, body) = send(
        &app(),
        closed,
        "POST",
        "/api/tenants/create",
        user,
        None,
        Some(serde_json::json!({"name": "X"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["permission"], "instance");
    let (status, body) = send(
        &app(),
        open,
        "GET",
        "/api/tenants/list",
        blocked,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["message"], USER_INACTIVE);
}

/// A deleted company in the token: 403 with a message, not 503; activating
/// a company needs an active membership of a company that exists.
#[tokio::test]
async fn deleted_companies_and_activation() {
    let app = app();
    let (user, a, b) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let world = || World {
        members: [(user, a), (user, b)].into(),
        gone: [b].into(),
        ..Default::default()
    };
    let company = CompanyDb::new(role(BEDRIJFSBEHEERDER));
    let (status, body) = send(
        &app,
        in_world(company.clone(), world(), true),
        "GET",
        "/api/customers/list",
        user,
        Some(b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["message"], COMPANY_GONE);
    for (tenant, message) in [(b, COMPANY_GONE), (Uuid::now_v7(), NOT_A_MEMBER)] {
        let (status, body) = send(
            &app,
            in_world(company.clone(), world(), true),
            "POST",
            "/api/tenants/activate",
            user,
            Some(a),
            Some(serde_json::json!({"uuid": tenant})),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["message"], message);
    }
}

/// A select list of another module's records needs view on that module;
/// reference lists need nothing more.
#[tokio::test]
async fn select_lists_need_view_on_the_records_they_show() {
    let app = app();
    let cases = [
        (
            "stock_reservations",
            "inventory_reservations",
            "worksheets",
            "work:view",
        ),
        ("stock", "inventory_movements", "worksheets", "work:view"),
        ("work", "worksheets", "customers", "contacts:view"),
        (
            "work",
            "handover_and_acceptance",
            "customers",
            "contacts:view",
        ),
        ("work", "tasks", "services", "products:view"),
        ("stock", "inventory", "products", "products:view"),
        ("stock", "inventory", "warehouses", "warehouses:view"),
    ];
    for (module, route, list, needed) in cases {
        // A new user each time: the audit throttle is per user and route.
        let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
        let company = CompanyDb::new(grant(&[(module, "view")]));
        let (status, body) = send(
            &app,
            checker(company.clone(), &[(user, tenant)]),
            "GET",
            &format!("/api/{route}/select_list?list={list}"),
            user,
            Some(tenant),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{route} {list}");
        assert_eq!(body["error"]["permission"], needed, "{route} {list}");
        // Audited like a refusal of the layer, with the route template.
        let denied = company.denied.lock().unwrap().clone();
        assert_eq!(denied.len(), 1, "{denied:?}");
        assert_eq!(denied[0]["route"], format!("/api/{route}/select_list"));
    }
    for list in [
        "taxes",
        "currencies",
        "units_of_measure",
        "item_makes",
        "countries",
    ] {
        assert_eq!(select_list_permission(list), None, "{list}");
    }
}

/// Refusals inside handlers are audited too: company delete by name and
/// the derived routes.
#[tokio::test]
async fn refusals_in_handlers_are_audited() {
    let app = app();
    let (user, a, b) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let company = CompanyDb::new(role(LID_OVERGANG));
    let (status, _) = send(
        &app,
        checker(company.clone(), &[(user, a), (user, b)]),
        "POST",
        "/api/tenants/delete",
        user,
        Some(a),
        Some(serde_json::json!({"uuid": b})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let company_b = CompanyDb::new(role("aankoper"));
    let (status, _) = send(
        &app,
        checker(company_b.clone(), &[(user, b)]),
        "GET",
        &format!(
            "/api/activity_feed/list?resource_type=tasks&resource_id={}",
            Uuid::now_v7()
        ),
        user,
        Some(b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let denied = company.denied.lock().unwrap().clone();
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["route"], "/api/tenants/delete");
    assert_eq!(
        denied[0]["permission"],
        "company:administer in the named company"
    );
    let denied = company_b.denied.lock().unwrap().clone();
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["route"], "/api/activity_feed/list");
    assert_eq!(denied[0]["permission"], "work:view");
}

/// The UBL of a Peppol document needs view on sales invoices when it was
/// sent, on purchase invoices when it was received.
#[cfg(feature = "peppol")]
#[tokio::test]
async fn peppol_xml_needs_view_on_the_module_of_the_document() {
    use obvia::tenant::peppol::model::PeppolDocument;
    use obvia::tenant::peppol::repository::MockPeppolRepository;
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    for (direction, role_key, allowed) in [
        ("out", "aankoper", false),
        ("in", "verkoper", false),
        ("in", "aankoper", true),
        ("out", "verkoper", true),
    ] {
        let mut state = obvia::common::tests::MockAppState::new();
        state.expect_config().return_const(
            obvia::common::config::tests::test_app_config_builder()
                .build()
                .unwrap(),
        );
        let document = PeppolDocument {
            id: Uuid::now_v7(),
            direction: direction.into(),
            document_type: "invoice".into(),
            invoice_id: None,
            purchase_invoice_id: None,
            provider: "local".into(),
            provider_document_id: None,
            counterparty_id: None,
            status: "sent".into(),
            errors: serde_json::json!([]),
            import_error: None,
            xml: "<Invoice/>".into(),
            created_at: *obvia::common::TEST_TIME,
        };
        let id = document.id;
        state.expect_peppol_repo().returning(move |_| {
            let mut repo = MockPeppolRepository::new();
            let document = document.clone();
            repo.expect_get()
                .returning(move |_| Ok(Some(document.clone())));
            Ok(Arc::new(repo))
        });
        let app = Router::new().nest("/api", crate::api_routes(Arc::new(state)));
        let (status, body) = send(
            &app,
            checker(CompanyDb::new(role(role_key)), &[(user, tenant)]),
            "GET",
            &format!("/api/peppol/xml?id={id}"),
            user,
            Some(tenant),
            None,
        )
        .await;
        if allowed {
            assert_eq!(status, StatusCode::OK, "{direction} {role_key}: {body}");
        } else {
            assert_eq!(status, StatusCode::FORBIDDEN, "{direction} {role_key}");
            let needed = if direction == "out" {
                "sales_invoices:view"
            } else {
                "purchase_invoices:view"
            };
            assert_eq!(body["error"]["permission"], needed);
        }
    }
}

/// The throttle maps are pruned: a key whose window passed goes, one with
/// held-back refusals stays a while so its count is reported.
#[test]
fn throttles_forget_old_keys() {
    let throttle = Throttle::new(std::time::Duration::from_millis(20));
    assert_eq!(throttle.pass("a".into()), Some(0));
    assert_eq!(throttle.pass("held".into()), Some(0));
    assert_eq!(throttle.pass("held".into()), None);
    std::thread::sleep(std::time::Duration::from_millis(40));
    assert_eq!(throttle.pass("b".into()), Some(0));
    assert_eq!(throttle.len(), 2, "a pruned, held and b kept");
    assert_eq!(throttle.pass("held".into()), Some(1));
}

/// Every API response, also a refusal, forbids the referrer.
#[tokio::test]
async fn responses_forbid_the_referrer() {
    use tower::ServiceExt;
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/api/invitations/preview")
        .header("content-type", "application/json")
        .body(axum::body::Body::from("{}"))
        .unwrap();
    let response = app().oneshot(request).await.unwrap();
    assert_eq!(response.headers()["referrer-policy"], "no-referrer");
}

/// A refusal over the budget is not lost: it stays counted on its route
/// and is reported with the next entry written there.
#[test]
fn a_refusal_over_budget_stays_counted() {
    let throttle = Throttle::new(std::time::Duration::from_secs(60));
    assert_eq!(throttle.pass_if("route".into(), || false), None);
    assert_eq!(throttle.pass_if("route".into(), || false), None);
    assert_eq!(throttle.pass_if("route".into(), || true), Some(2));
    assert_eq!(throttle.pass_if("route".into(), || true), None, "throttled");
}

/// The per-user budget bounds the refusal entries over all routes: the
/// throttle alone allows one per route and minute.
#[test]
fn refusal_budget_bounds_a_user_per_window() {
    assert_eq!(DENIED_PER_USER_MINUTE, 20);
    let budget = Budget::new(3, std::time::Duration::from_millis(30));
    for _ in 0..3 {
        assert!(budget.pass("t:u".into()));
    }
    assert!(!budget.pass("t:u".into()), "fourth in the window refused");
    assert!(
        budget.pass("t:other".into()),
        "another user has his own budget"
    );
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(budget.pass("t:u".into()), "a new window");
}

/// The requests the main screens of a role make (traced from the frontend
/// services, 17 Dec 2026). `?list=` of a select list is part of the check.
type Screen = &'static [(&'static str, &'static str)];

const COMMON: Screen = &[
    ("GET", "/api/countries/company"),
    ("GET", "/api/onboarding"),
    ("GET", "/api/invoicing_settings/get"),
];
const DOCUMENT_OPTIONS: &[(&str, &str)] = &[
    ("GET", "/api/customers/select_list"),
    ("GET", "/api/inventory/select_list?list=products"),
    ("GET", "/api/tasks/select_list?list=services"),
    ("GET", "/api/taxes/list"),
    ("GET", "/api/customers/get"),
    ("GET", "/api/products/get"),
    ("GET", "/api/services/get"),
    // The finalize dialog with the Peppol option.
    ("GET", "/api/peppol/status"),
    ("POST", "/api/peppol/verify_customer"),
];
const SALES_INVOICE_FORM: &[(&str, &str)] = &[
    ("GET", "/api/invoices/list"),
    ("GET", "/api/invoices/get"),
    ("POST", "/api/invoices/create"),
    ("PUT", "/api/invoices/update"),
    ("POST", "/api/invoices/finalize"),
    ("GET", "/api/invoices/print"),
    ("POST", "/api/invoices/send"),
    ("POST", "/api/peppol/send"),
    ("POST", "/api/peppol/refresh"),
    ("GET", "/api/peppol/xml"),
];
const QUOTE_FORM: &[(&str, &str)] = &[
    ("GET", "/api/quotes/list"),
    ("GET", "/api/quotes/get"),
    ("POST", "/api/quotes/create"),
    ("PUT", "/api/quotes/update"),
    ("POST", "/api/quotes/issue"),
    ("GET", "/api/quotes/print"),
    ("POST", "/api/quotes/send"),
    ("POST", "/api/quotes/set_status"),
    ("POST", "/api/quotes/to_invoice"),
];
const PURCHASE_FORM: &[(&str, &str)] = &[
    ("GET", "/api/purchase_invoices/list"),
    ("GET", "/api/purchase_invoices/get"),
    ("POST", "/api/purchase_invoices/create"),
    ("PUT", "/api/purchase_invoices/update"),
    ("GET", "/api/taxes/list"),
    ("GET", "/api/customers/select_list"),
    ("GET", "/api/customers/get_full"),
    ("GET", "/api/accounts/select_list"),
    ("GET", "/api/peppol/inbox"),
];
const CONTACT_FORM: &[(&str, &str)] = &[
    ("GET", "/api/customers/list"),
    ("GET", "/api/customers/get_full"),
    ("POST", "/api/customers/create"),
    ("PUT", "/api/customers/update"),
];
/// The expense account of a supplier in the contact form: shown only with
/// accounts.view (not to the verkoper, decision 26).
const ACCOUNT_CHOICE: &[(&str, &str)] = &[("GET", "/api/accounts/select_list")];
/// Orders: confirming a quote, the order and its invoice (decision 26).
const ORDER_SCREENS: &[(&str, &str)] = &[
    ("POST", "/api/quotes/confirm"),
    ("GET", "/api/sales_orders/list"),
    ("GET", "/api/sales_orders/get"),
    ("POST", "/api/sales_orders/create"),
    ("PUT", "/api/sales_orders/update"),
    ("DELETE", "/api/sales_orders/delete"),
    ("POST", "/api/sales_orders/confirm"),
    ("POST", "/api/sales_orders/cancel"),
    ("POST", "/api/sales_orders/to_invoice"),
    ("GET", "/api/sales_orders/print"),
    ("POST", "/api/sales_orders/send"),
    ("GET", "/api/delivery_notes/list"),
    ("GET", "/api/delivery_notes/get"),
    ("GET", "/api/delivery_notes/print"),
];
/// The agenda of deliveries: the warehouse works the draft notes.
const DELIVERY_SCREENS: &[(&str, &str)] = &[
    ("GET", "/api/delivery_notes/list"),
    ("GET", "/api/delivery_notes/get"),
    ("PUT", "/api/delivery_notes/update"),
    ("POST", "/api/delivery_notes/validate"),
    ("POST", "/api/delivery_notes/cancel"),
    ("GET", "/api/delivery_notes/print"),
    ("GET", "/api/warehouses/list"),
];
const WORK_SCREENS: &[(&str, &str)] = &[
    ("GET", "/api/tasks/list"),
    ("GET", "/api/tasks/select_list?list=worksheets"),
    ("GET", "/api/tasks/select_list?list=services"),
    ("GET", "/api/tasks/select_list?list=taxes"),
    ("GET", "/api/tasks/select_list?list=currencies"),
    ("GET", "/api/worksheets/list"),
    ("GET", "/api/worksheets/select_list?list=customers"),
    (
        "GET",
        "/api/handover_and_acceptance/select_list?list=customers",
    ),
];
const STOCK_SCREENS: &[(&str, &str)] = &[
    ("GET", "/api/inventory/list"),
    ("GET", "/api/warehouses/list"),
    ("GET", "/api/products/list"),
    ("GET", "/api/inventory_movements/list"),
    ("GET", "/api/inventory_movements/get"),
    ("POST", "/api/inventory_movements/create"),
    ("PUT", "/api/inventory_movements/update"),
    ("GET", "/api/inventory_movements/select_list?list=inventory"),
    ("GET", "/api/inventory_movements/select_list?list=taxes"),
    ("GET", "/api/inventory_reservations/list"),
    ("POST", "/api/inventory_reservations/create"),
    ("PUT", "/api/inventory_reservations/update"),
    (
        "GET",
        "/api/inventory_reservations/select_list?list=inventory",
    ),
];
/// The worksheet of a stock movement: offered only with work.view (not to
/// the magazijnmedewerker, decision 26).
const WORKSHEET_CHOICE: &[(&str, &str)] = &[(
    "GET",
    "/api/inventory_movements/select_list?list=worksheets",
)];
/// The purchase app: requests for quotation, orders, vendor prices, the
/// bills of an order (decision 31).
const PURCHASE_ORDER_SCREENS: &[(&str, &str)] = &[
    ("GET", "/api/purchase_orders/list"),
    ("GET", "/api/purchase_orders/get"),
    ("GET", "/api/purchase_orders/count"),
    ("POST", "/api/purchase_orders/create"),
    ("PUT", "/api/purchase_orders/update"),
    ("POST", "/api/purchase_orders/confirm"),
    ("POST", "/api/purchase_orders/cancel"),
    ("GET", "/api/purchase_orders/print"),
    ("POST", "/api/purchase_orders/send"),
    ("GET", "/api/purchase_orders/vendor_price"),
    ("POST", "/api/purchase_orders/to_bill"),
    ("POST", "/api/purchase_orders/link_bill"),
    ("GET", "/api/purchase_orders/bill_match"),
    ("GET", "/api/supplier_prices/list"),
    ("POST", "/api/supplier_prices/save"),
    ("GET", "/api/purchase_receipts/list"),
    ("GET", "/api/purchase_receipts/get"),
];
/// The receipts in the warehouse: the ready receipts and returns are
/// worked without prices.
const RECEIPT_SCREENS: &[(&str, &str)] = &[
    ("GET", "/api/purchase_receipts/list"),
    ("GET", "/api/purchase_receipts/get"),
    ("GET", "/api/purchase_receipts/count"),
    ("PUT", "/api/purchase_receipts/update"),
    ("POST", "/api/purchase_receipts/validate"),
    ("GET", "/api/purchase_receipts/print"),
    ("GET", "/api/warehouses/list"),
];
/// The boekhouder matches bills against orders (decision 31).
const BILL_MATCHING: &[(&str, &str)] = &[
    ("GET", "/api/purchase_orders/list"),
    ("GET", "/api/purchase_orders/get"),
    ("POST", "/api/purchase_orders/to_bill"),
    ("POST", "/api/purchase_orders/link_bill"),
    ("POST", "/api/purchase_orders/unlink_bill"),
    ("GET", "/api/purchase_orders/bill_match"),
    ("POST", "/api/purchase_orders/match"),
];
const BOOKKEEPING_SCREENS: &[(&str, &str)] = &[
    ("GET", "/api/journal_entries/list"),
    ("GET", "/api/bank_statements/list"),
    ("POST", "/api/purchase_invoices/finalize"),
];

/// Per standard role, every request of its main screens is permitted: the
/// forms work without a refusal (owner, 17 Dec 2026). Finalizing a purchase
/// invoice is not among the aankoper's (drafts only, by design).
// The screens name routes of every module: the full build only.
#[cfg(feature = "full")]
#[tokio::test]
async fn the_main_screens_of_every_role_are_permitted() {
    let routes = routes().await;
    let screens: &[(&str, &[Screen])] = &[
        (
            "verkoper",
            &[
                COMMON,
                DOCUMENT_OPTIONS,
                SALES_INVOICE_FORM,
                QUOTE_FORM,
                CONTACT_FORM,
                WORK_SCREENS,
                ORDER_SCREENS,
            ],
        ),
        (
            "aankoper",
            &[
                COMMON,
                PURCHASE_FORM,
                CONTACT_FORM,
                ACCOUNT_CHOICE,
                PURCHASE_ORDER_SCREENS,
                RECEIPT_SCREENS,
            ],
        ),
        (
            "magazijnmedewerker",
            &[COMMON, STOCK_SCREENS, DELIVERY_SCREENS, RECEIPT_SCREENS],
        ),
        (
            "boekhouder",
            &[
                COMMON,
                DOCUMENT_OPTIONS,
                SALES_INVOICE_FORM,
                PURCHASE_FORM,
                BOOKKEEPING_SCREENS,
                CONTACT_FORM,
                ACCOUNT_CHOICE,
                QUOTE_FORM,
                ORDER_SCREENS,
                DELIVERY_SCREENS,
                STOCK_SCREENS,
                WORKSHEET_CHOICE,
                BILL_MATCHING,
            ],
        ),
    ];
    let mut checked = 0;
    for (key, lists) in screens {
        let granted = role(key);
        for (method, uri) in lists.iter().flat_map(|list| list.iter()) {
            let (path, query) = uri.split_once('?').unwrap_or((uri, ""));
            let declared = routes
                .iter()
                .find(|(m, p, _)| m.eq_ignore_ascii_case(method) && p == path)
                .map(|(_, _, permission)| *permission)
                .unwrap_or_else(|| panic!("no route {method} {path}"));
            let needed = match declared {
                // The UBL of a sent invoice.
                Permission::Derived if path == "/api/peppol/xml" => {
                    vec![Permission::Grant(Module::SalesInvoices, Action::View)]
                }
                Permission::Grant(..) => vec![declared],
                Permission::Member | Permission::SelfService => Vec::new(),
                other => panic!("{method} {path}: {other} not expected on a screen"),
            };
            let list = query.strip_prefix("list=");
            for permission in needed
                .into_iter()
                .chain(list.and_then(select_list_permission))
            {
                assert!(
                    granted.allows(permission),
                    "{key}: {method} {uri} needs {permission}"
                );
            }
            checked += 1;
        }
    }
    assert!(checked > 80, "{checked}");
}

/// `GET /api/access`: the screens read the user's permissions in the
/// active company, with the same checks as every request (fails closed).
#[tokio::test]
async fn the_screens_read_the_permissions_of_the_active_company() {
    let app = app();
    let (user, admin, tenant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let world = || World {
        members: [(user, tenant), (admin, tenant)].into(),
        admins: [admin].into(),
        ..Default::default()
    };
    let get = |checker: Checker, who: Uuid, tenant: Option<Uuid>| {
        let app = app.clone();
        async move { send(&app, checker, "GET", "/api/access", who, tenant, None).await }
    };

    let (status, body) = get(
        in_world(CompanyDb::new(role("verkoper")), world(), false),
        user,
        Some(tenant),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let data = &body["data"];
    assert_eq!(data["tenant"], tenant.to_string());
    assert_eq!(data["all"], false);
    let permissions: Vec<&str> = data["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(permissions.contains(&"sales_invoices:post"));
    assert!(permissions.contains(&"company:view"));
    assert!(!permissions.contains(&"vat_returns:close"));
    assert_eq!(data["instance_admin"], false);
    assert_eq!(data["can_create_company"], false);

    // The bedrijfsbeheerder: every pair of the catalogue.
    let (_, body) = get(
        in_world(CompanyDb::new(role(BEDRIJFSBEHEERDER)), world(), false),
        admin,
        Some(tenant),
    )
    .await;
    assert_eq!(body["data"]["all"], true);
    assert_eq!(
        body["data"]["permissions"].as_array().unwrap().len(),
        obvia::access::roles::catalogue_pairs().count()
    );
    assert_eq!(body["data"]["instance_admin"], true);
    assert_eq!(body["data"]["can_create_company"], true);

    // No active company: no permissions, no refusal.
    let (status, body) = get(
        in_world(CompanyDb::new(role(BEDRIJFSBEHEERDER)), world(), true),
        user,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["permissions"], serde_json::json!([]));
    assert_eq!(body["data"]["can_create_company"], true);

    // Not a member of the company in the token: refused.
    let (status, body) = get(
        in_world(CompanyDb::new(role(BEDRIJFSBEHEERDER)), world(), true),
        user,
        Some(Uuid::now_v7()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["message"], NOT_A_MEMBER);

    // The membership cannot be read: refused, not an empty list.
    let company = CompanyDb::new(role(BEDRIJFSBEHEERDER));
    let down = Checker {
        members: Arc::new(Members(HashSet::new(), true)),
        company: Arc::new(move |_| Ok(company.clone() as Arc<dyn AccessRepository + Send + Sync>)),
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
    };
    let (status, _) = get(down, user, Some(tenant)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

// ---------------------------------------------------------------------------
// Two-factor login (R4c, decision 17)
// ---------------------------------------------------------------------------

/// The main database for the second factor: memberships, each user's
/// state, and the requirements the checks record.
#[derive(Default)]
struct TwoFactorWorld {
    members: HashSet<(Uuid, Uuid)>,
    states: Mutex<std::collections::HashMap<Uuid, UserState>>,
    marked: Mutex<Vec<Uuid>>,
}

impl TwoFactorWorld {
    fn with(self, user: Uuid, state: UserState) -> Self {
        self.states.lock().unwrap().insert(user, state);
        self
    }
}

#[async_trait]
impl MembershipRepository for TwoFactorWorld {
    async fn is_active_member(&self, user_id: Uuid, tenant_id: Uuid) -> RepositoryResult<bool> {
        Ok(self.members.contains(&(user_id, tenant_id)))
    }
    async fn company_members(&self, _tenant_id: Uuid) -> RepositoryResult<CompanyMembers> {
        Ok(CompanyMembers {
            created_by: Uuid::nil(),
            members: Vec::new(),
        })
    }
    async fn user_state(&self, user_id: Uuid) -> RepositoryResult<UserState> {
        Ok(self
            .states
            .lock()
            .unwrap()
            .get(&user_id)
            .copied()
            .unwrap_or(UserState {
                active: true,
                ..UserState::default()
            }))
    }
    async fn mark_two_factor_required(&self, user_id: Uuid) -> RepositoryResult<()> {
        self.marked.lock().unwrap().push(user_id);
        let mut states = self.states.lock().unwrap();
        let state = states.entry(user_id).or_insert(UserState {
            active: true,
            ..UserState::default()
        });
        state
            .two_factor_required_at
            .get_or_insert(chrono::Utc::now());
        Ok(())
    }
}

fn enforced(company: Arc<CompanyDb>, world: Arc<TwoFactorWorld>, grace_hours: u64) -> Checker {
    Checker {
        members: world,
        company: Arc::new(move |_| Ok(company.clone() as Arc<dyn AccessRepository + Send + Sync>)),
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::with_grace_hours(grace_hours),
    }
}

fn active() -> UserState {
    UserState {
        active: true,
        ..UserState::default()
    }
}

/// A token whose login passed the second factor (or not).
fn token(user: Uuid, tenant: Option<Uuid>, mfa: bool) -> String {
    let config = obvia::common::config::tests::test_app_config_builder()
        .build()
        .unwrap();
    claims(user, tenant)
        .with_mfa(mfa)
        .to_token(config.auth().jwt_secret().as_bytes())
        .unwrap()
}

/// A token whose login passed the second factor at this setup counter.
fn token_at(user: Uuid, tenant: Option<Uuid>, epoch: i32) -> String {
    let config = obvia::common::config::tests::test_app_config_builder()
        .build()
        .unwrap();
    claims(user, tenant)
        .with_mfa(true)
        .with_mfa_epoch(epoch)
        .to_token(config.auth().jwt_secret().as_bytes())
        .unwrap()
}

const QUOTES: &str = "/api/quotes/list";

/// A bedrijfsbeheerder without the second factor: every company route is
/// refused with "two-factor setup required"; the requirement is recorded
/// for the routes outside the company; a plain member is not concerned.
#[tokio::test]
async fn a_bedrijfsbeheerder_needs_the_second_factor() {
    let app = app();
    let (owner, member, tenant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let world = Arc::new(TwoFactorWorld {
        members: [(owner, tenant), (member, tenant)].into(),
        ..Default::default()
    });
    let owner_checker = enforced(CompanyDb::new(role(BEDRIJFSBEHEERDER)), world.clone(), 0);
    let (status, body) = send(
        &app,
        owner_checker.clone(),
        "GET",
        QUOTES,
        owner,
        Some(tenant),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "two_factor_setup_required");
    assert_eq!(
        body["error"]["message"],
        obvia::access::check::TWO_FACTOR_SETUP
    );
    assert_eq!(*world.marked.lock().unwrap(), vec![owner]);
    // Now also outside the company (recorded), except the setup routes.
    let (status, _) = send(
        &app,
        owner_checker.clone(),
        "GET",
        "/api/tenants/list",
        owner,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        &app,
        owner_checker.clone(),
        "POST",
        "/api/tenants/delete",
        owner,
        None,
        Some(serde_json::json!({"uuid": tenant})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (method, uri) in [("GET", "/api/access"), ("GET", "/api/users/get_claims")] {
        let (status, body) = send(
            &app,
            owner_checker.clone(),
            method,
            uri,
            owner,
            Some(tenant),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        if uri == "/api/access" {
            assert_eq!(body["data"]["two_factor"]["needed"], "setup");
            assert_eq!(body["data"]["permissions"], serde_json::json!([]));
        }
    }
    // A member with a smaller role: not concerned.
    let member_checker = enforced(CompanyDb::new(role("verkoper")), world.clone(), 0);
    let (status, body) = send(
        &app,
        member_checker.clone(),
        "GET",
        "/api/access",
        member,
        Some(tenant),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["two_factor"]["needed"], Value::Null, "{body}");
    let (_, body) = send(
        &app,
        member_checker,
        "GET",
        "/api/access",
        member,
        Some(tenant),
        None,
    )
    .await;
    assert_eq!(body["data"]["two_factor"]["needed"], Value::Null);
}

/// The systeembeheerder needs it everywhere, also without a company.
#[tokio::test]
async fn the_systeembeheerder_needs_the_second_factor() {
    let app = app();
    let admin = Uuid::now_v7();
    let world = Arc::new(TwoFactorWorld::default().with(
        admin,
        UserState {
            instance_admin: true,
            ..active()
        },
    ));
    let checker = enforced(CompanyDb::new(role("verkoper")), world, 0);
    let (status, body) = send(
        &app,
        checker.clone(),
        "POST",
        "/api/tenants/create",
        admin,
        None,
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "two_factor_setup_required");
    let (_, body) = send(&app, checker, "GET", "/api/access", admin, None, None).await;
    assert_eq!(body["data"]["two_factor"]["needed"], "setup");
}

/// Bypass attempts: a token from before the setup, a token of a login
/// with the second factor after a reset, an old token without the claim.
#[tokio::test]
async fn only_a_token_of_a_login_with_the_second_factor_passes() {
    let app = app();
    let (owner, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let on = UserState {
        two_factor_on: true,
        two_factor_required_at: Some(chrono::Utc::now()),
        ..active()
    };
    let world = Arc::new(
        TwoFactorWorld {
            members: [(owner, tenant)].into(),
            ..Default::default()
        }
        .with(owner, on),
    );
    let checker = enforced(CompanyDb::new(role(BEDRIJFSBEHEERDER)), world.clone(), 0);
    // Set up, but this login did not pass it (a token from before the
    // setup, or forged without the claim): log in again.
    let (status, body) = send_token(
        &app,
        checker.clone(),
        "GET",
        QUOTES,
        &token(owner, Some(tenant), false),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "two_factor_login_required");
    let (status, body) = send(
        &app,
        checker.clone(),
        "GET",
        QUOTES,
        owner,
        Some(tenant),
        None,
    )
    .await;
    assert_eq!(
        (status, body["error"]["code"].clone()),
        (
            StatusCode::FORBIDDEN,
            Value::from("two_factor_login_required")
        )
    );
    // Passed: allowed.
    let (status, body) = send_token(
        &app,
        checker.clone(),
        "GET",
        "/api/access",
        &token(owner, Some(tenant), true),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["two_factor"]["needed"], Value::Null, "{body}");
    // Turned off and on again (or reset, or a new password): the setup
    // counter moved, and the token of the earlier login stops.
    world.states.lock().unwrap().insert(
        owner,
        UserState {
            two_factor_epoch: 1,
            ..on
        },
    );
    let (status, body) = send_token(
        &app,
        checker.clone(),
        "GET",
        QUOTES,
        &token(owner, Some(tenant), true),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "two_factor_login_required");
    // A new login passes at the new counter.
    let (status, body) = send_token(
        &app,
        checker.clone(),
        "GET",
        "/api/access",
        &token_at(owner, Some(tenant), 1),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["two_factor"]["passed"], true, "{body}");
    world.states.lock().unwrap().insert(owner, on);
    // Reset by the command line: the same token stops at once.
    world.states.lock().unwrap().insert(
        owner,
        UserState {
            two_factor_on: false,
            ..on
        },
    );
    let (status, body) = send_token(
        &app,
        checker,
        "GET",
        QUOTES,
        &token(owner, Some(tenant), true),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "two_factor_setup_required");
}

/// The grace (`auth.two_factor_grace_hours`, default 0) runs from the
/// recorded requirement and only while the second factor is not set up.
#[test]
fn the_grace_period() {
    use obvia::access::check::two_factor_at;
    let user = Uuid::now_v7();
    let now = chrono::Utc::now();
    let claims = claims(user, None);
    let world = Arc::new(TwoFactorWorld::default());
    let required = |hours_ago: i64| UserState {
        two_factor_required_at: Some(now - chrono::Duration::hours(hours_ago)),
        ..active()
    };
    let none = enforced(CompanyDb::new(role("verkoper")), world.clone(), 0);
    let two_hours = enforced(CompanyDb::new(role("verkoper")), world.clone(), 2);
    assert_eq!(
        obvia::access::check::TwoFactorPolicy::default().grace,
        chrono::Duration::zero()
    );
    assert_eq!(
        two_factor_at(&none, &claims, &required(0), false, now),
        Err(Refusal::TwoFactorSetup)
    );
    assert_eq!(
        two_factor_at(&two_hours, &claims, &required(1), false, now),
        Ok(())
    );
    assert_eq!(
        two_factor_at(&two_hours, &claims, &required(3), false, now),
        Err(Refusal::TwoFactorSetup)
    );
    // A systeembeheerder without a record: no grace.
    let admin = UserState {
        instance_admin: true,
        ..active()
    };
    assert_eq!(
        two_factor_at(&two_hours, &claims, &admin, false, now),
        Err(Refusal::TwoFactorSetup)
    );
    // Set up: the grace does not let a token without the factor pass.
    let on = UserState {
        two_factor_on: true,
        ..required(1)
    };
    assert_eq!(
        two_factor_at(&two_hours, &claims, &on, false, now),
        Err(Refusal::TwoFactorLogin)
    );
    // Not required: nothing.
    assert_eq!(two_factor_at(&none, &claims, &active(), false, now), Ok(()));
    assert_eq!(
        two_factor_at(&none, &claims, &active(), true, now),
        Err(Refusal::TwoFactorSetup)
    );
}

/// With a grace, a new bedrijfsbeheerder works on until it ends.
#[tokio::test]
async fn a_new_bedrijfsbeheerder_works_on_within_the_grace() {
    let app = app();
    let (owner, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let world = Arc::new(TwoFactorWorld {
        members: [(owner, tenant)].into(),
        ..Default::default()
    });
    let checker = enforced(CompanyDb::new(role(BEDRIJFSBEHEERDER)), world.clone(), 24);
    let (status, body) = send(
        &app,
        checker,
        "GET",
        "/api/access",
        owner,
        Some(tenant),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["two_factor"]["needed"], Value::Null, "{body}");
    assert_eq!(*world.marked.lock().unwrap(), vec![owner]);
}

/// ADR 0017: the routes of an inactive module answer 404 "module not
/// active" (before their permission or handler), also for the
/// bedrijfsbeheerder; the effective permission is role AND module; the
/// other routes keep their permissions.
#[tokio::test]
async fn an_inactive_module_refuses_its_routes_with_404() {
    let app = app();
    let (user, tenant) = (Uuid::now_v7(), Uuid::now_v7());
    let inactive = [
        "followup",
        "stock_valuation",
        "peppol",
        "be_intervat",
        "purchase_orders",
    ];
    let owner = CompanyDb::without(role(BEDRIJFSBEHEERDER), &inactive);
    let mut gated = 0;
    for (method, path, permission) in routes().await {
        let owned = match permission {
            Permission::Grant(module, _) => obvia::modules::owner_of(module).map(|m| m.id),
            _ => None,
        };
        let refused = check_in(
            &checker(owner.clone(), &[(user, tenant)]),
            user,
            tenant,
            permission,
        )
        .await;
        let by_path = path.starts_with("/api/followup/")
            || path.starts_with("/api/stock_valuation/")
            || path.starts_with("/api/landed_costs/")
            || path.starts_with("/api/purchase_orders/")
            || path.starts_with("/api/supplier_prices/")
            || path.starts_with("/api/purchase_receipts/")
            || path.starts_with("/api/peppol/")
            || path.ends_with("_xml")
            || path == "/api/vat_returns/xml";
        match owned.filter(|id| inactive.contains(id)) {
            Some(id) => assert!(
                matches!(refused, Err(Refusal::ModuleInactive(m)) if m == id),
                "{path}"
            ),
            None if matches!(permission, Permission::Grant(..)) => {
                assert!(refused.is_ok(), "{path}")
            }
            None => {}
        }
        if !by_path {
            continue;
        }
        let (status, body) = send(
            &app,
            checker(owner.clone(), &[(user, tenant)]),
            &method.to_uppercase(),
            &path,
            user,
            Some(tenant),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(body["error"]["code"], "module_inactive", "{method} {path}");
        assert_eq!(
            body["error"]["message"],
            obvia::modules::MODULE_INACTIVE,
            "{method} {path}"
        );
        gated += 1;
    }
    // follow-up 14, stock valuation 14, landed costs 7, Peppol, the
    // three Intervat XML files and purchase orders 34.
    if cfg!(feature = "full") {
        assert!(gated > 72, "{gated}");
    }
}
