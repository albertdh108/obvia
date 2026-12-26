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
use super::repository::{AccessRepositoryProvider, Membership, MembershipRepository, UserState};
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
pub const COMPANY_GONE: &str = "Ez a cég már nem létezik";
pub const USER_INACTIVE: &str = "A felhasználói fiók nem aktív";
pub const TWO_FACTOR_SETUP: &str = "Kétlépcsős azonosítás beállítása szükséges";
pub const TWO_FACTOR_LOGIN: &str = "Jelentkezzen be újra a kétlépcsős azonosító kóddal";

/// Who must log in with a second factor (decision 17): enforced outside
/// the handler tests; `grace` lets a user whose role newly requires it work
/// on for a while (`auth.two_factor_grace_hours`, default 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TwoFactorPolicy {
    pub enforced: bool,
    pub grace: chrono::Duration,
}

impl Default for TwoFactorPolicy {
    fn default() -> Self {
        TwoFactorPolicy {
            enforced: true,
            grace: chrono::Duration::zero(),
        }
    }
}

impl TwoFactorPolicy {
    pub fn with_grace_hours(hours: u64) -> Self {
        TwoFactorPolicy {
            enforced: true,
            grace: chrono::Duration::hours(i64::try_from(hours).unwrap_or(i64::MAX / 3_600_000)),
        }
    }

    /// Test only: the handler tests run without the second factor.
    #[cfg(any(test, feature = "test-support"))]
    pub fn off() -> Self {
        TwoFactorPolicy {
            enforced: false,
            grace: chrono::Duration::zero(),
        }
    }
}

/// Where the checks read: the main database (membership) and the company
/// database (roles).
#[derive(Clone)]
pub struct Checker {
    pub members: Arc<dyn MembershipRepository + Send + Sync>,
    pub company: AccessSource,
    /// Whether any user may create a company (decision 16); off: only a
    /// systeembeheerder.
    pub self_service_companies: bool,
    pub two_factor: TwoFactorPolicy,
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
            self_service_companies: state.self_service_companies(),
            two_factor: state.two_factor_policy(),
        }
    }
}

/// The checker of a request: the state's; in the tests, the one the
/// request carries ([`TestChecker`]), as the permission layer does.
pub fn checker_for<A: AccessRepositoryProvider + Send + Sync + 'static>(
    state: &Arc<A>,
    extensions: &axum::http::Extensions,
) -> Checker {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(test) = extensions.get::<TestChecker>() {
        return test.0.clone();
    }
    let _ = extensions;
    Checker::of(state)
}

