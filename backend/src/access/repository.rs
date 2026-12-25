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

//! The roles in the company database and the systeembeheerder flag in the
//! main database (step R1 of `docs/access-control.md`).

use super::roles::{
    BEDRIJFSBEHEERDER, Granted, LID_OVERGANG, STANDARD_ROLES, StandardRole, role_for_membership,
};
use crate::common::database::PoolManager;
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::manager::two_factor::repository::TwoFactorRepository;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{Connection, PgConnection, PgPool};
use std::collections::BTreeSet;
use std::sync::Arc;
use uuid::Uuid;

/// A member of a company, from `user_tenants` and `users` of the main
/// database: what the company database needs to give him his roles.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Member {
    pub user_id: Uuid,
    /// `user_tenants.role`: `owner`, `member`, `accountant`, ...
    pub role: String,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub status: String,
    pub locale: String,
    pub email_verified_at: Option<DateTime<Utc>>,
}

/// The active members of one company and its creator
/// (`tenants.created_by`).
#[derive(Debug, Clone)]
pub struct CompanyMembers {
    pub created_by: Uuid,
    pub members: Vec<Member>,
}

/// What [`AccessRepository::prepare`] changed and found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrepareReport {
    pub roles_created: usize,
    pub roles_changed: usize,
    /// User and role key of each grant by the migration.
    pub grants: Vec<(Uuid, &'static str)>,
    /// Worth knowing, nothing is missing (an unknown `user_tenants.role`).
    pub warnings: Vec<String>,
    /// Why the company is not set up; stored in `access_setup`.
    pub problems: Vec<String>,
}

impl PrepareReport {
    pub fn changed(&self) -> bool {
        self.roles_created + self.roles_changed + self.grants.len() > 0
    }
}

/// The row of `access_setup`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupState {
    pub complete: bool,
    pub problems: Vec<String>,
}

#[async_trait]
pub trait AccessRepository: Send + Sync {
    /// The permissions of the user in this company: the sum of his roles.
    async fn granted(&self, user_id: Uuid) -> RepositoryResult<Granted>;
    /// Writes the standard roles from the code and gives each member who
    /// never had a role the role of his `user_tenants.role`. Idempotent:
    /// a second run changes nothing. One member or role that fails does not
    /// stop the others; the problems are stored in `access_setup`.
    async fn prepare(&self, company: &CompanyMembers) -> RepositoryResult<PrepareReport>;
    /// Whether the roles of the company are set up; `None` before the
    /// first [`AccessRepository::prepare`].
    async fn setup(&self) -> RepositoryResult<Option<SetupState>>;
    /// The user's permissions and whether the company is set up, in one
    /// query (every request, R2).
    async fn check(&self, user_id: Uuid) -> RepositoryResult<(Granted, Option<bool>)>;
    /// Appends a `denied` entry to `access_audit`.
    async fn record_denied(&self, user_id: Uuid, detail: serde_json::Value)
    -> RepositoryResult<()>;
    /// The keys of the user's roles, for the screens (`GET /api/access`).
    async fn role_keys(&self, _user_id: Uuid) -> RepositoryResult<Vec<String>> {
        Ok(Vec::new())
    }
    /// The modules (apps) that are not effective for the company
    /// (ADR 0017); none by default, as in the tests.
    async fn inactive_modules(&self) -> RepositoryResult<Vec<String>> {
        Ok(Vec::new())
    }
    /// A new company gets the default set of modules.
    async fn new_company_modules(&self) -> RepositoryResult<()> {
        Ok(())
    }
}

/// Membership in the main database, read per request (R2).
#[async_trait]
pub trait MembershipRepository: Send + Sync {
    /// Whether the user is an active member of the company: the row and the
    /// user not deleted, the row active, the user not blocked.
    async fn is_active_member(&self, user_id: Uuid, tenant_id: Uuid) -> RepositoryResult<bool>;
    /// The membership with what the per-request checks need from the user
    /// row, in one query; `None`: not an active member.
    async fn active_membership(
        &self,
        user_id: Uuid,
        tenant_id: Uuid,
    ) -> RepositoryResult<Option<Membership>> {
        Ok(self
            .is_active_member(user_id, tenant_id)
            .await?
            .then(Membership::default))
    }
    /// The active members and the creator, to set the roles up again.
    async fn company_members(&self, tenant_id: Uuid) -> RepositoryResult<CompanyMembers>;
    /// Whether the company exists and is not deleted; read only after a
    /// refusal, for its message.
    async fn company_exists(&self, _tenant_id: Uuid) -> RepositoryResult<bool> {
        Ok(true)
    }
    /// The user's own state, for the routes outside a company.
    async fn user_state(&self, _user_id: Uuid) -> RepositoryResult<UserState> {
        Ok(UserState {
            active: true,
            ..UserState::default()
        })
    }
    /// Records that a role requires the user's second factor, from now
    /// (kept when already recorded).
    async fn mark_two_factor_required(&self, _user_id: Uuid) -> RepositoryResult<()> {
        Ok(())
    }
}

