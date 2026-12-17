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

//! Enforcement (step R2 of `docs/access-control.md`): deny by default.
//!
//! 1. Logged in; a company permission needs an active company.
//! 2. The user is an active member of the company, read per request from
//!    the main database.
//! 3. The company's roles are set up (`access_setup`); if not, the setup
//!    runs again (at most once a minute per company), then the request is
//!    refused with a clear message.
//! 4. A module permission is held by one of the user's roles.
//!
//! The [`Access`] of an allowed request goes into the request for the
//! handler (scopes come in R5).

use super::layer::AccessSource;
use super::repository::{AccessRepositoryProvider, MembershipRepository};
use super::roles::Granted;
use super::{Action, Module, Permission};
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::manager::auth::dto::claims::Claims;
use axum::http::StatusCode;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const NO_PERMISSION: &str = "Nincs jogosultsága ehhez a művelethez";
pub const NOT_A_MEMBER: &str = "Nem tagja ennek a cégnek";
pub const NO_COMPANY: &str = "Nincs kiválasztott cég";
pub const NOT_SET_UP: &str =
    "A cég jogosultságai nincsenek beállítva; forduljon a rendszergazdához";
pub const UNAVAILABLE: &str = "A jogosultságok most nem ellenőrizhetők, próbálja újra később";

/// Where the checks read: the main database (membership) and the company
/// database (roles).
#[derive(Clone)]
pub struct Checker {
    pub members: Arc<dyn MembershipRepository + Send + Sync>,
    pub company: AccessSource,
}

impl std::fmt::Debug for Checker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Checker")
    }
}

impl Checker {
    pub fn of<A: AccessRepositoryProvider + Send + Sync + 'static>(state: &Arc<A>) -> Self {
        let source = state.clone();
        Checker {
            members: state.membership_repo(),
            company: Arc::new(move |tenant_id| source.access_repo(tenant_id)),
        }
    }
}

/// What an allowed request may do, for the handler and the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub user: Uuid,
    pub tenant: Option<Uuid>,
    pub granted: Granted,
    /// Per kind (`journal`, `warehouse`), the ids the user is limited to;
    /// empty: no limit. Filled in R5.
    pub scopes: BTreeMap<String, Vec<Uuid>>,
}

impl Access {
    pub fn allows(&self, module: Module, action: Action) -> bool {
        self.granted.allows(Permission::Grant(module, action))
    }
}

/// Why a request is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotLoggedIn,
    NoCompany,
    NotAMember,
    NotSetUp,
    Missing(Permission),
    /// A record outside the user's scope: 404, so its existence does not
    /// leak (decision 11). Used from R5.
    OutOfScope,
    /// The roles or the membership could not be read: refused (fail closed).
    Unavailable(String),
}

impl Refusal {
    pub fn status(&self) -> StatusCode {
        match self {
            Refusal::NotLoggedIn => StatusCode::UNAUTHORIZED,
            Refusal::OutOfScope => StatusCode::NOT_FOUND,
            Refusal::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::FORBIDDEN,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Refusal::NotLoggedIn => "Hozzáférés megtagadva!",
            Refusal::NoCompany => NO_COMPANY,
            Refusal::NotAMember => NOT_A_MEMBER,
            Refusal::NotSetUp => NOT_SET_UP,
            Refusal::Missing(_) => NO_PERMISSION,
            Refusal::OutOfScope => "A keresett elem nem található",
            Refusal::Unavailable(_) => UNAVAILABLE,
        }
    }

    /// A short reason for the logs and the audit log.
    pub fn reason(&self) -> &'static str {
        match self {
            Refusal::NotLoggedIn => "not_logged_in",
            Refusal::NoCompany => "no_company",
            Refusal::NotAMember => "not_a_member",
            Refusal::NotSetUp => "not_set_up",
            Refusal::Missing(_) => "missing_permission",
            Refusal::OutOfScope => "out_of_scope",
            Refusal::Unavailable(_) => "unavailable",
        }
    }
}

impl From<Refusal> for AppError {
    fn from(refusal: Refusal) -> Self {
        let mut body = json!({"message": refusal.message()});
        if let Refusal::Missing(permission) = &refusal {
            body["permission"] = json!(permission.to_string());
        }
        AppError::new(
            tracing::Level::INFO,
            refusal.status(),
            AppErrorVisibility::UserFacing,
            body,
        )
    }
}

/// True the first time for a key, then again after `every`.
fn once_per(map: &Mutex<HashMap<String, Instant>>, key: String, every: Duration) -> bool {
    let mut seen = map.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = Instant::now();
    match seen.get(&key) {
        Some(at) if now.duration_since(*at) < every => false,
        _ => {
            seen.insert(key, now);
            true
        }
    }
}

static SETUP_RETRIES: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
static LOGGED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);

/// Logs a problem of a whole company once every ten minutes.
pub fn log_company_problem(tenant: Uuid, kind: &str, message: &str) {
    if once_per(
        &LOGGED,
        format!("{tenant}:{kind}"),
        Duration::from_secs(600),
    ) {
        tracing::error!(%tenant, kind, "{message} (logged once every ten minutes)");
    }
}

/// The checks for a request with these claims.
pub async fn check(
    checker: &Checker,
    claims: Option<&Claims>,
    permission: Permission,
) -> Result<Access, Refusal> {
    let claims = claims.ok_or(Refusal::NotLoggedIn)?;
    match permission {
        Permission::SelfService | Permission::Instance | Permission::InNamedCompany(..) => {
            Ok(Access {
                user: claims.sub(),
                tenant: None,
                granted: Granted::default(),
                scopes: BTreeMap::new(),
            })
        }
        Permission::Grant(..) | Permission::Member | Permission::Derived => {
            let tenant = claims.active_tenant().ok_or(Refusal::NoCompany)?;
            check_in(checker, claims.sub(), tenant, permission).await
        }
    }
}

