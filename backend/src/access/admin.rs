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

//! Members, invitations and custom roles of a company (step R4a of
//! `docs/access-control.md`).
//!
//! Every change runs under the company's access lock (the advisory lock
//! the role setup and the recovery command take), so two changes of one
//! company never interleave: the last-admin guard holds under concurrency.
//! The lock is always taken before any row of the main database, so the
//! two databases are locked in one order.
//!
//! The rules (docs/access-control.md, "Escalation rules"):
//!
//! - nobody changes his own roles or membership;
//! - a user grants, revokes or edits only roles whose permissions he holds
//!   himself, and changes only members whose permissions he holds (the
//!   bedrijfsbeheerder holds all, so only he grants bedrijfsbeheerder);
//! - the last active bedrijfsbeheerder cannot be removed, suspended or
//!   lose the role;
//! - every change is written to `access_audit`: who, what, old and new;
//!   never a token, an e-mail address or an IP address.

use super::repository::{ACTIVE_MEMBER, Member, copy_user};
use super::roles::{BEDRIJFSBEHEERDER, Granted, LID_OVERGANG, catalogue_pairs, standard_role};
use super::{Action, CATALOGUE, Module};
use crate::common::error::RepositoryError;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use rand::RngExt;
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const MEMBER_NOT_FOUND: &str = "A tag nem található";
pub const ROLE_NOT_FOUND: &str = "A szerepkör nem található";
pub const INVITATION_NOT_FOUND: &str = "A meghívó nem található";
pub const SELF_CHANGE: &str = "Saját szerepköreit és tagságát nem módosíthatja";
pub const ESCALATION: &str =
    "Csak olyan jogosultságot adhat vagy vehet el, amellyel saját maga is rendelkezik";
pub const LAST_ADMIN: &str = "A cég utolsó aktív adminisztrátora nem távolítható el, nem függeszthető fel és nem veszítheti el a szerepkörét";
pub const STANDARD_ROLE: &str = "Szabványos szerepkör nem módosítható; másolja egyéni szerepkörbe";
pub const RESERVED_KEY: &str = "Ez a kulcs egy szabványos szerepkörhöz van fenntartva";
pub const KEY_TAKEN: &str = "Ez a kulcs már foglalt";
pub const KEY_INVALID: &str = "A kulcs csak kisbetűket, számokat és aláhúzásjelet tartalmazhat";
pub const ROLE_IN_USE: &str = "A szerepkört még felhasználók birtokolják; előbb vegye el tőlük";
pub const UNKNOWN_PERMISSION: &str = "Ismeretlen jogosultság";
pub const REQUIRED: &str = "A mező kitöltése kötelező";
pub const NO_ROLES: &str = "Legalább egy szerepkört meg kell adni";
pub const NOT_OFFERED: &str = "Ez a szerepkör új tagoknak nem adható";
pub const TOO_MANY: &str = "Túl sok meghívó rövid időn belül; próbálja újra később";
pub const INVITATION_INVALID: &str = "A meghívó érvénytelen, lejárt vagy már felhasználták";
pub const WRONG_EMAIL: &str = "Ez a meghívó egy másik e-mail címre szól";
pub const ALREADY_MEMBER: &str = "Ez a felhasználó már tagja a cégnek";
pub const ACCOUNT_EXISTS: &str =
    "Ehhez az e-mail címhez már tartozik fiók; jelentkezzen be a meghívó elfogadásához";
pub const NOT_SUSPENDED: &str = "A tag nincs felfüggesztve";

/// How long an invitation link is valid.
pub const INVITATION_DAYS: i64 = 7;
/// At most this many invitations (new or resent) per user and hour, and
/// per company and hour.
pub const INVITES_PER_USER_HOUR: i64 = 20;
pub const INVITES_PER_COMPANY_HOUR: i64 = 50;

/// Why a change is refused.
#[derive(Debug)]
pub enum AdminError {
    /// 404: the member, role or invitation is not in this company.
    NotFound(&'static str),
    /// 403: a rule of access control.
    Forbidden(&'static str),
    /// 409: the change contradicts the current state.
    Conflict(&'static str),
    /// 422: the input is invalid; field and message.
    Invalid(&'static str, &'static str),
    /// 429: too many invitations.
    TooMany,
    /// 410: the invitation token is unknown, used, revoked or expired.
    InvitationInvalid,
    Repository(RepositoryError),
}

impl From<RepositoryError> for AdminError {
    fn from(e: RepositoryError) -> Self {
        AdminError::Repository(e)
    }
}

impl From<sqlx::Error> for AdminError {
    fn from(e: sqlx::Error) -> Self {
        AdminError::Repository(e.into())
    }
}

impl AdminError {
    pub fn message(&self) -> &'static str {
        match self {
            AdminError::NotFound(m) | AdminError::Forbidden(m) | AdminError::Conflict(m) => m,
            AdminError::Invalid(_, m) => m,
            AdminError::TooMany => TOO_MANY,
            AdminError::InvitationInvalid => INVITATION_INVALID,
            AdminError::Repository(_) => "Váratlan hiba történt a feldolgozás során",
        }
    }
}

pub type AdminResult<T> = Result<T, AdminError>;

/// The company a change is made in: its id and both databases.
#[derive(Clone, Copy)]
pub struct Company<'a> {
    pub tenant: Uuid,
    pub main: &'a PgPool,
    pub db: &'a PgPool,
}

/// A permission as `module:action`, only pairs of the catalogue.
pub fn parse_permission(text: &str) -> Option<(Module, Action)> {
    let (module, action) = text.split_once(':')?;
    catalogue_pairs().find(|(m, a)| m.key() == module && a.key() == action)
}

fn pair_key(module: Module, action: Action) -> (String, String) {
    (module.key().to_string(), action.key().to_string())
}

/// Every pair of the catalogue as strings.
fn all_pairs() -> BTreeSet<(String, String)> {
    CATALOGUE
        .iter()
        .flat_map(|(m, actions)| actions.iter().map(move |a| pair_key(*m, *a)))
        .collect()
}

fn pair_list(pairs: &BTreeSet<(String, String)>) -> Vec<String> {
    pairs.iter().map(|(m, a)| format!("{m}:{a}")).collect()
}

/// What a role holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleGrants {
    pub all: bool,
    pub pairs: BTreeSet<(String, String)>,
}