/// An active membership, read per request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Membership {
    /// When the user's sessions were last ended (`users.sessions_revoked_at`).
    pub sessions_revoked_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A user's state in the main database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UserState {
    /// Exists, not deleted, not `suspended`, `disabled` or `locked`.
    pub active: bool,
    pub instance_admin: bool,
    /// The second factor is on (with a secret).
    pub two_factor_on: bool,
    /// Since when a role requires the second factor (R4c).
    pub two_factor_required_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The setup counter of the second factor (`mfa_epoch`).
    pub two_factor_epoch: i32,
    /// When the user's sessions were last ended; a token issued before is
    /// refused (docs/security.md, "Sessions").
    pub sessions_revoked_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[async_trait]
impl MembershipRepository for PgPool {
    async fn is_active_member(&self, user_id: Uuid, tenant_id: Uuid) -> RepositoryResult<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM user_tenants ut JOIN users u ON u.id = ut.user_id
                            JOIN tenants t ON t.id = ut.tenant_id
                            WHERE ut.user_id = $1 AND ut.tenant_id = $2 AND {ACTIVE_MEMBER}
                              AND t.deleted_at IS NULL)"
        );
        Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(tenant_id)
            .fetch_one(self)
            .await?)
    }
    async fn active_membership(
        &self,
        user_id: Uuid,
        tenant_id: Uuid,
    ) -> RepositoryResult<Option<Membership>> {
        let sql = format!(
            "SELECT u.sessions_revoked_at FROM user_tenants ut JOIN users u ON u.id = ut.user_id
             JOIN tenants t ON t.id = ut.tenant_id
             WHERE ut.user_id = $1 AND ut.tenant_id = $2 AND {ACTIVE_MEMBER}
               AND t.deleted_at IS NULL
             LIMIT 1"
        );
        let row: Option<Option<chrono::DateTime<chrono::Utc>>> =
            sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .bind(user_id)
                .bind(tenant_id)
                .fetch_optional(self)
                .await?;
        Ok(row.map(|sessions_revoked_at| Membership {
            sessions_revoked_at,
        }))
    }
    async fn company_members(&self, tenant_id: Uuid) -> RepositoryResult<CompanyMembers> {
        let created_by: Uuid = sqlx::query_scalar("SELECT created_by FROM tenants WHERE id = $1")
            .bind(tenant_id)
            .fetch_one(self)
            .await?;
        Ok(CompanyMembers {
            created_by,
            members: members(self, tenant_id).await?,
        })
    }
    async fn company_exists(&self, tenant_id: Uuid) -> RepositoryResult<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tenants WHERE id = $1 AND deleted_at IS NULL)",
        )
        .bind(tenant_id)
        .fetch_one(self)
        .await?)
    }
    async fn user_state(&self, user_id: Uuid) -> RepositoryResult<UserState> {
        type Row = (
            bool,
            bool,
            bool,
            Option<chrono::DateTime<chrono::Utc>>,
            i32,
            Option<chrono::DateTime<chrono::Utc>>,
        );
        let row: Option<Row> = sqlx::query_as(
            "SELECT deleted_at IS NULL AND status NOT IN ('suspended', 'disabled', 'locked'),
                    is_instance_admin,
                    is_mfa_enabled AND (mfa_secret_enc IS NOT NULL OR mfa_secret IS NOT NULL),
                    mfa_required_at, mfa_epoch, sessions_revoked_at
             FROM users WHERE id = $1",
        )
        .bind(user_id)
        .fetch_optional(self)
        .await?;
        Ok(row.map_or(
            UserState::default(),
            |(
                active,
                instance_admin,
                two_factor_on,
                two_factor_required_at,
                two_factor_epoch,
                sessions_revoked_at,
            )| {
                UserState {
                    active,
                    instance_admin,
                    two_factor_on,
                    two_factor_required_at,
                    two_factor_epoch,
                    sessions_revoked_at,
                }
            },
        ))
    }
    async fn mark_two_factor_required(&self, user_id: Uuid) -> RepositoryResult<()> {
        TwoFactorRepository::mark_required(self, user_id).await
    }
}

/// Test only: every user holds every permission and nothing is written;
/// the access repository of `MockAppState`.
#[cfg(any(test, feature = "test-support"))]
pub struct AllowAll;

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// Test only: the modules `AllowAll` reports as inactive (ADR 0017).
    pub static ALLOW_ALL_INACTIVE: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(any(test, feature = "test-support"))]