/// Carries the checker a test put in `from` ([`TestChecker`]) to `to`, for
/// a request a module makes in process on behalf of another (an approved
/// request of an integration); nothing outside the tests.
pub fn carry_test_checker(from: &axum::http::Extensions, to: &mut axum::http::Extensions) {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(test) = from.get::<TestChecker>() {
        to.insert(test.clone());
    }
    let _ = (from, to);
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
    /// The user's own state, read once per request by the checks (also in
    /// a company, for the second factor).
    pub user_state: Option<UserState>,
    /// When the user's sessions were last ended, read with the membership.
    pub sessions_revoked_at: Option<chrono::DateTime<chrono::Utc>>,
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
    /// The company in the token or the request is deleted.
    CompanyGone,
    /// The user is deleted, suspended, disabled or locked.
    UserInactive,
    NotSetUp,
    Missing(Permission),
    /// A record outside the user's scope: 404, so its existence does not
    /// leak (decision 11). Used from R5.
    OutOfScope,
    /// The roles or the membership could not be read: refused (fail closed).
    Unavailable(String),
    /// The user's role requires the second factor and it is not set up:
    /// only its setup is open (decision 17).
    TwoFactorSetup,
    /// The second factor is set up, but this token's login did not pass it
    /// (a token from before the setup): log in again with a code.
    TwoFactorLogin,
    /// The module (an app, ADR 0017) is not active for the company: 404,
    /// as for a route that does not exist.
    ModuleInactive(&'static str),
}

impl Refusal {
    pub fn status(&self) -> StatusCode {
        match self {
            Refusal::NotLoggedIn => StatusCode::UNAUTHORIZED,
            Refusal::OutOfScope | Refusal::ModuleInactive(_) => StatusCode::NOT_FOUND,
            Refusal::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::FORBIDDEN,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Refusal::NotLoggedIn => "Hozzáférés megtagadva!",
            Refusal::NoCompany => NO_COMPANY,
            Refusal::NotAMember => NOT_A_MEMBER,
            Refusal::CompanyGone => COMPANY_GONE,
            Refusal::UserInactive => USER_INACTIVE,
            Refusal::NotSetUp => NOT_SET_UP,
            Refusal::Missing(_) => NO_PERMISSION,
            Refusal::OutOfScope => "A keresett elem nem található",
            Refusal::Unavailable(_) => UNAVAILABLE,
            Refusal::TwoFactorSetup => TWO_FACTOR_SETUP,
            Refusal::TwoFactorLogin => TWO_FACTOR_LOGIN,
            Refusal::ModuleInactive(_) => crate::modules::MODULE_INACTIVE,
        }
    }

    /// A short reason for the logs and the audit log.
    pub fn reason(&self) -> &'static str {
        match self {
            Refusal::NotLoggedIn => "not_logged_in",
            Refusal::NoCompany => "no_company",
            Refusal::NotAMember => "not_a_member",
            Refusal::CompanyGone => "company_gone",
            Refusal::UserInactive => "user_inactive",
            Refusal::NotSetUp => "not_set_up",
            Refusal::Missing(_) => "missing_permission",
            Refusal::OutOfScope => "out_of_scope",
            Refusal::Unavailable(_) => "unavailable",
            Refusal::TwoFactorSetup => "two_factor_setup_required",
            Refusal::TwoFactorLogin => "two_factor_login_required",
            Refusal::ModuleInactive(_) => "module_inactive",
        }
    }
}

impl From<Refusal> for AppError {
    fn from(refusal: Refusal) -> Self {
        let mut body = json!({"message": refusal.message()});
        if let Refusal::Missing(permission) = &refusal {
            body["permission"] = json!(permission.to_string());
        }
        if matches!(refusal, Refusal::TwoFactorSetup | Refusal::TwoFactorLogin) {
            body["code"] = json!(refusal.reason());
        }
        if let Refusal::ModuleInactive(module) = &refusal {
            body["code"] = json!(refusal.reason());
            body["module"] = json!(module);
        }
        AppError::new(
            tracing::Level::INFO,
            refusal.status(),
            AppErrorVisibility::UserFacing,
            body,
        )
    }
}

/// Lets a key pass once per window and counts what it held back. The keys
/// whose window has passed are pruned at most once per window, so the map
/// does not grow with every user and route ever seen; a key with held-back
/// refusals is kept for up to 60 windows, so its count is not lost at once.
pub struct Throttle {
    every: Duration,
    state: Mutex<ThrottleState>,
}

struct ThrottleState {
    seen: HashMap<String, (Instant, u64)>,
    pruned: Instant,
}

impl Throttle {
    pub fn new(every: Duration) -> Self {
        Throttle {
            every,
            state: Mutex::new(ThrottleState {
                seen: HashMap::new(),
                pruned: Instant::now(),
            }),
        }
    }

    /// `Some(held back since the last pass)` when the key passes now.
    pub fn pass(&self, key: String) -> Option<u64> {
        self.pass_if(key, || true)
    }

    /// As [`Throttle::pass`], but a key that would pass passes only when
    /// `gate` agrees; otherwise it is counted as held back (its count is
    /// kept for the next pass) and asks the gate again next time.
    pub fn pass_if(&self, key: String, gate: impl FnOnce() -> bool) -> Option<u64> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = Instant::now();
        let every = self.every;
        if now.duration_since(state.pruned) >= every {
            state.seen.retain(|_, (at, held)| {
                let age = now.duration_since(*at);
                age < every || (*held > 0 && age < every * 60)
            });
            state.pruned = now;
        }
        match state.seen.get_mut(&key) {
            Some((at, held)) if now.duration_since(*at) < every => {
                *held += 1;
                None
            }
            Some((at, held)) => {
                if !gate() {
                    *held += 1;
                    return None;
                }
                let before = *held;
                *at = now;
                *held = 0;
                Some(before)
            }
            None => {
                if !gate() {
                    // Remembered as held back, and due at once.
                    state
                        .seen
                        .insert(key, (now.checked_sub(every).unwrap_or(now), 1));
                    return None;
                }
                state.seen.insert(key, (now, 0));
                Some(0)
            }
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .seen
            .len()
    }
}