/// Whether a user holding `actor` holds every permission of `role`
/// (escalation rule): the bedrijfsbeheerder holds all; a role with every
/// permission only he.
pub fn holds(actor: &Granted, role: &RoleGrants) -> bool {
    actor.all || (!role.all && role.pairs.is_subset(&actor.pairs))
}

/// The active bedrijfsbeheerders left after a change that takes `user`'s
/// role away (or his membership); the change is refused when none is left.
pub fn admins_left(admins: &BTreeSet<Uuid>, user: Uuid) -> usize {
    admins.iter().filter(|admin| **admin != user).count()
}

/// A random token for the e-mail link (256 bits, URL-safe).
pub fn new_token() -> String {
    let bytes: [u8; 32] = rand::rng().random();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// The key of a custom role: the given one, or one made from the name.
pub fn role_key(key: Option<&str>, name: &str) -> AdminResult<String> {
    let key = match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(key) => key.to_string(),
        None => {
            let mut slug = String::new();
            for c in name.trim().to_lowercase().chars() {
                let c = match c {
                    'á' | 'à' | 'â' | 'ä' => 'a',
                    'é' | 'è' | 'ê' | 'ë' => 'e',
                    'í' | 'ì' | 'î' | 'ï' => 'i',
                    'ó' | 'ò' | 'ô' | 'ö' | 'ő' => 'o',
                    'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
                    'ç' => 'c',
                    c => c,
                };
                if c.is_ascii_alphanumeric() {
                    slug.push(c);
                } else if !slug.ends_with('_') {
                    slug.push('_');
                }
            }
            slug.trim_matches('_').chars().take(64).collect()
        }
    };
    if key.is_empty()
        || key.len() > 64
        || !key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(AdminError::Invalid("key", KEY_INVALID));
    }
    if standard_role(&key).is_some() {
        return Err(AdminError::Invalid("key", RESERVED_KEY));
    }
    Ok(key)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// The company's access lock: one change at a time (the same lock as the
/// role setup at start and the recovery command).
async fn lock(db: &PgPool) -> AdminResult<Transaction<'static, Postgres>> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia.access'))")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// The permissions of a user, read in the transaction.
async fn granted_in(conn: &mut PgConnection, user: Uuid) -> AdminResult<Granted> {
    let rows: Vec<(bool, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT r.all_permissions, rp.module, rp.action
         FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         LEFT JOIN role_permissions rp ON rp.role_id = r.id
         WHERE ur.user_id = $1",
    )
    .bind(user)
    .fetch_all(conn)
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

/// A role of the company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct RoleView {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    pub description: String,
    pub standard: bool,
    pub all_permissions: bool,
    /// `module:action`; with `all_permissions`, every pair of the catalogue.
    pub permissions: Vec<String>,
    /// How many users hold it.
    pub holders: i64,
}

impl RoleView {
    fn grants(&self) -> RoleGrants {
        RoleGrants {
            all: self.all_permissions,
            pairs: self
                .permissions
                .iter()
                .filter_map(|p| p.split_once(':'))
                .map(|(m, a)| (m.to_string(), a.to_string()))
                .collect(),
        }
    }
}

async fn roles_where(conn: &mut PgConnection, ids: Option<&[Uuid]>) -> AdminResult<Vec<RoleView>> {
    type Row = (Uuid, String, String, String, bool, bool, Vec<String>, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT r.id, r.key, r.name, r.description, r.standard, r.all_permissions,
                    COALESCE((SELECT array_agg(rp.module || ':' || rp.action
                                               ORDER BY rp.module, rp.action)
                              FROM role_permissions rp WHERE rp.role_id = r.id), '{}'),
                    (SELECT count(*) FROM user_roles ur WHERE ur.role_id = r.id)
             FROM roles r
             WHERE $1::uuid[] IS NULL OR r.id = ANY($1)
             ORDER BY r.standard DESC, r.name, r.key",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    let all = pair_list(&all_pairs());
    Ok(rows
        .into_iter()
        .map(
            |(id, key, name, description, standard, all_permissions, permissions, holders)| {
                RoleView {
                    id,
                    key,
                    name,
                    description,
                    standard,
                    all_permissions,
                    permissions: if all_permissions {
                        all.clone()
                    } else {
                        permissions
                    },
                    holders,
                }
            },
        )
        .collect())
}

/// The roles of the company, standard first.
pub async fn list_roles(db: &PgPool) -> AdminResult<Vec<RoleView>> {
    let mut conn = db.acquire().await?;
    roles_where(&mut conn, None).await
}

/// A member of the company (active or suspended).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MemberView {
    pub user_id: Uuid,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// The membership: `active` or `suspended`.
    pub status: String,
    /// Whether the user's own account is active (not blocked).
    pub account_active: bool,
    pub since: DateTime<Utc>,
    pub roles: Vec<MemberRole>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MemberRole {
    pub id: Uuid,
    pub key: String,
    pub name: String,
}

/// The members of the company with their roles.
pub async fn list_members(company: Company<'_>) -> AdminResult<Vec<MemberView>> {
    type Row = (
        Uuid,
        String,
        Option<String>,
        Option<String>,
        String,
        bool,
        DateTime<Utc>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT ut.user_id, u.email, u.first_name, u.last_name, ut.status,
                u.deleted_at IS NULL AND u.status NOT IN ('suspended', 'disabled', 'locked'),
                ut.created_at
         FROM user_tenants ut JOIN users u ON u.id = ut.user_id
         WHERE ut.tenant_id = $1 AND ut.deleted_at IS NULL
         ORDER BY u.email, ut.user_id",
    )
    .bind(company.tenant)
    .fetch_all(company.main)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let roles: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT ur.user_id, r.id, r.key, r.name FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         WHERE ur.user_id = ANY($1) ORDER BY r.standard DESC, r.name",
    )
    .bind(&ids)
    .fetch_all(company.db)
    .await?;
    let mut by_user: BTreeMap<Uuid, Vec<MemberRole>> = BTreeMap::new();
    for (user, id, key, name) in roles {
        by_user
            .entry(user)
            .or_default()
            .push(MemberRole { id, key, name });
    }
    Ok(rows
        .into_iter()
        .map(
            |(user_id, email, first_name, last_name, status, account_active, since)| MemberView {
                roles: by_user.remove(&user_id).unwrap_or_default(),
                user_id,
                email,
                first_name,
                last_name,
                status,
                account_active,
                since,
            },
        )
        .collect())
}