#[async_trait]
impl AccessRepository for AllowAll {
    async fn granted(&self, _user_id: Uuid) -> RepositoryResult<Granted> {
        Ok(Granted::everything())
    }
    async fn prepare(&self, _company: &CompanyMembers) -> RepositoryResult<PrepareReport> {
        Ok(PrepareReport::default())
    }
    async fn setup(&self) -> RepositoryResult<Option<SetupState>> {
        Ok(Some(SetupState {
            complete: true,
            problems: Vec::new(),
        }))
    }
    async fn check(&self, _user_id: Uuid) -> RepositoryResult<(Granted, Option<bool>)> {
        Ok((Granted::everything(), Some(true)))
    }
    async fn record_denied(
        &self,
        _user_id: Uuid,
        _detail: serde_json::Value,
    ) -> RepositoryResult<()> {
        Ok(())
    }
    async fn inactive_modules(&self) -> RepositoryResult<Vec<String>> {
        Ok(ALLOW_ALL_INACTIVE.with(|m| m.borrow().clone()))
    }
}

#[cfg(any(test, feature = "test-support"))]
#[async_trait]
impl MembershipRepository for AllowAll {
    async fn is_active_member(&self, _user_id: Uuid, _tenant_id: Uuid) -> RepositoryResult<bool> {
        Ok(true)
    }
    async fn company_members(&self, _tenant_id: Uuid) -> RepositoryResult<CompanyMembers> {
        Ok(CompanyMembers {
            created_by: Uuid::nil(),
            members: Vec::new(),
        })
    }
}

/// The access repository of a company.
pub trait AccessRepositoryProvider: PoolManager {
    fn access_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn AccessRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    /// Whether any user may create a company (decision 16).
    fn self_service_companies(&self) -> bool {
        true
    }
    fn membership_repo(&self) -> Arc<dyn MembershipRepository + Send + Sync> {
        self.get_main_pool()
    }
    /// Who must use the second factor (decision 17).
    fn two_factor_policy(&self) -> super::check::TwoFactorPolicy {
        super::check::TwoFactorPolicy::default()
    }
}

#[async_trait]
impl AccessRepository for PgPool {
    async fn inactive_modules(&self) -> RepositoryResult<Vec<String>> {
        let mut conn = self.acquire().await?;
        crate::modules::repository::inactive(&mut conn).await
    }
    async fn new_company_modules(&self) -> RepositoryResult<()> {
        let mut conn = self.acquire().await?;
        crate::modules::repository::apply_defaults(&mut conn).await
    }
    async fn role_keys(&self, user_id: Uuid) -> RepositoryResult<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT r.key FROM user_roles ur JOIN roles r ON r.id = ur.role_id
             WHERE ur.user_id = $1 ORDER BY r.key",
        )
        .bind(user_id)
        .fetch_all(self)
        .await?)
    }
    async fn check(&self, user_id: Uuid) -> RepositoryResult<(Granted, Option<bool>)> {
        let (complete, all, pairs): (Option<bool>, bool, Vec<String>) = sqlx::query_as(
            "SELECT (SELECT complete FROM access_setup),
                    COALESCE(bool_or(r.all_permissions), false),
                    COALESCE(array_agg(rp.module || ':' || rp.action)
                             FILTER (WHERE rp.module IS NOT NULL), '{}')
             FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             LEFT JOIN role_permissions rp ON rp.role_id = r.id
             WHERE ur.user_id = $1",
        )
        .bind(user_id)
        .fetch_one(self)
        .await?;
        let pairs = pairs
            .into_iter()
            .filter_map(|pair| {
                pair.split_once(':')
                    .map(|(m, a)| (m.to_string(), a.to_string()))
            })
            .collect();
        Ok((Granted { all, pairs }, complete))
    }

    async fn record_denied(
        &self,
        user_id: Uuid,
        detail: serde_json::Value,
    ) -> RepositoryResult<()> {
        sqlx::query(
            "INSERT INTO access_audit (actor_user_id, actor_kind, event, subject_user_id, detail)
             VALUES ($1, CASE WHEN EXISTS (SELECT 1 FROM integrations WHERE id = $1)
                              THEN 'integration' ELSE 'user' END,
                     'denied', $1, $2)",
        )
        .bind(user_id)
        .bind(detail)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn granted(&self, user_id: Uuid) -> RepositoryResult<Granted> {
        let rows: Vec<(bool, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT r.all_permissions, rp.module, rp.action
             FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             LEFT JOIN role_permissions rp ON rp.role_id = r.id
             WHERE ur.user_id = $1",
        )
        .bind(user_id)
        .fetch_all(self)
        .await?;
        let mut granted = Granted::default();
        for (all, module, action) in rows {
            granted.all |= all;
            if let (Some(module), Some(action)) = (module, action) {
                granted.pairs.insert((module, action));
            }
        }
        Ok(granted)
    }

    async fn prepare(&self, company: &CompanyMembers) -> RepositoryResult<PrepareReport> {
        let mut tx = self.begin().await?;
        // One writer per company; the standard-role guard lets this
        // transaction through.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia.access'))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("SELECT set_config('obvia.access_sync', 'on', true)")
            .execute(&mut *tx)
            .await?;
        let mut report = PrepareReport::default();
        let mut unavailable = BTreeSet::new();
        for role in STANDARD_ROLES {
            let mut savepoint = (*tx).begin().await?;
            match sync_standard_role(&mut savepoint, role, &mut report).await {
                Ok(()) => savepoint.commit().await?,
                Err(e) => {
                    savepoint.rollback().await?;
                    report
                        .problems
                        .push(format!("standard role {}: {e}", role.key));
                    unavailable.insert(role.key);
                }
            }
        }
        migrate_members(&mut tx, company, &unavailable, &mut report).await?;
        sqlx::query(
            "INSERT INTO access_setup (id, complete, problems, checked_at)
             VALUES (true, $1, $2, now())
             ON CONFLICT (id) DO UPDATE
                 SET complete = $1, problems = $2, checked_at = now()",
        )
        .bind(report.problems.is_empty())
        .bind(json!(report.problems))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(report)
    }

    async fn setup(&self) -> RepositoryResult<Option<SetupState>> {
        let row: Option<(bool, serde_json::Value)> =
            sqlx::query_as("SELECT complete, problems FROM access_setup")
                .fetch_optional(self)
                .await?;
        Ok(row.map(|(complete, problems)| SetupState {
            complete,
            problems: serde_json::from_value(problems).unwrap_or_default(),
        }))
    }
}