/// Lets a key pass at most `limit` times per window; the window starts at
/// the key's first pass. Keys whose window has passed are pruned at most
/// once per window.
pub struct Budget {
    limit: u32,
    every: Duration,
    state: Mutex<BudgetState>,
}

/// Per key the start of its window and its passes; when last pruned.
type BudgetState = (HashMap<String, (Instant, u32)>, Instant);

impl Budget {
    pub fn new(limit: u32, every: Duration) -> Self {
        Budget {
            limit,
            every,
            state: Mutex::new((HashMap::new(), Instant::now())),
        }
    }

    pub fn pass(&self, key: String) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (seen, pruned) = &mut *state;
        let now = Instant::now();
        let every = self.every;
        if now.duration_since(*pruned) >= every {
            seen.retain(|_, (at, _)| now.duration_since(*at) < every);
            *pruned = now;
        }
        let entry = seen.entry(key).or_insert((now, 0));
        if now.duration_since(entry.0) >= every {
            *entry = (now, 0);
        }
        if entry.1 >= self.limit {
            return false;
        }
        entry.1 += 1;
        true
    }
}

/// Refusal entries one user may add to one company's audit log per minute,
/// over all routes together (the throttle allows one per route).
pub const DENIED_PER_USER_MINUTE: u32 = 20;

static SETUP_RETRIES: LazyLock<Throttle> = LazyLock::new(|| Throttle::new(Duration::from_secs(60)));
static LOGGED: LazyLock<Throttle> = LazyLock::new(|| Throttle::new(Duration::from_secs(600)));
static AUDITED: LazyLock<Throttle> = LazyLock::new(|| Throttle::new(Duration::from_secs(60)));
static DENIED_BUDGET: LazyLock<Budget> =
    LazyLock::new(|| Budget::new(DENIED_PER_USER_MINUTE, Duration::from_secs(60)));