/// The membership row of a user in the company (not removed).
async fn membership(company: Company<'_>, user: Uuid) -> AdminResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT status FROM user_tenants
         WHERE tenant_id = $1 AND user_id = $2 AND deleted_at IS NULL",
    )
    .bind(company.tenant)
    .bind(user)
    .fetch_optional(company.main)
    .await?)
}

/// The active members who hold the bedrijfsbeheerder role, read under the
/// lock.
async fn active_admins(
    company: Company<'_>,
    conn: &mut PgConnection,
) -> AdminResult<BTreeSet<Uuid>> {
    let sql = format!(
        "SELECT ut.user_id FROM user_tenants ut JOIN users u ON u.id = ut.user_id
         WHERE ut.tenant_id = $1 AND {ACTIVE_MEMBER}"
    );
    let active: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(company.tenant)
        .fetch_all(company.main)
        .await?;
    let admins: Vec<Uuid> = sqlx::query_scalar(
        "SELECT ur.user_id FROM user_roles ur JOIN roles r ON r.id = ur.role_id
         WHERE r.key = $1 AND r.standard AND ur.user_id = ANY($2)",
    )
    .bind(BEDRIJFSBEHEERDER)
    .bind(&active)
    .fetch_all(conn)
    .await?;
    Ok(admins.into_iter().collect())
}

/// Appends an entry to the company's audit log, by a user.
async fn audit(
    conn: &mut PgConnection,
    actor: Uuid,
    event: &str,
    subject: Option<Uuid>,
    role: Option<Uuid>,
    detail: serde_json::Value,
) -> AdminResult<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, subject_user_id, role_id,
                                   detail)
         VALUES ($1, 'user', $2, $3, $4, $5)",
    )
    .bind(actor)
    .bind(event)
    .bind(subject)
    .bind(role)
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}

/// The roles of a member, with what they hold.
async fn member_roles(conn: &mut PgConnection, user: Uuid) -> AdminResult<Vec<RoleView>> {
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT role_id FROM user_roles WHERE user_id = $1")
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
    roles_where(conn, Some(&ids)).await
}