/// The checks in a given company (the active one, or the one a request
/// names, as company delete does).
pub async fn check_in(
    checker: &Checker,
    user: Uuid,
    tenant: Uuid,
    permission: Permission,
) -> Result<Access, Refusal> {
    let unavailable = |e: crate::common::error::RepositoryError| {
        log_company_problem(tenant, "unavailable", &format!("access not checked: {e}"));
        Refusal::Unavailable(e.to_string())
    };
    if !checker
        .members
        .is_active_member(user, tenant)
        .await
        .map_err(unavailable)?
    {
        return Err(Refusal::NotAMember);
    }
    let repo = (checker.company)(tenant).map_err(unavailable)?;
    let (mut granted, mut complete) = repo.check(user).await.map_err(unavailable)?;
    if complete != Some(true) {
        if once_per(&SETUP_RETRIES, tenant.to_string(), Duration::from_secs(60)) {
            let members = checker
                .members
                .company_members(tenant)
                .await
                .map_err(unavailable)?;
            match repo.prepare(&members).await {
                Ok(report) if report.problems.is_empty() => {
                    tracing::info!(%tenant, "roles of the company set up again");
                }
                Ok(report) => log_company_problem(
                    tenant,
                    "not_set_up",
                    &format!(
                        "the roles of the company are not set up: {:?}",
                        report.problems
                    ),
                ),
                Err(e) => log_company_problem(
                    tenant,
                    "not_set_up",
                    &format!("the roles of the company could not be set up: {e}"),
                ),
            }
            (granted, complete) = repo.check(user).await.map_err(unavailable)?;
        }
        if complete != Some(true) {
            log_company_problem(
                tenant,
                "refused_not_set_up",
                "requests refused: the roles of the company are not set up (see access_setup)",
            );
            return Err(Refusal::NotSetUp);
        }
    }
    let needed = match permission {
        Permission::Grant(module, action) | Permission::InNamedCompany(module, action) => {
            Some(Permission::Grant(module, action))
        }
        _ => None,
    };
    if let Some(needed) = needed
        && !granted.allows(needed)
    {
        return Err(Refusal::Missing(permission));
    }
    Ok(Access {
        user,
        tenant: Some(tenant),
        granted,
        scopes: BTreeMap::new(),
    })
}

/// For handlers and services: the checks of `permission` in the active
/// company, through the application state.
pub async fn authorize<A: AccessRepositoryProvider + Send + Sync + 'static>(
    state: &Arc<A>,
    claims: &Claims,
    permission: Permission,
) -> Result<Access, Refusal> {
    check(&Checker::of(state), Some(claims), permission).await
}

/// The module whose records a comment or an activity feed belongs to
/// (`commentable_type`, `resource_type`).
pub fn module_of_resource(resource: &str) -> Option<Module> {
    Some(match resource {
        "customers" => Module::Contacts,
        "warehouses" => Module::Warehouses,
        "taxes" => Module::Taxes,
        "products" | "services" => Module::Products,
        "inventory" | "inventory_movements" => Module::Stock,
        "inventory_reservations" => Module::StockReservations,
        "tasks" | "worksheets" | "handover_and_acceptance" => Module::Work,
        _ => return None,
    })
}

/// Refused requests in `access_audit`: at most one entry per user, route
/// and minute; the entry counts the refusals left out before it.
pub async fn audit_refusal(
    checker: &Checker,
    tenant: Uuid,
    user: Uuid,
    method: &str,
    route: &str,
    permission: Permission,
    refusal: &Refusal,
) {
    static WINDOWS: LazyLock<Mutex<HashMap<String, (Instant, u64)>>> =
        LazyLock::new(Default::default);
    let key = format!("{tenant}:{user}:{method}:{route}");
    let suppressed = {
        let mut windows = WINDOWS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = Instant::now();
        let entry = windows
            .entry(key)
            .or_insert((now - Duration::from_secs(61), 0));
        if now.duration_since(entry.0) < Duration::from_secs(60) {
            entry.1 += 1;
            return;
        }
        let suppressed = entry.1;
        *entry = (now, 0);
        suppressed
    };
    let detail = json!({
        "route": route,
        "method": method,
        "permission": permission.to_string(),
        "reason": refusal.reason(),
        "suppressed_before": suppressed,
    });
    let written = match (checker.company)(tenant) {
        Ok(repo) => repo.record_denied(user, detail).await,
        Err(e) => Err(e),
    };
    if let Err(e) = written {
        log_company_problem(
            tenant,
            "audit",
            &format!("refusal not written to access_audit: {e}"),
        );
    }
}

/// For the comments and the activity feed: view on the module of the
/// record (`commentable_type`, `resource_type`) in the active company.
pub async fn require_view_of(
    checker: &Checker,
    claims: &Claims,
    resource: &str,
) -> Result<Access, Refusal> {
    let permission = match module_of_resource(resource) {
        Some(module) => Permission::Grant(module, Action::View),
        // An unknown type is refused by the input check; only membership.
        None => Permission::Member,
    };
    check(checker, Some(claims), permission).await
}

/// Test only: a checker that a test puts in the request; the permission
/// layer then uses it instead of the one of the application state.
#[cfg(test)]
#[derive(Clone)]
pub struct TestChecker(pub Checker);