/// Logs a problem of a whole company once every ten minutes.
pub fn log_company_problem(tenant: Uuid, kind: &str, message: &str) {
    if LOGGED.pass(format!("{tenant}:{kind}")).is_some() {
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
    if let Some(key) = claims.key() {
        return check_key(checker, claims, key, permission).await;
    }
    match permission {
        // Outside a company: the user's own state, read per request; the
        // named company is checked by the handler (`Gate::check_in`).
        Permission::SelfService
        | Permission::TwoFactorSetup
        | Permission::Instance
        | Permission::InNamedCompany(..) => {
            let state = user_state(checker, claims.sub()).await?;
            if !state.active {
                return Err(Refusal::UserInactive);
            }
            session_current(claims, state.sessions_revoked_at)?;
            // Only the setup of the second factor (and what its screen
            // needs) is open without it.
            if permission != Permission::TwoFactorSetup {
                two_factor(checker, claims, &state, false)?;
            }
            if permission == Permission::Instance
                && !checker.self_service_companies
                && !state.instance_admin
            {
                return Err(Refusal::Missing(permission));
            }
            Ok(Access {
                user: claims.sub(),
                tenant: None,
                granted: Granted::default(),
                scopes: BTreeMap::new(),
                user_state: Some(state),
                sessions_revoked_at: state.sessions_revoked_at,
            })
        }
        Permission::Grant(..) | Permission::Member | Permission::Derived => {
            let tenant = claims.active_tenant().ok_or(Refusal::NoCompany)?;
            let access = check_in(checker, claims.sub(), tenant, permission).await?;
            with_two_factor(checker, claims, access).await
        }
    }
}

async fn user_state(checker: &Checker, user: Uuid) -> Result<UserState, Refusal> {
    checker.members.user_state(user).await.map_err(|e| {
        tracing::error!("user state not read: {e}");
        Refusal::Unavailable(e.to_string())
    })
}

/// The second factor after the checks in a company: a bedrijfsbeheerder
/// (every permission) needs it there; the first time, the requirement is
/// recorded for the routes outside a company too.
async fn with_two_factor(
    checker: &Checker,
    claims: &Claims,
    mut access: Access,
) -> Result<Access, Refusal> {
    // The membership query brought the end of the sessions along; the
    // user row is read again only when the second factor is enforced.
    session_current(claims, access.sessions_revoked_at)?;
    if !checker.two_factor.enforced {
        return Ok(access);
    }
    let mut state = user_state(checker, claims.sub()).await?;
    session_current(claims, state.sessions_revoked_at)?;
    if access.granted.all && state.two_factor_required_at.is_none() {
        checker
            .members
            .mark_two_factor_required(claims.sub())
            .await
            .map_err(|e| {
                tracing::error!("two-factor requirement not recorded: {e}");
                Refusal::Unavailable(e.to_string())
            })?;
        state.two_factor_required_at = Some(chrono::Utc::now());
    }
    two_factor(checker, claims, &state, access.granted.all)?;
    access.user_state = Some(state);
    Ok(access)
}

/// A token issued before the user's sessions were ended (password reset,
/// second factor off or reset) no longer passes: the user logs in again.
/// Compared in milliseconds: the token's id is a UUIDv7, whose timestamp
/// is when it was issued (`iat` has whole seconds only, so a login right
/// after a reset in the same second would be refused, and a token from
/// just before it accepted).
pub fn session_current(
    claims: &Claims,
    revoked_at: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<(), Refusal> {
    match revoked_at {
        Some(at) if issued_ms(claims) < at.timestamp_millis() => Err(Refusal::NotLoggedIn),
        _ => Ok(()),
    }
}

/// When the token was issued, in milliseconds since the epoch.
fn issued_ms(claims: &Claims) -> i64 {
    match claims.jti().get_timestamp() {
        Some(ts) => {
            let (secs, nanos) = ts.to_unix();
            secs as i64 * 1000 + i64::from(nanos / 1_000_000)
        }
        None => claims.iat() as i64 * 1000,
    }
}

/// Whether the token may pass with respect to the second factor: not
/// required, or passed at this login while it is on, or within the grace
/// period while it is not set up yet.
pub fn two_factor(
    checker: &Checker,
    claims: &Claims,
    state: &UserState,
    company_admin: bool,
) -> Result<(), Refusal> {
    two_factor_at(checker, claims, state, company_admin, chrono::Utc::now())
}

pub fn two_factor_at(
    checker: &Checker,
    claims: &Claims,
    state: &UserState,
    company_admin: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), Refusal> {
    let policy = checker.two_factor;
    if !policy.enforced {
        return Ok(());
    }
    let required = state.instance_admin || company_admin || state.two_factor_required_at.is_some();
    if !required {
        return Ok(());
    }
    if state.two_factor_on {
        // Passed at this login, with the current setup: a token from before
        // the second factor was turned off, on again or reset does not pass.
        return if claims.mfa() && claims.mfa_epoch() == state.two_factor_epoch {
            Ok(())
        } else {
            Err(Refusal::TwoFactorLogin)
        };
    }
    // The grace runs from the recorded requirement; without a record (a
    // systeembeheerder from before R4c), none.
    if let Some(since) = state.two_factor_required_at
        && policy.grace > chrono::Duration::zero()
        && now < since + policy.grace
    {
        return Ok(());
    }
    Err(Refusal::TwoFactorSetup)
}

/// Only the membership: an active member of a company that is not deleted.
pub async fn check_member(checker: &Checker, user: Uuid, tenant: Uuid) -> Result<(), Refusal> {
    membership(checker, user, tenant).await.map(|_| ())
}

async fn membership(checker: &Checker, user: Uuid, tenant: Uuid) -> Result<Membership, Refusal> {
    let unavailable = |e: crate::common::error::RepositoryError| {
        log_company_problem(
            tenant,
            "unavailable",
            &format!("membership not checked: {e}"),
        );
        Refusal::Unavailable(e.to_string())
    };
    if let Some(membership) = checker
        .members
        .active_membership(user, tenant)
        .await
        .map_err(unavailable)?
    {
        return Ok(membership);
    }
    if checker
        .members
        .company_exists(tenant)
        .await
        .map_err(unavailable)?
    {
        Err(Refusal::NotAMember)
    } else {
        Err(Refusal::CompanyGone)
    }
}

/// The checks of an API key's request (decision 32): the key's scopes
/// first, then the roles of its integration in the key's company, as for
/// a user but without the membership of the main database (the key layer
/// checked the key, its integration and its company on this request) and
/// without the second factor (an integration never holds the
/// bedrijfsbeheerder role). What the handler sees is narrowed to the
/// scopes, so its own checks follow them too.
async fn check_key(
    checker: &Checker,
    claims: &Claims,
    key: &crate::integrations::KeyGrant,
    permission: Permission,
) -> Result<Access, Refusal> {
    let tenant = claims.active_tenant().ok_or(Refusal::NoCompany)?;
    if !key.allows(permission) {
        return Err(Refusal::Missing(permission));
    }
    let mut access = roles_in(checker, key.integration_id, tenant, permission, None).await?;
    if access.granted.all {
        return Err(Refusal::Missing(permission));
    }
    access.granted = key.narrow(&access.granted);
    Ok(access)
}

/// The checks in a given company (the active one, or the one a request
/// names, as company delete does).
pub async fn check_in(
    checker: &Checker,
    user: Uuid,
    tenant: Uuid,
    permission: Permission,
) -> Result<Access, Refusal> {
    let membership = membership(checker, user, tenant).await?;
    roles_in(
        checker,
        user,
        tenant,
        permission,
        membership.sessions_revoked_at,
    )
    .await
}

/// The roles part of [`check_in`]: the company is set up, a role holds the
/// permission, and the module that owns it is active.
async fn roles_in(
    checker: &Checker,
    user: Uuid,
    tenant: Uuid,
    permission: Permission,
    sessions_revoked_at: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<Access, Refusal> {
    let unavailable = |e: crate::common::error::RepositoryError| {
        log_company_problem(tenant, "unavailable", &format!("access not checked: {e}"));
        Refusal::Unavailable(e.to_string())
    };
    let repo = (checker.company)(tenant).map_err(unavailable)?;
    let (mut granted, mut complete) = repo.check(user).await.map_err(unavailable)?;
    if complete != Some(true) {
        if SETUP_RETRIES.pass(tenant.to_string()).is_some() {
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
    // Role AND module (ADR 0017): a permission of an access module that
    // only an inactive app uses is refused, whatever the roles.
    if let Some(Permission::Grant(module, _)) = needed
        && let Some(owner) = crate::modules::owner_of(module)
        && repo
            .inactive_modules()
            .await
            .map_err(unavailable)?
            .iter()
            .any(|m| m == owner.id)
    {
        return Err(Refusal::ModuleInactive(owner.id));
    }
    Ok(Access {
        user,
        tenant: Some(tenant),
        granted,
        scopes: BTreeMap::new(),
        user_state: None,
        sessions_revoked_at,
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
/// and minute, and at most `DENIED_PER_USER_MINUTE` per user and minute in
/// all; the entry counts the refusals left out before it on its route.
/// Beyond the budget a refusal is only in the server log.
#[allow(clippy::too_many_arguments)]
pub async fn audit_refusal(
    checker: &Checker,
    tenant: Uuid,
    user: Uuid,
    method: &str,
    route: &str,
    permission: Permission,
    refusal: &Refusal,
    channel: Option<&str>,
) {
    // The budget is asked only for a refusal the throttle would write, and
    // one it refuses stays counted as held back on its route.
    let mut over_budget = false;
    let Some(suppressed) = AUDITED.pass_if(format!("{tenant}:{user}:{method}:{route}"), || {
        let ok = DENIED_BUDGET.pass(format!("{tenant}:{user}"));
        over_budget = !ok;
        ok
    }) else {
        if over_budget {
            tracing::warn!(%tenant, %user, route, "refusal not audited: per-user budget used");
        }
        return;
    };
    let mut detail = json!({
        "route": route,
        "method": method,
        "permission": permission.to_string(),
        "reason": refusal.reason(),
        "suppressed_before": suppressed,
    });
    // A tool call of the MCP server (docs/mcp.md): the same route, marked.
    if let Some(channel) = channel {
        detail["channel"] = json!(channel);
    }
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

/// Logs a refusal and writes it, throttled, to the company's audit log
/// when it concerns a company the user asked for (not for a missing login,
/// a deleted company or an unreadable database).
pub async fn refused(
    checker: &Checker,
    user: Option<Uuid>,
    tenant: Option<Uuid>,
    method: &str,
    route: &str,
    permission: Permission,
    refusal: &Refusal,
) {
    refused_via(
        checker, user, tenant, method, route, permission, refusal, None,
    )
    .await;
}

/// [`refused`] for a request that came in through a channel other than the
/// route itself (the MCP server: `Some("mcp")`), which the audit entry
/// names.
#[allow(clippy::too_many_arguments)]
pub async fn refused_via(
    checker: &Checker,
    user: Option<Uuid>,
    tenant: Option<Uuid>,
    method: &str,
    route: &str,
    permission: Permission,
    refusal: &Refusal,
    channel: Option<&str>,
) {
    tracing::info!(
        channel,
        %permission,
        method,
        route,
        ?user,
        ?tenant,
        reason = refusal.reason(),
        "access refused"
    );
    if let (Some(user), Some(tenant)) = (user, tenant)
        && matches!(
            refusal,
            Refusal::Missing(_) | Refusal::NotAMember | Refusal::NotSetUp
        )
    {
        audit_refusal(
            checker, tenant, user, method, route, permission, refusal, channel,
        )
        .await;
    }
}

/// The checks a handler makes itself, after the route's permission: put in
/// the request by the permission layer, with the route, so a refusal here
/// is logged and audited like one of the layer.
#[derive(Clone, Debug)]
pub struct Gate {
    pub checker: Checker,
    pub method: String,
    pub route: String,
    /// The channel of a key's request, for the audit log
    /// ([`crate::integrations::Channel::audit_key`]).
    pub channel: Option<&'static str>,
}

impl Gate {
    /// `permission` in a given company (company delete names one).
    pub async fn check_in(
        &self,
        claims: &Claims,
        tenant: Uuid,
        permission: Permission,
    ) -> Result<Access, Refusal> {
        let user = claims.sub();
        // A key works only in its own company, on its own routes.
        if claims.key().is_some() {
            let refused = Err(Refusal::Missing(permission));
            return self
                .audit(Some(user), Some(tenant), permission, refused)
                .await;
        }
        let result = match check_in(&self.checker, user, tenant, permission).await {
            Ok(access) => with_two_factor(&self.checker, claims, access).await,
            Err(refusal) => Err(refusal),
        };
        self.audit(Some(user), Some(tenant), permission, result)
            .await
    }

    /// Only the membership of a given company (activating it).
    pub async fn check_member(&self, user: Uuid, tenant: Uuid) -> Result<(), Refusal> {
        let result = check_member(&self.checker, user, tenant).await;
        if let Err(refusal) = &result {
            refused_via(
                &self.checker,
                Some(user),
                Some(tenant),
                &self.method,
                &self.route,
                Permission::Member,
                refusal,
                self.channel,
            )
            .await;
        }
        result
    }

    /// `permission` in the active company.
    pub async fn check(&self, claims: &Claims, permission: Permission) -> Result<Access, Refusal> {
        let result = check(&self.checker, Some(claims), permission).await;
        self.audit(
            Some(claims.sub()),
            claims.active_tenant(),
            permission,
            result,
        )
        .await
    }

    /// View on the module whose records a select list shows.
    pub async fn check_select_list(
        &self,
        claims: &Claims,
        list: Option<&str>,
    ) -> Result<(), Refusal> {
        match list.and_then(select_list_permission) {
            Some(permission) => self.check(claims, permission).await.map(|_| ()),
            None => Ok(()),
        }
    }

    /// View on the module of a record (`commentable_type`, `resource_type`).
    pub async fn require_view_of(
        &self,
        claims: &Claims,
        resource: &str,
    ) -> Result<Access, Refusal> {
        self.check(claims, view_of(resource)).await
    }

    /// A refusal the handler decides itself (e.g. not the author), logged
    /// and audited like the others.
    pub async fn refuse(&self, claims: &Claims, permission: Permission) -> Refusal {
        let refusal = Refusal::Missing(permission);
        refused_via(
            &self.checker,
            Some(claims.sub()),
            claims.active_tenant(),
            &self.method,
            &self.route,
            permission,
            &refusal,
            self.channel,
        )
        .await;
        refusal
    }

    async fn audit(
        &self,
        user: Option<Uuid>,
        tenant: Option<Uuid>,
        permission: Permission,
        result: Result<Access, Refusal>,
    ) -> Result<Access, Refusal> {
        if let Err(refusal) = &result {
            refused_via(
                &self.checker,
                user,
                tenant,
                &self.method,
                &self.route,
                permission,
                refusal,
                self.channel,
            )
            .await;
        }
        result
    }
}

/// The extra permission a select list of another module's records needs
/// (`?list=` of the `select_list` routes): the list shows those records.
/// Reference lists (taxes, currencies, countries, units, makes) need none.
pub fn select_list_permission(list: &str) -> Option<Permission> {
    let module = match list {
        "worksheets" => Module::Work,
        "customers" => Module::Contacts,
        "services" | "products" => Module::Products,
        "warehouses" => Module::Warehouses,
        "inventory" => Module::Stock,
        _ => return None,
    };
    Some(Permission::Grant(module, Action::View))
}

/// The permission to see a record of a type (`commentable_type`,
/// `resource_type`); an unknown type needs only membership (its input check
/// refuses it).
pub fn view_of(resource: &str) -> Permission {
    match module_of_resource(resource) {
        Some(module) => Permission::Grant(module, Action::View),
        None => Permission::Member,
    }
}

/// For the comments and the activity feed: view on the module of the
/// record (`commentable_type`, `resource_type`) in the active company.
pub async fn require_view_of(
    checker: &Checker,
    claims: &Claims,
    resource: &str,
) -> Result<Access, Refusal> {
    check(checker, Some(claims), view_of(resource)).await
}

/// Test only: a checker that a test puts in the request; the permission
/// layer then uses it instead of the one of the application state.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone)]
pub struct TestChecker(pub Checker);

#[cfg(test)]
mod session_tests {
    use super::*;

    /// Claims whose id is a UUIDv7 of `at` (to the millisecond).
    fn claims_issued_at(at: chrono::DateTime<chrono::Utc>) -> Claims {
        let iat = at.timestamp();
        let ts =
            uuid::Timestamp::from_unix(uuid::NoContext, iat as u64, at.timestamp_subsec_nanos());
        Claims::new(
            Uuid::now_v7(),
            (iat + 300) as usize,
            iat as usize,
            iat as usize,
            "obvia".into(),
            "obvia-api".into(),
            Uuid::new_v7(ts),
            "hu".into(),
            chrono_tz::Europe::Brussels,
            None,
            None,
        )
    }

    #[test]
    fn a_token_from_before_the_sessions_were_ended_is_refused() {
        let now = chrono::Utc::now();
        let before = claims_issued_at(now - chrono::Duration::seconds(60));
        let after = claims_issued_at(now + chrono::Duration::seconds(1));
        assert!(matches!(
            session_current(&before, Some(now)),
            Err(Refusal::NotLoggedIn)
        ));
        assert!(session_current(&after, Some(now)).is_ok());
        assert!(session_current(&before, None).is_ok());
    }

    #[test]
    fn within_one_second_the_milliseconds_decide() {
        use chrono::TimeZone;
        let second = chrono::Utc.timestamp_opt(1_798_000_000, 0).unwrap();
        let ms = |n: i64| second + chrono::Duration::milliseconds(n);
        let revoked = ms(500);
        // Issued at .200 of the same second: before the reset, refused.
        assert!(matches!(
            session_current(&claims_issued_at(ms(200)), Some(revoked)),
            Err(Refusal::NotLoggedIn)
        ));
        // Issued at .800 of the same second: the login after it passes.
        assert!(session_current(&claims_issued_at(ms(800)), Some(revoked)).is_ok());
        // The same millisecond passes.
        assert!(session_current(&claims_issued_at(ms(500)), Some(revoked)).is_ok());
    }
}