/// The checks before an administrator changes another member: not
/// himself, the member exists, and the administrator holds every
/// permission the member holds.
async fn may_change_member(
    company: Company<'_>,
    conn: &mut PgConnection,
    actor: Uuid,
    user: Uuid,
) -> AdminResult<(String, Vec<RoleView>)> {
    if actor == user {
        return Err(AdminError::Forbidden(SELF_CHANGE));
    }
    let status = membership(company, user)
        .await?
        .ok_or(AdminError::NotFound(MEMBER_NOT_FOUND))?;
    let granted = granted_in(conn, actor).await?;
    let roles = member_roles(conn, user).await?;
    if !roles.iter().all(|role| holds(&granted, &role.grants())) {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    Ok((status, roles))
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

/// Gives a member exactly these roles (at least one).
pub async fn set_member_roles(
    company: Company<'_>,
    actor: Uuid,
    user: Uuid,
    role_ids: &[Uuid],
) -> AdminResult<()> {
    let wanted: BTreeSet<Uuid> = role_ids.iter().copied().collect();
    if wanted.is_empty() {
        return Err(AdminError::Invalid("role_ids", NO_ROLES));
    }
    let mut tx = lock(company.db).await?;
    let (status, current) = may_change_member(company, &mut tx, actor, user).await?;
    let granted = granted_in(&mut tx, actor).await?;
    let new_roles = roles_where(&mut tx, Some(&wanted.iter().copied().collect::<Vec<_>>())).await?;
    if new_roles.len() != wanted.len() {
        return Err(AdminError::NotFound(ROLE_NOT_FOUND));
    }
    let current_ids: BTreeSet<Uuid> = current.iter().map(|r| r.id).collect();
    let added: Vec<&RoleView> = new_roles
        .iter()
        .filter(|r| !current_ids.contains(&r.id))
        .collect();
    let removed: Vec<&RoleView> = current.iter().filter(|r| !wanted.contains(&r.id)).collect();
    if added
        .iter()
        .chain(removed.iter())
        .any(|role| !holds(&granted, &role.grants()))
    {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    if added.iter().any(|r| r.standard && r.key == LID_OVERGANG) {
        return Err(AdminError::Invalid("role_ids", NOT_OFFERED));
    }
    let loses_admin = status == "active"
        && removed
            .iter()
            .any(|r| r.standard && r.key == BEDRIJFSBEHEERDER);
    if loses_admin {
        let admins = active_admins(company, &mut tx).await?;
        if admins.contains(&user) && admins_left(&admins, user) == 0 {
            return Err(AdminError::Conflict(LAST_ADMIN));
        }
    }
    for role in &removed {
        sqlx::query("DELETE FROM user_roles WHERE user_id = $1 AND role_id = $2")
            .bind(user)
            .bind(role.id)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            actor,
            "role_revoked",
            Some(user),
            Some(role.id),
            json!({"key": role.key}),
        )
        .await?;
    }
    for role in &added {
        sqlx::query("INSERT INTO user_roles (user_id, role_id, granted_by_id) VALUES ($1, $2, $3)")
            .bind(user)
            .bind(role.id)
            .bind(actor)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            actor,
            "role_granted",
            Some(user),
            Some(role.id),
            json!({"key": role.key}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Suspends a member: his next request is refused (the membership check
/// of every request reads `user_tenants.status`).
pub async fn suspend_member(company: Company<'_>, actor: Uuid, user: Uuid) -> AdminResult<()> {
    let mut tx = lock(company.db).await?;
    let (status, _) = may_change_member(company, &mut tx, actor, user).await?;
    if status == "suspended" {
        return Ok(());
    }
    let admins = active_admins(company, &mut tx).await?;
    if admins.contains(&user) && admins_left(&admins, user) == 0 {
        return Err(AdminError::Conflict(LAST_ADMIN));
    }
    audit(
        &mut tx,
        actor,
        "member_blocked",
        Some(user),
        None,
        json!({"old": status, "new": "suspended"}),
    )
    .await?;
    set_status(company, user, "suspended").await?;
    tx.commit().await?;
    Ok(())
}

/// Lifts a suspension.
pub async fn reactivate_member(company: Company<'_>, actor: Uuid, user: Uuid) -> AdminResult<()> {
    let mut tx = lock(company.db).await?;
    let (status, _) = may_change_member(company, &mut tx, actor, user).await?;
    if status != "suspended" {
        return Err(AdminError::Conflict(NOT_SUSPENDED));
    }
    audit(
        &mut tx,
        actor,
        "member_unblocked",
        Some(user),
        None,
        json!({"old": status, "new": "active"}),
    )
    .await?;
    set_status(company, user, "active").await?;
    tx.commit().await?;
    Ok(())
}

async fn set_status(company: Company<'_>, user: Uuid, status: &str) -> AdminResult<()> {
    sqlx::query(
        "UPDATE user_tenants SET status = $3
         WHERE tenant_id = $1 AND user_id = $2 AND deleted_at IS NULL",
    )
    .bind(company.tenant)
    .bind(user)
    .bind(status)
    .execute(company.main)
    .await?;
    Ok(())
}

/// Removes a member: his roles go, and his next request is refused.
pub async fn remove_member(company: Company<'_>, actor: Uuid, user: Uuid) -> AdminResult<()> {
    let mut tx = lock(company.db).await?;
    let (status, roles) = may_change_member(company, &mut tx, actor, user).await?;
    let admins = active_admins(company, &mut tx).await?;
    if admins.contains(&user) && admins_left(&admins, user) == 0 {
        return Err(AdminError::Conflict(LAST_ADMIN));
    }
    for role in &roles {
        audit(
            &mut tx,
            actor,
            "role_revoked",
            Some(user),
            Some(role.id),
            json!({"key": role.key, "reason": "member_removed"}),
        )
        .await?;
    }
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        actor,
        "member_removed",
        Some(user),
        None,
        json!({"old": status, "roles": roles.iter().map(|r| &r.key).collect::<Vec<_>>()}),
    )
    .await?;
    sqlx::query(
        "UPDATE user_tenants SET deleted_at = now()
         WHERE tenant_id = $1 AND user_id = $2 AND deleted_at IS NULL",
    )
    .bind(company.tenant)
    .bind(user)
    .execute(company.main)
    .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Custom roles
// ---------------------------------------------------------------------------

/// The permissions as pairs; an unknown one is refused.
fn parse_permissions(permissions: &[String]) -> AdminResult<BTreeSet<(String, String)>> {
    permissions
        .iter()
        .map(|p| {
            parse_permission(p)
                .map(|(m, a)| pair_key(m, a))
                .ok_or(AdminError::Invalid("permissions", UNKNOWN_PERMISSION))
        })
        .collect()
}

/// A new custom role.
#[derive(Debug, Clone, Default)]
pub struct NewRole {
    pub key: Option<String>,
    pub name: String,
    pub description: String,
    /// Start from this role's permissions (a copy).
    pub copy_from: Option<Uuid>,
    /// The permissions; with `copy_from`, added to the copied ones.
    pub permissions: Vec<String>,
}

pub async fn create_role(company: Company<'_>, actor: Uuid, input: &NewRole) -> AdminResult<Uuid> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AdminError::Invalid("name", REQUIRED));
    }
    let key = role_key(input.key.as_deref(), name)?;
    let mut pairs = parse_permissions(&input.permissions)?;
    let mut tx = lock(company.db).await?;
    if let Some(source) = input.copy_from {
        let source = roles_where(&mut tx, Some(&[source]))
            .await?
            .pop()
            .ok_or(AdminError::NotFound(ROLE_NOT_FOUND))?;
        pairs.extend(source.grants().pairs);
    }
    let granted = granted_in(&mut tx, actor).await?;
    if !holds(
        &granted,
        &RoleGrants {
            all: false,
            pairs: pairs.clone(),
        },
    ) {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM roles WHERE key = $1)")
        .bind(&key)
        .fetch_one(&mut *tx)
        .await?;
    if taken {
        return Err(AdminError::Conflict(KEY_TAKEN));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO roles (key, name, description) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(&key)
    .bind(name)
    .bind(input.description.trim())
    .fetch_one(&mut *tx)
    .await?;
    write_pairs(&mut tx, id, &pairs).await?;
    audit(
        &mut tx,
        actor,
        "role_created",
        None,
        Some(id),
        json!({"key": key, "name": name, "copied_from": input.copy_from,
               "added": pair_list(&pairs)}),
    )
    .await?;
    tx.commit().await?;
    Ok(id)
}

async fn write_pairs(
    conn: &mut PgConnection,
    role: Uuid,
    pairs: &BTreeSet<(String, String)>,
) -> AdminResult<()> {
    for (module, action) in pairs {
        sqlx::query("INSERT INTO role_permissions (role_id, module, action) VALUES ($1, $2, $3)")
            .bind(role)
            .bind(module)
            .bind(action)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// A custom role, changed.
#[derive(Debug, Clone, Default)]
pub struct RoleChange {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
}

/// A standard role is refused, and the user must hold the permissions
/// before and after.
async fn custom_role(
    conn: &mut PgConnection,
    actor: Uuid,
    id: Uuid,
) -> AdminResult<(RoleView, Granted)> {
    let role = roles_where(&mut *conn, Some(&[id]))
        .await?
        .pop()
        .ok_or(AdminError::NotFound(ROLE_NOT_FOUND))?;
    if role.standard {
        return Err(AdminError::Conflict(STANDARD_ROLE));
    }
    let granted = granted_in(conn, actor).await?;
    if !holds(&granted, &role.grants()) {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    Ok((role, granted))
}

pub async fn update_role(company: Company<'_>, actor: Uuid, input: &RoleChange) -> AdminResult<()> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AdminError::Invalid("name", REQUIRED));
    }
    let wanted = parse_permissions(&input.permissions)?;
    let mut tx = lock(company.db).await?;
    let (role, granted) = custom_role(&mut tx, actor, input.id).await?;
    if !holds(
        &granted,
        &RoleGrants {
            all: false,
            pairs: wanted.clone(),
        },
    ) {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    let current = role.grants().pairs;
    let added: BTreeSet<_> = wanted.difference(&current).cloned().collect();
    let removed: BTreeSet<_> = current.difference(&wanted).cloned().collect();
    let description = input.description.trim();
    let renamed = name != role.name || description != role.description;
    if !renamed && added.is_empty() && removed.is_empty() {
        return Ok(());
    }
    if renamed {
        sqlx::query("UPDATE roles SET name = $2, description = $3 WHERE id = $1")
            .bind(role.id)
            .bind(name)
            .bind(description)
            .execute(&mut *tx)
            .await?;
    }
    for (module, action) in &removed {
        sqlx::query(
            "DELETE FROM role_permissions WHERE role_id = $1 AND module = $2 AND action = $3",
        )
        .bind(role.id)
        .bind(module)
        .bind(action)
        .execute(&mut *tx)
        .await?;
    }
    write_pairs(&mut tx, role.id, &added).await?;
    let mut detail = json!({"key": role.key, "added": pair_list(&added),
                            "removed": pair_list(&removed)});
    if renamed {
        detail["old"] = json!({"name": role.name, "description": role.description});
        detail["new"] = json!({"name": name, "description": description});
    }
    audit(&mut tx, actor, "role_changed", None, Some(role.id), detail).await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes a custom role; refused while users hold it.
pub async fn delete_role(company: Company<'_>, actor: Uuid, id: Uuid) -> AdminResult<()> {
    let mut tx = lock(company.db).await?;
    let (role, _) = custom_role(&mut tx, actor, id).await?;
    if role.holders > 0 {
        return Err(AdminError::Conflict(ROLE_IN_USE));
    }
    let invited: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM invitations WHERE tenant_id = $1 AND $2 = ANY(role_ids)
                          AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now())",
    )
    .bind(company.tenant)
    .bind(id)
    .fetch_one(company.main)
    .await?;
    if invited {
        return Err(AdminError::Conflict(ROLE_IN_USE));
    }
    audit(
        &mut tx,
        actor,
        "role_deleted",
        None,
        Some(role.id),
        json!({"key": role.key, "name": role.name, "removed": role.permissions}),
    )
    .await?;
    sqlx::query("DELETE FROM roles WHERE id = $1")
        .bind(role.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Invitations
// ---------------------------------------------------------------------------

/// An open invitation, for the list; never the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct InvitationView {
    pub id: Uuid,
    pub email: String,
    pub roles: Vec<MemberRole>,
    pub invited_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub expired: bool,
    pub sent_count: i32,
}

/// The open invitations of the company (not accepted, not revoked; an
/// expired one is listed so it can be resent).
pub async fn list_invitations(company: Company<'_>) -> AdminResult<Vec<InvitationView>> {
    type Row = (
        Uuid,
        String,
        Vec<Uuid>,
        Uuid,
        DateTime<Utc>,
        DateTime<Utc>,
        bool,
        i32,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, email, role_ids, invited_by, created_at, expires_at, expires_at <= now(),
                sent_count
         FROM invitations
         WHERE tenant_id = $1 AND accepted_at IS NULL AND revoked_at IS NULL
         ORDER BY created_at DESC",
    )
    .bind(company.tenant)
    .fetch_all(company.main)
    .await?;
    let roles: BTreeMap<Uuid, MemberRole> = list_roles(company.db)
        .await?
        .into_iter()
        .map(|r| {
            (
                r.id,
                MemberRole {
                    id: r.id,
                    key: r.key,
                    name: r.name,
                },
            )
        })
        .collect();
    Ok(rows
        .into_iter()
        .map(
            |(id, email, role_ids, invited_by, created_at, expires_at, expired, sent_count)| {
                InvitationView {
                    id,
                    email,
                    roles: role_ids
                        .iter()
                        .filter_map(|r| roles.get(r).cloned())
                        .collect(),
                    invited_by,
                    created_at,
                    expires_at,
                    expired,
                    sent_count,
                }
            },
        )
        .collect())
}

/// What the e-mail needs; the token exists only here and in the e-mail.
#[derive(Debug, Clone)]
pub struct Issued {
    pub id: Uuid,
    pub email: String,
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

/// At most [`INVITES_PER_USER_HOUR`] invitations per user and
/// [`INVITES_PER_COMPANY_HOUR`] per company in the last hour, new or resent
/// (counted in the audit log).
async fn rate_limit(conn: &mut PgConnection, actor: Uuid) -> AdminResult<()> {
    let (mine, all): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE actor_user_id = $1), count(*)
         FROM access_audit
         WHERE event IN ('member_invited', 'invitation_resent')
           AND at > now() - interval '1 hour'",
    )
    .bind(actor)
    .fetch_one(conn)
    .await?;
    if mine >= INVITES_PER_USER_HOUR || all >= INVITES_PER_COMPANY_HOUR {
        return Err(AdminError::TooMany);
    }
    Ok(())
}

/// The roles an invitation grants: they exist, the inviter holds them, and
/// lid (overgang) is not offered.
async fn invitable_roles(
    conn: &mut PgConnection,
    inviter: Uuid,
    role_ids: &[Uuid],
) -> AdminResult<Vec<RoleView>> {
    let wanted: BTreeSet<Uuid> = role_ids.iter().copied().collect();
    if wanted.is_empty() {
        return Err(AdminError::Invalid("role_ids", NO_ROLES));
    }
    let ids: Vec<Uuid> = wanted.iter().copied().collect();
    let roles = roles_where(&mut *conn, Some(&ids)).await?;
    if roles.len() != wanted.len() {
        return Err(AdminError::NotFound(ROLE_NOT_FOUND));
    }
    if roles.iter().any(|r| r.standard && r.key == LID_OVERGANG) {
        return Err(AdminError::Invalid("role_ids", NOT_OFFERED));
    }
    let granted = granted_in(conn, inviter).await?;
    if !roles.iter().all(|role| holds(&granted, &role.grants())) {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    Ok(roles)
}

/// Invites an address. The answer is the same whether or not an account
/// exists for it (no enumeration); an address that is already a member of
/// this company is refused (the members list shows it anyway). An open
/// invitation for the same address is replaced.
pub async fn invite(
    company: Company<'_>,
    actor: Uuid,
    email: &str,
    role_ids: &[Uuid],
) -> AdminResult<Issued> {
    let email = email.trim();
    let mut tx = lock(company.db).await?;
    rate_limit(&mut tx, actor).await?;
    let roles = invitable_roles(&mut tx, actor, role_ids).await?;
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM user_tenants ut JOIN users u ON u.id = ut.user_id
                        WHERE ut.tenant_id = $1 AND ut.deleted_at IS NULL
                          AND lower(u.email) = lower($2))",
    )
    .bind(company.tenant)
    .bind(email)
    .fetch_one(company.main)
    .await?;
    if member {
        return Err(AdminError::Conflict(ALREADY_MEMBER));
    }
    let token = new_token();
    let expires_at = Utc::now() + Duration::days(INVITATION_DAYS);
    let ids: Vec<Uuid> = roles.iter().map(|r| r.id).collect();
    let mut main = company.main.begin().await?;
    let replaced: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE invitations SET revoked_at = now(), revoked_by = $3
         WHERE tenant_id = $1 AND lower(email) = lower($2)
           AND accepted_at IS NULL AND revoked_at IS NULL
         RETURNING id",
    )
    .bind(company.tenant)
    .bind(email)
    .bind(actor)
    .fetch_all(&mut *main)
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invitations (tenant_id, email, role_ids, token_hash, expires_at, invited_by)
         VALUES ($1, $2, $3, sha256(convert_to($4, 'UTF8')), $5, $6)
         RETURNING id",
    )
    .bind(company.tenant)
    .bind(email)
    .bind(&ids)
    .bind(&token)
    .bind(expires_at)
    .bind(actor)
    .fetch_one(&mut *main)
    .await?;
    for old in replaced {
        audit(
            &mut tx,
            actor,
            "invitation_revoked",
            None,
            None,
            json!({"invitation_id": old, "replaced_by": id}),
        )
        .await?;
    }
    audit(
        &mut tx,
        actor,
        "member_invited",
        None,
        None,
        json!({"invitation_id": id, "roles": roles.iter().map(|r| &r.key).collect::<Vec<_>>(),
               "expires_at": expires_at}),
    )
    .await?;
    main.commit().await?;
    tx.commit().await?;
    Ok(Issued {
        id,
        email: email.to_string(),
        token,
        expires_at,
    })
}

/// An open invitation of this company, locked.
async fn open_invitation(
    main: &mut PgConnection,
    company: Company<'_>,
    id: Uuid,
) -> AdminResult<(String, Vec<Uuid>)> {
    sqlx::query_as(
        "SELECT email, role_ids FROM invitations
         WHERE id = $1 AND tenant_id = $2 AND accepted_at IS NULL AND revoked_at IS NULL
         FOR UPDATE",
    )
    .bind(id)
    .bind(company.tenant)
    .fetch_optional(main)
    .await?
    .ok_or(AdminError::NotFound(INVITATION_NOT_FOUND))
}

/// Sends an invitation again with a new token and 7 more days; the old
/// link stops working.
pub async fn resend(company: Company<'_>, actor: Uuid, id: Uuid) -> AdminResult<Issued> {
    let mut tx = lock(company.db).await?;
    let mut main = company.main.begin().await?;
    let (email, role_ids) = open_invitation(&mut main, company, id).await?;
    rate_limit(&mut tx, actor).await?;
    invitable_roles(&mut tx, actor, &role_ids).await?;
    let token = new_token();
    let expires_at = Utc::now() + Duration::days(INVITATION_DAYS);
    sqlx::query(
        "UPDATE invitations SET token_hash = sha256(convert_to($2, 'UTF8')), expires_at = $3,
                                sent_count = sent_count + 1, last_sent_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&token)
    .bind(expires_at)
    .execute(&mut *main)
    .await?;
    audit(
        &mut tx,
        actor,
        "invitation_resent",
        None,
        None,
        json!({"invitation_id": id, "expires_at": expires_at}),
    )
    .await?;
    main.commit().await?;
    tx.commit().await?;
    Ok(Issued {
        id,
        email,
        token,
        expires_at,
    })
}

/// Revokes an open invitation; its link stops working.
pub async fn revoke(company: Company<'_>, actor: Uuid, id: Uuid) -> AdminResult<()> {
    let mut tx = lock(company.db).await?;
    let mut main = company.main.begin().await?;
    let (_, role_ids) = open_invitation(&mut main, company, id).await?;
    let granted = granted_in(&mut tx, actor).await?;
    let roles = roles_where(&mut tx, Some(&role_ids)).await?;
    if !roles.iter().all(|role| holds(&granted, &role.grants())) {
        return Err(AdminError::Forbidden(ESCALATION));
    }
    sqlx::query("UPDATE invitations SET revoked_at = now(), revoked_by = $2 WHERE id = $1")
        .bind(id)
        .bind(actor)
        .execute(&mut *main)
        .await?;
    audit(
        &mut tx,
        actor,
        "invitation_revoked",
        None,
        None,
        json!({"invitation_id": id}),
    )
    .await?;
    main.commit().await?;
    tx.commit().await?;
    Ok(())
}

/// What the invitation link shows before it is accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct InvitationPreview {
    pub company_name: String,
    pub email: String,
    pub expires_at: DateTime<Utc>,
}

/// A valid invitation by its token: not used, not revoked, not expired,
/// its company not deleted. Anything else is [`AdminError::InvitationInvalid`],
/// the same for every reason.
#[derive(Debug, Clone)]
struct Valid {
    id: Uuid,
    tenant: Uuid,
    email: String,
    role_ids: Vec<Uuid>,
    invited_by: Uuid,
    expires_at: DateTime<Utc>,
    company_name: String,
}

async fn valid_invitation(main: &mut PgConnection, token: &str, lock: bool) -> AdminResult<Valid> {
    if token.is_empty() || token.len() > 128 {
        return Err(AdminError::InvitationInvalid);
    }
    let sql = format!(
        "SELECT i.id, i.tenant_id, i.email, i.role_ids, i.invited_by, i.expires_at, t.name
         FROM invitations i JOIN tenants t ON t.id = i.tenant_id
         WHERE i.token_hash = sha256(convert_to($1, 'UTF8'))
           AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
           AND t.deleted_at IS NULL
         {}",
        if lock { "FOR UPDATE OF i" } else { "" }
    );
    type Row = (Uuid, Uuid, String, Vec<Uuid>, Uuid, DateTime<Utc>, String);
    let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(token)
        .fetch_optional(main)
        .await?;
    let (id, tenant, email, role_ids, invited_by, expires_at, company_name) =
        row.ok_or(AdminError::InvitationInvalid)?;
    Ok(Valid {
        id,
        tenant,
        email,
        role_ids,
        invited_by,
        expires_at,
        company_name,
    })
}

/// The company and address of a valid invitation (the link's page).
pub async fn preview(main: &PgPool, token: &str) -> AdminResult<InvitationPreview> {
    let mut conn = main.acquire().await?;
    let valid = valid_invitation(&mut conn, token, false).await?;
    Ok(InvitationPreview {
        company_name: valid.company_name,
        email: valid.email,
        expires_at: valid.expires_at,
    })
}

/// The company an invitation token is for, so the caller can open its
/// database; `InvitationInvalid` when the token is not valid.
pub async fn invitation_company(main: &PgPool, token: &str) -> AdminResult<Uuid> {
    let mut conn = main.acquire().await?;
    Ok(valid_invitation(&mut conn, token, false).await?.tenant)
}

/// Accepts an invitation as `user` (logged in, or just registered through
/// it): his e-mail address must be the invitation's. The invitation is used
/// once; the membership and the roles are written, both audited. The
/// inviter must still be an active member holding the roles, else the
/// invitation is no longer valid.
pub async fn accept(company: Company<'_>, token: &str, user: Uuid) -> AdminResult<()> {
    let mut tx = lock(company.db).await?;
    let mut main = company.main.begin().await?;
    let valid = valid_invitation(&mut main, token, true).await?;
    if valid.tenant != company.tenant {
        // The token belongs to another company than the database opened.
        return Err(AdminError::InvitationInvalid);
    }
    let account: Option<Member> = sqlx::query_as(
        "SELECT u.id AS user_id, 'member'::varchar AS role, u.email, u.first_name, u.last_name,
                u.phone, u.status, u.locale, u.email_verified_at
         FROM users u
         WHERE u.id = $1 AND u.deleted_at IS NULL
           AND u.status NOT IN ('suspended', 'disabled', 'locked')",
    )
    .bind(user)
    .fetch_optional(&mut *main)
    .await?;
    let account = account.ok_or(AdminError::InvitationInvalid)?;
    if account.email.to_lowercase() != valid.email.to_lowercase() {
        return Err(AdminError::Forbidden(WRONG_EMAIL));
    }
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM user_tenants ut JOIN users u ON u.id = ut.user_id
                        WHERE ut.tenant_id = $1 AND ut.user_id = $2 AND {ACTIVE_MEMBER})"
    );
    let inviter_active: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(company.tenant)
        .bind(valid.invited_by)
        .fetch_one(&mut *main)
        .await?;
    if !inviter_active {
        return Err(AdminError::InvitationInvalid);
    }
    let roles = match invitable_roles(&mut tx, valid.invited_by, &valid.role_ids).await {
        Ok(roles) => roles,
        Err(AdminError::Repository(e)) => return Err(AdminError::Repository(e)),
        Err(_) => return Err(AdminError::InvitationInvalid),
    };
    let existing: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, deleted_at FROM user_tenants WHERE tenant_id = $1 AND user_id = $2
         FOR UPDATE",
    )
    .bind(company.tenant)
    .bind(user)
    .fetch_optional(&mut *main)
    .await?;
    match existing {
        Some((_, None)) => return Err(AdminError::Conflict(ALREADY_MEMBER)),
        Some((row, Some(_))) => {
            sqlx::query(
                "UPDATE user_tenants SET deleted_at = NULL, status = 'active', role = 'member',
                                         invited_by = $2
                 WHERE id = $1",
            )
            .bind(row)
            .bind(valid.invited_by)
            .execute(&mut *main)
            .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO user_tenants (user_id, tenant_id, status, role, invited_by)
                 VALUES ($1, $2, 'active', 'member', $3)",
            )
            .bind(user)
            .bind(company.tenant)
            .bind(valid.invited_by)
            .execute(&mut *main)
            .await?;
        }
    }
    sqlx::query("UPDATE invitations SET accepted_at = now(), accepted_by = $2 WHERE id = $1")
        .bind(valid.id)
        .bind(user)
        .execute(&mut *main)
        .await?;
    if let Err(problem) = copy_user(&mut tx, &account).await? {
        return Err(AdminError::Repository(RepositoryError::Custom(problem)));
    }
    audit(
        &mut tx,
        user,
        "member_joined",
        Some(user),
        None,
        json!({"invitation_id": valid.id, "invited_by": valid.invited_by}),
    )
    .await?;
    for role in &roles {
        sqlx::query(
            "INSERT INTO user_roles (user_id, role_id, granted_by_id) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(user)
        .bind(role.id)
        .bind(valid.invited_by)
        .execute(&mut *tx)
        .await?;
        audit(
            &mut tx,
            valid.invited_by,
            "role_granted",
            Some(user),
            Some(role.id),
            json!({"key": role.key, "invitation_id": valid.id}),
        )
        .await?;
    }
    // The company first: should the main commit fail, the roles without a
    // membership give no access, and the invitation stays open for a retry.
    tx.commit().await?;
    main.commit().await?;
    Ok(())
}

/// Whether an account exists for the invitation's address (registering
/// through the link is refused then: log in and accept). Only the holder
/// of the token learns it, who received it at that address.
pub async fn invitation_for_registration(
    main: &PgPool,
    token: &str,
) -> AdminResult<(Uuid, String)> {
    let mut conn = main.acquire().await?;
    let valid = valid_invitation(&mut conn, token, false).await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE lower(email) = lower($1))")
            .bind(&valid.email)
            .fetch_one(&mut *conn)
            .await?;
    if exists {
        return Err(AdminError::Conflict(ACCOUNT_EXISTS));
    }
    Ok((valid.tenant, valid.email))
}