fn pair_strings(role: &StandardRole) -> BTreeSet<(String, String)> {
    role.pairs()
        .into_iter()
        .map(|(m, a)| (m.key().to_string(), a.key().to_string()))
        .collect()
}

fn pair_list(pairs: &BTreeSet<(String, String)>) -> Vec<String> {
    pairs.iter().map(|(m, a)| format!("{m}:{a}")).collect()
}

async fn audit(
    conn: &mut PgConnection,
    actor_kind: &str,
    event: &str,
    subject_user_id: Option<Uuid>,
    role_id: Option<Uuid>,
    detail: serde_json::Value,
) -> RepositoryResult<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_kind, event, subject_user_id, role_id, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(actor_kind)
    .bind(event)
    .bind(subject_user_id)
    .bind(role_id)
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}

async fn sync_standard_role(
    conn: &mut PgConnection,
    role: &StandardRole,
    report: &mut PrepareReport,
) -> RepositoryResult<()> {
    let wanted = pair_strings(role);
    let existing: Option<(Uuid, String, String, bool, bool)> = sqlx::query_as(
        "SELECT id, name, description, standard, all_permissions FROM roles WHERE key = $1",
    )
    .bind(role.key)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, name, description, standard, all)) = existing else {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO roles (key, name, description, standard, all_permissions)
             VALUES ($1, $2, $3, true, $4) RETURNING id",
        )
        .bind(role.key)
        .bind(role.name)
        .bind(role.description)
        .bind(role.all_permissions())
        .fetch_one(&mut *conn)
        .await?;
        insert_pairs(conn, id, &wanted).await?;
        audit(
            conn,
            "system",
            "role_created",
            None,
            Some(id),
            json!({"key": role.key, "all_permissions": role.all_permissions(),
                   "added": pair_list(&wanted)}),
        )
        .await?;
        report.roles_created += 1;
        return Ok(());
    };
    if !standard {
        return Err(RepositoryError::Custom(
            "a custom role has this key; rename the custom role".into(),
        ));
    }
    let mut changed = false;
    if name != role.name || description != role.description || all != role.all_permissions() {
        sqlx::query(
            "UPDATE roles SET name = $2, description = $3, all_permissions = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(role.name)
        .bind(role.description)
        .bind(role.all_permissions())
        .execute(&mut *conn)
        .await?;
        changed = true;
    }
    let current: BTreeSet<(String, String)> =
        sqlx::query_as("SELECT module, action FROM role_permissions WHERE role_id = $1")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .collect();
    let added: BTreeSet<_> = wanted.difference(&current).cloned().collect();
    let removed: BTreeSet<_> = current.difference(&wanted).cloned().collect();
    for (module, action) in &removed {
        sqlx::query(
            "DELETE FROM role_permissions WHERE role_id = $1 AND module = $2 AND action = $3",
        )
        .bind(id)
        .bind(module)
        .bind(action)
        .execute(&mut *conn)
        .await?;
    }
    insert_pairs(conn, id, &added).await?;
    if changed || !added.is_empty() || !removed.is_empty() {
        audit(
            conn,
            "system",
            "role_changed",
            None,
            Some(id),
            json!({"key": role.key, "added": pair_list(&added), "removed": pair_list(&removed)}),
        )
        .await?;
        report.roles_changed += 1;
    }
    Ok(())
}

async fn insert_pairs(
    conn: &mut PgConnection,
    role_id: Uuid,
    pairs: &BTreeSet<(String, String)>,
) -> RepositoryResult<()> {
    for (module, action) in pairs {
        sqlx::query(
            "INSERT INTO role_permissions (role_id, module, action) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(role_id)
        .bind(module)
        .bind(action)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Copies the user into the company's `users` table when he is not there
/// yet (only the creator of a company is copied today). `Err` with the
/// reason when another user of the company has his e-mail address.
pub(super) async fn copy_user(
    conn: &mut PgConnection,
    member: &Member,
) -> RepositoryResult<Result<(), String>> {
    let found: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1 OR email = $2")
        .bind(member.user_id)
        .bind(&member.email)
        .fetch_all(&mut *conn)
        .await?;
    if found.contains(&member.user_id) {
        return Ok(Ok(()));
    }
    if let Some(other) = found.first() {
        return Ok(Err(format!(
            "member {}: his e-mail address belongs to user {other} in the company database",
            member.user_id
        )));
    }
    sqlx::query(
        "INSERT INTO users (id, email, first_name, last_name, phone, status, locale,
                            email_verified_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(member.user_id)
    .bind(&member.email)
    .bind(&member.first_name)
    .bind(&member.last_name)
    .bind(&member.phone)
    .bind(&member.status)
    .bind(&member.locale)
    .bind(member.email_verified_at)
    .execute(conn)
    .await?;
    Ok(Ok(()))
}

/// Gives the member the role; `Ok(Err(reason))` when he cannot have it.
async fn grant(
    conn: &mut PgConnection,
    member: &Member,
    key: &str,
) -> RepositoryResult<Result<Uuid, String>> {
    if let Err(problem) = copy_user(&mut *conn, member).await? {
        return Ok(Err(problem));
    }
    let role_id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO user_roles (user_id, role_id)
         SELECT $1, id FROM roles WHERE key = $2 AND standard
         ON CONFLICT DO NOTHING
         RETURNING role_id",
    )
    .bind(member.user_id)
    .bind(key)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(role_id.ok_or_else(|| format!("member {}: role {key} not granted", member.user_id)))
}

/// The role a member gets from the migration, and a warning for an unknown
/// `user_tenants.role`.
fn migration_role(company: &CompanyMembers, member: &Member) -> (&'static str, Option<String>) {
    let has_owner = company.members.iter().any(|m| m.role == "owner");
    if !has_owner && member.user_id == company.created_by {
        return (BEDRIJFSBEHEERDER, None);
    }
    match role_for_membership(&member.role) {
        Some(key) => (key, None),
        None => (
            LID_OVERGANG,
            Some(format!(
                "user {} has the unknown role '{}': given lid (overgang)",
                member.user_id, member.role
            )),
        ),
    }
}

/// The bedrijfsbeheerders among the given (active) members, by e-mail.
async fn admins_among(conn: &mut PgConnection, members: &[Uuid]) -> RepositoryResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT u.email FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         JOIN users u ON u.id = ur.user_id
         WHERE r.key = $1 AND r.standard AND ur.user_id = ANY($2)
         ORDER BY u.email",
    )
    .bind(BEDRIJFSBEHEERDER)
    .bind(members)
    .fetch_all(conn)
    .await?)
}