/// Creates the account of an invited address: active at once, its e-mail
/// address confirmed by the link it came through.
pub async fn register_invited(
    main: &PgPool,
    email: &str,
    first_name: &str,
    last_name: &str,
    password_hash: &str,
) -> AdminResult<Uuid> {
    let result = sqlx::query_scalar(
        "INSERT INTO users (id, email, password_hash, first_name, last_name, status,
                            email_verified_at)
         VALUES ($1, $2, $3, $4, $5, 'active', now())
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(email)
    .bind(password_hash)
    .bind(first_name)
    .bind(last_name)
    .fetch_one(main)
    .await;
    match result {
        Ok(id) => Ok(id),
        Err(e) => {
            let e = RepositoryError::from(e);
            if e.is_unique_violation() {
                Err(AdminError::Conflict(ACCOUNT_EXISTS))
            } else {
                Err(e.into())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Audit log
// ---------------------------------------------------------------------------

/// An entry of the company's audit log.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct AuditEntry {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    pub actor_user_id: Option<Uuid>,
    pub actor_kind: String,
    pub event: String,
    pub subject_user_id: Option<Uuid>,
    pub role_id: Option<Uuid>,
    #[schema(value_type = Object)]
    pub detail: serde_json::Value,
}

/// A page of the audit log, newest first; `event` and `user` (actor or
/// subject) narrow it.
pub async fn audit_log(
    db: &PgPool,
    event: Option<&str>,
    user: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> AdminResult<(Vec<AuditEntry>, i64)> {
    let filter = "($1::text IS NULL OR event = $1)
                  AND ($2::uuid IS NULL OR actor_user_id = $2 OR subject_user_id = $2)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM access_audit WHERE {filter}"
    )))
    .bind(event)
    .bind(user)
    .fetch_one(db)
    .await?;
    let rows = sqlx::query_as::<_, AuditEntry>(sqlx::AssertSqlSafe(format!(
        "SELECT id, at, actor_user_id, actor_kind, event, subject_user_id, role_id, detail
         FROM access_audit WHERE {filter}
         ORDER BY at DESC, id DESC LIMIT $3 OFFSET $4"
    )))
    .bind(event)
    .bind(user)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await?;
    Ok((rows, total))
}

/// The audit log as CSV (RFC 4180), oldest first.
pub fn audit_csv(entries: &[AuditEntry]) -> String {
    fn field(text: &str) -> String {
        if text.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text.to_string()
        }
    }
    let id = |v: &Option<Uuid>| v.map(|u| u.to_string()).unwrap_or_default();
    let mut out =
        String::from("at,actor_kind,actor_user_id,event,subject_user_id,role_id,detail\r\n");
    for e in entries {
        out.push_str(
            &[
                e.at.to_rfc3339(),
                e.actor_kind.clone(),
                id(&e.actor_user_id),
                e.event.clone(),
                id(&e.subject_user_id),
                id(&e.role_id),
                e.detail.to_string(),
            ]
            .iter()
            .map(|t| field(t))
            .collect::<Vec<_>>()
            .join(","),
        );
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn grants(pairs: &[(&str, &str)]) -> Granted {
        Granted {
            all: false,
            pairs: pairs
                .iter()
                .map(|(m, a)| (m.to_string(), a.to_string()))
                .collect(),
        }
    }

    fn role(all: bool, pairs: &[(&str, &str)]) -> RoleGrants {
        RoleGrants {
            all,
            pairs: grants(pairs).pairs,
        }
    }

    #[test]
    fn only_held_permissions_can_be_given() {
        let manager = grants(&[("users", "administer"), ("vat_returns", "view")]);
        assert!(holds(&manager, &role(false, &[("vat_returns", "view")])));
        assert!(!holds(&manager, &role(false, &[("vat_returns", "close")])));
        // Only who holds every permission gives the role with all of them.
        assert!(!holds(&manager, &role(true, &[])));
        assert!(holds(&Granted::everything(), &role(true, &[])));
        assert!(holds(&manager, &role(false, &[])));
    }

    #[test]
    fn the_last_admin_is_counted() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        assert_eq!(admins_left(&BTreeSet::from([a]), a), 0);
        assert_eq!(admins_left(&BTreeSet::from([a, b]), a), 1);
        assert_eq!(admins_left(&BTreeSet::from([a]), b), 1);
    }

    #[test]
    fn custom_keys_are_checked_and_standard_keys_reserved() {
        assert_eq!(role_key(None, "Verkoop Gent").unwrap(), "verkoop_gent");
        assert_eq!(role_key(None, " Könyvelő  (2) ").unwrap(), "konyvelo_2");
        assert_eq!(role_key(Some("eigen_1"), "x").unwrap(), "eigen_1");
        for (key, name) in [(Some("Boekhouder"), "x"), (None, "!!!"), (Some("a-b"), "x")] {
            assert!(
                matches!(
                    role_key(key, name),
                    Err(AdminError::Invalid("key", KEY_INVALID))
                ),
                "{key:?} {name}"
            );
        }
        for (key, name) in [(Some("boekhouder"), "x"), (None, "Bedrijfsbeheerder")] {
            assert!(
                matches!(
                    role_key(key, name),
                    Err(AdminError::Invalid("key", RESERVED_KEY))
                ),
                "{key:?} {name}"
            );
        }
    }

    #[test]
    fn permissions_are_parsed_from_the_catalogue_only() {
        assert_eq!(
            parse_permission("vat_returns:close"),
            Some((Module::VatReturns, Action::Close))
        );
        assert_eq!(parse_permission("year_end:post"), None);
        assert_eq!(parse_permission("nothing"), None);
        assert!(parse_permissions(&["quotes:view".into(), "x:y".into()]).is_err());
    }

    #[test]
    fn tokens_are_long_random_and_url_safe() {
        let (a, b) = (new_token(), new_token());
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
    }

    #[test]
    fn the_csv_quotes_its_fields() {
        let entry = AuditEntry {
            id: Uuid::nil(),
            at: "2026-12-18T10:00:00Z".parse().unwrap(),
            actor_user_id: None,
            actor_kind: "system".into(),
            event: "role_changed".into(),
            subject_user_id: None,
            role_id: None,
            detail: json!({"added": ["a:b", "c:d"]}),
        };
        assert_eq!(
            audit_csv(&[entry]),
            "at,actor_kind,actor_user_id,event,subject_user_id,role_id,detail\r\n\
             2026-12-18T10:00:00+00:00,system,,role_changed,,,\"{\"\"added\"\":[\"\"a:b\"\",\"\"c:d\"\"]}\"\r\n"
        );
    }
}