async fn migrate_members(
    conn: &mut PgConnection,
    company: &CompanyMembers,
    unavailable: &BTreeSet<&str>,
    report: &mut PrepareReport,
) -> RepositoryResult<()> {
    for member in &company.members {
        // A member who has a role, or who ever got or lost one (from the
        // migration, an invitation or an administrator, R4a), is left
        // alone: a member whose roles were taken away gets none back here.
        let done: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM user_roles WHERE user_id = $1)
                 OR EXISTS (SELECT 1 FROM access_audit
                            WHERE subject_user_id = $1
                              AND event IN ('role_granted', 'role_revoked', 'member_joined',
                                            'recovery_grant'))",
        )
        .bind(member.user_id)
        .fetch_one(&mut *conn)
        .await?;
        if done {
            continue;
        }
        let (key, warning) = migration_role(company, member);
        if unavailable.contains(key) {
            report.problems.push(format!(
                "member {}: role {key} is not available",
                member.user_id
            ));
            continue;
        }
        // One member that fails does not stop the others.
        let mut savepoint = conn.begin().await?;
        let outcome = match grant(&mut savepoint, member, key).await {
            Ok(Ok(role_id)) => audit(
                &mut savepoint,
                "migration",
                "role_granted",
                Some(member.user_id),
                Some(role_id),
                json!({"key": key, "from": member.role}),
            )
            .await
            .map(|()| Ok(())),
            other => other.map(|r| r.map(|_| ())),
        };
        match outcome {
            Ok(Ok(())) => {
                savepoint.commit().await?;
                report.warnings.extend(warning);
                report.grants.push((member.user_id, key));
            }
            Ok(Err(problem)) => {
                savepoint.rollback().await?;
                report.problems.push(problem);
            }
            Err(e) => {
                savepoint.rollback().await?;
                report
                    .problems
                    .push(format!("member {}: {e}", member.user_id));
            }
        }
    }
    if !company.members.is_empty() {
        let ids: Vec<Uuid> = company.members.iter().map(|m| m.user_id).collect();
        if admins_among(conn, &ids).await?.is_empty() {
            report.problems.push(
                "no active member is bedrijfsbeheerder; use the recovery command \
                 (obvia_cli access recover)"
                    .into(),
            );
        }
    }
    Ok(())
}

/// The condition of an active membership (docs/access-control.md,
/// "Enforcement", step 2): the row and the user not deleted, the row active,
/// the user not blocked.
pub(super) const ACTIVE_MEMBER: &str = "ut.deleted_at IS NULL AND ut.status = 'active'
     AND u.deleted_at IS NULL AND u.status NOT IN ('suspended', 'disabled', 'locked')";

/// The active members of a company, from the main database.
pub async fn members(main: &PgPool, tenant_id: Uuid) -> RepositoryResult<Vec<Member>> {
    let sql = format!(
        "SELECT ut.user_id, ut.role, u.email, u.first_name, u.last_name, u.phone, u.status,
                u.locale, u.email_verified_at
         FROM user_tenants ut
         JOIN users u ON u.id = ut.user_id
         WHERE ut.tenant_id = $1 AND {ACTIVE_MEMBER}
         ORDER BY ut.created_at, ut.user_id"
    );
    Ok(sqlx::query_as::<_, Member>(sqlx::AssertSqlSafe(sql))
        .bind(tenant_id)
        .fetch_all(main)
        .await?)
}

/// At start, after the company's migrations: standard roles and the
/// migration of its members. Errors are the caller's to log.
pub async fn prepare_company(
    main: &PgPool,
    company: &PgPool,
    tenant_id: Uuid,
) -> RepositoryResult<PrepareReport> {
    let created_by: Uuid = sqlx::query_scalar("SELECT created_by FROM tenants WHERE id = $1")
        .bind(tenant_id)
        .fetch_one(main)
        .await?;
    let members = members(main, tenant_id).await?;
    company
        .prepare(&CompanyMembers {
            created_by,
            members,
        })
        .await
}

/// Connects to one company database, without migrating it (command line).
pub async fn open_company<P: PoolManager>(
    pools: &P,
    tenant_id: Uuid,
) -> RepositoryResult<Arc<PgPool>> {
    use crate::common::config::BasicDatabaseConfig;
    use crate::manager::tenants::repository::TenantsRepository;
    let row = TenantsRepository::get_by_uuid(&*pools.get_main_pool(), tenant_id).await?;
    let config =
        BasicDatabaseConfig::try_from(&row).map_err(|e| RepositoryError::Custom(e.to_string()))?;
    pools.add_tenant_pool(tenant_id, &config).await?;
    pools.get_tenant_pool(tenant_id)
}

/// Versions of migrations not yet applied to the database.
pub async fn pending_migrations(
    pool: &PgPool,
    migrator: &sqlx::migrate::Migrator,
) -> RepositoryResult<Vec<i64>> {
    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await
            .unwrap_or_default();
    Ok(migrator
        .iter()
        .filter(|m| !m.migration_type.is_down_migration())
        .map(|m| m.version)
        .filter(|version| !applied.contains(version))
        .collect())
}

/// Which of several e-mail addresses is meant: the exact one, else the only
/// one that matches without case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmailMatch<T> {
    One(T),
    None,
    Ambiguous(Vec<String>),
}

pub fn match_email<T: Clone>(candidates: &[(String, T)], email: &str) -> EmailMatch<T> {
    if let Some((_, item)) = candidates.iter().find(|(e, _)| e == email) {
        return EmailMatch::One(item.clone());
    }
    let loose: Vec<_> = candidates
        .iter()
        .filter(|(e, _)| e.to_lowercase() == email.to_lowercase())
        .collect();
    match loose.as_slice() {
        [] => EmailMatch::None,
        [(_, item)] => EmailMatch::One(item.clone()),
        many => EmailMatch::Ambiguous(many.iter().map(|(e, _)| e.clone()).collect()),
    }
}

/// Outcome of a change to the systeembeheerder flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlagOutcome {
    Changed,
    Unchanged,
    UnknownUser,
    /// Several users match without case; give the exact address.
    Ambiguous(Vec<String>),
}

/// Sets or clears `users.is_instance_admin`, logged in `instance_audit`
/// with the operator (the OS user running the command).
pub async fn set_instance_admin(
    main: &PgPool,
    email: &str,
    on: bool,
    operator: Option<&str>,
) -> RepositoryResult<FlagOutcome> {
    let mut tx = main.begin().await?;
    let candidates: Vec<(String, Uuid, bool)> = sqlx::query_as(
        "SELECT email, id, is_instance_admin FROM users
         WHERE lower(email) = lower($1) AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(email)
    .fetch_all(&mut *tx)
    .await?;
    let candidates: Vec<(String, (Uuid, bool))> = candidates
        .into_iter()
        .map(|(e, id, flag)| (e, (id, flag)))
        .collect();
    let (user_id, current) = match match_email(&candidates, email) {
        EmailMatch::One(found) => found,
        EmailMatch::None => return Ok(FlagOutcome::UnknownUser),
        EmailMatch::Ambiguous(emails) => return Ok(FlagOutcome::Ambiguous(emails)),
    };
    if current == on {
        return Ok(FlagOutcome::Unchanged);
    }
    // A systeembeheerder needs the second factor (decision 17), from now.
    sqlx::query(
        "UPDATE users SET is_instance_admin = $2,
                mfa_required_at = CASE WHEN $2 THEN coalesce(mfa_required_at, now())
                                       ELSE mfa_required_at END
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(on)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO instance_audit (actor_kind, event, subject_user_id, detail)
         VALUES ('cli', $1, $2, $3)",
    )
    .bind(if on {
        "instance_admin_granted"
    } else {
        "instance_admin_revoked"
    })
    .bind(user_id)
    .bind(json!({"operator": operator}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(FlagOutcome::Changed)
}

/// Outcome of the two-factor reset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResetOutcome {
    Reset,
    UnknownUser,
    Ambiguous(Vec<String>),
}

/// Break glass (R4c): turns a user's second factor off and removes its
/// secret and recovery codes, ends his sessions (refresh tokens), and
/// writes `two_factor_reset` with the operator to `instance_audit`. A role
/// that requires it makes him set it up again at his next login; his
/// access tokens stop at once (the checks read that it is off).
pub async fn reset_two_factor(
    main: &PgPool,
    email: &str,
    operator: Option<&str>,
) -> RepositoryResult<ResetOutcome> {
    let mut tx = main.begin().await?;
    let candidates: Vec<(String, Uuid, bool)> = sqlx::query_as(
        "SELECT email, id, is_mfa_enabled FROM users
         WHERE lower(email) = lower($1) AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(email)
    .fetch_all(&mut *tx)
    .await?;
    let candidates: Vec<(String, (Uuid, bool))> = candidates
        .into_iter()
        .map(|(e, id, on)| (e, (id, on)))
        .collect();
    let (user_id, was_on) = match match_email(&candidates, email) {
        EmailMatch::One(found) => found,
        EmailMatch::None => return Ok(ResetOutcome::UnknownUser),
        EmailMatch::Ambiguous(emails) => return Ok(ResetOutcome::Ambiguous(emails)),
    };
    sqlx::query(
        "UPDATE users SET is_mfa_enabled = false, mfa_secret = NULL, mfa_secret_enc = NULL,
                mfa_pending_secret_enc = NULL, mfa_last_step = NULL, mfa_failures = 0,
                mfa_locked_until = NULL, mfa_epoch = mfa_epoch + 1, sessions_revoked_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    let codes = sqlx::query("DELETE FROM mfa_recovery_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = now()
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO instance_audit (actor_kind, event, subject_user_id, detail)
         VALUES ('cli', 'two_factor_reset', $1, $2)",
    )
    .bind(user_id)
    .bind(json!({"operator": operator, "was_on": was_on, "recovery_codes_removed": codes}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ResetOutcome::Reset)
}

/// The systeembeheerders of the instance (e-mail addresses).
pub async fn instance_admins(main: &PgPool) -> RepositoryResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT email FROM users WHERE is_instance_admin AND deleted_at IS NULL ORDER BY email",
    )
    .fetch_all(main)
    .await?)
}

/// Outcome of the recovery command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryOutcome {
    Granted,
    /// Active members are still bedrijfsbeheerder; nothing changed.
    HasAdmins(Vec<String>),
    NotAMember,
    /// Several members match without case; give the exact address.
    Ambiguous(Vec<String>),
    /// The member cannot get the role (e.g. his e-mail address belongs to
    /// another user of the company database).
    Refused(String),
}

/// Break glass: makes an active member bedrijfsbeheerder of a company that
/// has no active one left. The instance audit is written before the
/// company's transaction commits, so a grant is never unrecorded; a
/// failure after that is returned as an error naming both.
pub async fn recover(
    main: &PgPool,
    company: &PgPool,
    tenant_id: Uuid,
    email: &str,
    operator: Option<&str>,
) -> RepositoryResult<RecoveryOutcome> {
    let members = members(main, tenant_id).await?;
    let candidates: Vec<(String, Member)> = members
        .iter()
        .map(|m| (m.email.clone(), m.clone()))
        .collect();
    let member = match match_email(&candidates, email) {
        EmailMatch::One(member) => member,
        EmailMatch::None => return Ok(RecoveryOutcome::NotAMember),
        EmailMatch::Ambiguous(emails) => return Ok(RecoveryOutcome::Ambiguous(emails)),
    };
    let mut tx = company.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia.access'))")
        .execute(&mut *tx)
        .await?;
    let ids: Vec<Uuid> = members.iter().map(|m| m.user_id).collect();
    let admins = admins_among(&mut tx, &ids).await?;
    if !admins.is_empty() {
        return Ok(RecoveryOutcome::HasAdmins(admins));
    }
    let role_id = match grant(&mut tx, &member, BEDRIJFSBEHEERDER).await? {
        Ok(role_id) => role_id,
        Err(problem) => return Ok(RecoveryOutcome::Refused(problem)),
    };
    audit(
        &mut tx,
        "cli",
        "recovery_grant",
        Some(member.user_id),
        Some(role_id),
        json!({"key": BEDRIJFSBEHEERDER, "operator": operator}),
    )
    .await?;
    sqlx::query(
        "INSERT INTO instance_audit (actor_kind, event, subject_user_id, tenant_id, detail)
         VALUES ('cli', 'recovery_grant', $1, $2, $3)",
    )
    .bind(member.user_id)
    .bind(tenant_id)
    .bind(json!({"operator": operator}))
    .execute(main)
    .await?;
    // A bedrijfsbeheerder needs the second factor (decision 17).
    TwoFactorRepository::mark_required(main, member.user_id).await?;
    tx.commit().await.map_err(|e| {
        RepositoryError::Custom(format!(
            "the instance audit records the recovery, but the company grant failed: {e}"
        ))
    })?;
    Ok(RecoveryOutcome::Granted)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::access::roles::EXTERNE_ACCOUNTANT;
    use pretty_assertions::assert_eq;

    pub fn member(role: &str) -> Member {
        let user_id = Uuid::now_v7();
        Member {
            user_id,
            role: role.into(),
            email: format!("{user_id}@example.com"),
            first_name: Some("Test".into()),
            last_name: None,
            phone: None,
            status: "active".into(),
            locale: "nl-BE".into(),
            email_verified_at: None,
        }
    }

    #[test]
    fn migration_maps_roles_and_the_creator_of_a_company_without_owner() {
        let (owner, accountant, odd) = (member("owner"), member("accountant"), member("boss"));
        let company = CompanyMembers {
            created_by: owner.user_id,
            members: vec![owner.clone(), accountant.clone(), odd.clone()],
        };
        assert_eq!(migration_role(&company, &owner), (BEDRIJFSBEHEERDER, None));
        assert_eq!(
            migration_role(&company, &accountant),
            (EXTERNE_ACCOUNTANT, None)
        );
        let (key, warning) = migration_role(&company, &odd);
        assert_eq!(key, LID_OVERGANG);
        assert!(warning.unwrap().contains("'boss'"));

        let creator = member("member");
        let without_owner = CompanyMembers {
            created_by: creator.user_id,
            members: vec![creator.clone(), member("member")],
        };
        assert_eq!(
            migration_role(&without_owner, &creator).0,
            BEDRIJFSBEHEERDER
        );
        assert_eq!(
            migration_role(&without_owner, &without_owner.members[1]).0,
            LID_OVERGANG
        );
    }
}
