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

//! The integrations, their roles and API keys in the company database.
//! Every change takes the company's access lock (as the changes of
//! members and roles do), checks the escalation rules of
//! `docs/access-control.md` (an administrator grants only roles and scopes
//! whose permissions he holds himself) and writes the audit log.

use chrono::{DateTime, Utc};
use obvia::access::roles::Granted;
use obvia::common::error::RepositoryError;
use obvia::integrations::{allowed_pair, keys, parse_pair, role_allowed_for_integrations};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;
use uuid::Uuid;

pub const NOT_FOUND: &str = "Az integráció nem található";
pub const KEY_NOT_FOUND: &str = "Az API-kulcs nem található";
pub const NAME_REQUIRED: &str = "Az integráció neve kötelező (legfeljebb 100 karakter)";
pub const KEY_NAME_REQUIRED: &str = "Az API-kulcs neve kötelező (legfeljebb 100 karakter)";
pub const NAME_TAKEN: &str = "Már van ilyen nevű integráció";
pub const ROLE_REQUIRED: &str = "Egy integrációnak legalább egy szerepköre van";
pub const ROLE_UNKNOWN: &str = "Ismeretlen szerepkör";
pub const ROLE_NOT_FOR_INTEGRATIONS: &str =
    "A cégadminisztrátor szerepköre nem adható integrációnak";
pub const NOT_HELD: &str = "Csak olyan jogosultságot adhat, amellyel ön is rendelkezik";
pub const SCOPE_REQUIRED: &str = "Egy API-kulcsnak legalább egy jogosultsága van";
pub const SCOPE_INVALID: &str = "Ez a jogosultság nem adható API-kulcsnak";
pub const SCOPE_NOT_IN_ROLES: &str =
    "Az integráció szerepkörei nem tartalmazzák ezt a jogosultságot";
pub const EXPIRY_IN_PAST: &str = "A lejárat dátuma a jövőben legyen";
pub const IP_INVALID: &str = "Érvénytelen IP-cím vagy tartomány";
pub const INTEGRATION_INACTIVE: &str = "Az integráció ki van kapcsolva";

/// The lock every change of members, roles and integrations takes.
pub const LOCK: &str = "SELECT pg_advisory_xact_lock(hashtext('obvia.access'))";

/// Why a change is refused.
#[derive(Debug)]
pub enum Fail {
    NotFound(&'static str),
    Invalid(&'static str, Option<String>),
    /// The actor lacks a permission he wants to give.
    NotHeld(String),
    Conflict(&'static str),
    Repo(RepositoryError),
}

impl From<sqlx::Error> for Fail {
    fn from(e: sqlx::Error) -> Self {
        Fail::Repo(e.into())
    }
}

impl From<RepositoryError> for Fail {
    fn from(e: RepositoryError) -> Self {
        Fail::Repo(e)
    }
}

pub type R<T> = Result<T, Fail>;

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct RoleRef {
    pub id: Uuid,
    pub key: String,
    pub name: String,
}

/// An API key as the screens show it: never its secret.
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct KeyView {
    pub id: Uuid,
    pub name: String,
    /// `obv_…_<prefix>_…`: enough to recognise the key.
    pub shown: String,
    pub scopes: Vec<String>,
    pub ip_allowlist: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct IntegrationView {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub active: bool,
    pub roles: Vec<RoleRef>,
    /// What its keys may hold at most: the permissions of its roles that
    /// a key may have (`module:action`).
    pub permissions: Vec<String>,
    pub keys: Vec<KeyView>,
    pub created_at: DateTime<Utc>,
}

/// A role with what it holds.
struct RoleGrant {
    reference: RoleRef,
    all: bool,
    pairs: BTreeSet<(String, String)>,
}

/// A role and one of its pairs, as read.
type RoleRow = (Uuid, String, String, bool, Option<String>, Option<String>);

async fn roles_by_id(conn: &mut PgConnection, ids: &[Uuid]) -> R<Vec<RoleGrant>> {
    let rows: Vec<RoleRow> = sqlx::query_as(
        "SELECT r.id, r.key, r.name, r.all_permissions, rp.module, rp.action
         FROM roles r LEFT JOIN role_permissions rp ON rp.role_id = r.id
         WHERE r.id = ANY($1) ORDER BY r.standard DESC, r.name, r.id",
    )
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut out: Vec<RoleGrant> = Vec::new();
    for (id, key, name, all, module, action) in rows {
        if out.last().is_none_or(|r| r.reference.id != id) {
            out.push(RoleGrant {
                reference: RoleRef { id, key, name },
                all,
                pairs: BTreeSet::new(),
            });
        }
        if let (Some(m), Some(a), Some(last)) = (module, action, out.last_mut()) {
            last.pairs.insert((m, a));
        }
    }
    Ok(out)
}

/// The roles an integration may get from this actor; refuses otherwise.
async fn grantable(conn: &mut PgConnection, actor: &Granted, ids: &[Uuid]) -> R<Vec<RoleGrant>> {
    let ids: Vec<Uuid> = ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if ids.is_empty() {
        return Err(Fail::Invalid(ROLE_REQUIRED, None));
    }
    let roles = roles_by_id(conn, &ids).await?;
    if roles.len() != ids.len() {
        return Err(Fail::Invalid(ROLE_UNKNOWN, None));
    }
    for role in &roles {
        if !role_allowed_for_integrations(role.all) {
            return Err(Fail::Invalid(
                ROLE_NOT_FOR_INTEGRATIONS,
                Some(role.reference.key.clone()),
            ));
        }
        if !actor.all
            && let Some((m, a)) = role.pairs.iter().find(|p| !actor.pairs.contains(*p))
        {
            return Err(Fail::NotHeld(format!("{m}:{a}")));
        }
    }
    Ok(roles)
}

/// The permissions of an integration's roles that a key may hold.
fn key_permissions(roles: &[RoleGrant]) -> BTreeSet<(String, String)> {
    roles
        .iter()
        .flat_map(|r| r.pairs.iter().cloned())
        .filter(|(m, a)| allowed_pair(m, a))
        .collect()
}

fn pair_text((m, a): &(String, String)) -> String {
    format!("{m}:{a}")
}

pub async fn audit(
    conn: &mut PgConnection,
    actor: Uuid,
    event: &str,
    subject: Uuid,
    detail: serde_json::Value,
) -> R<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, subject_user_id, detail)
         VALUES ($1, 'user', $2, $3, $4)",
    )
    .bind(actor)
    .bind(event)
    .bind(subject)
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}

pub(crate) fn check_name(name: &str, message: &'static str) -> R<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(Fail::Invalid(message, None));
    }
    Ok(name.to_string())
}

#[derive(sqlx::FromRow)]
struct KeyRowView {
    id: Uuid,
    integration_id: Uuid,
    name: String,
    prefix: String,
    scopes: Vec<String>,
    ip_allowlist: Vec<ipnetwork::IpNetwork>,
    expires_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
    last_used_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<KeyRowView> for KeyView {
    fn from(k: KeyRowView) -> Self {
        KeyView {
            id: k.id,
            name: k.name,
            shown: keys::shown(&k.prefix),
            scopes: k.scopes,
            ip_allowlist: k.ip_allowlist.iter().map(|n| n.to_string()).collect(),
            expires_at: k.expires_at,
            revoked_at: k.revoked_at,
            last_used_at: k.last_used_at,
            created_at: k.created_at,
        }
    }
}

/// The integrations of the company with their roles and keys.
pub async fn list(db: &PgPool) -> R<Vec<IntegrationView>> {
    let mut conn = db.acquire().await?;
    let rows: Vec<(Uuid, String, String, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, name, description, active, created_at FROM integrations
         ORDER BY lower(name), id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let held: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT user_id, role_id FROM user_roles WHERE user_id = ANY($1)")
            .bind(&ids)
            .fetch_all(&mut *conn)
            .await?;
    let role_ids: Vec<Uuid> = held.iter().map(|h| h.1).collect();
    let roles = roles_by_id(&mut conn, &role_ids).await?;
    let key_rows: Vec<KeyRowView> = sqlx::query_as(
        "SELECT id, integration_id, name, prefix, scopes, ip_allowlist, expires_at, revoked_at,
                last_used_at, created_at
         FROM api_keys WHERE integration_id = ANY($1)
         ORDER BY revoked_at IS NOT NULL, created_at DESC, id",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut keys_of: BTreeMap<Uuid, Vec<KeyView>> = BTreeMap::new();
    for key in key_rows {
        keys_of
            .entry(key.integration_id)
            .or_default()
            .push(key.into());
    }
    Ok(rows
        .into_iter()
        .map(|(id, name, description, active, created_at)| {
            let mine: Vec<&RoleGrant> = roles
                .iter()
                .filter(|r| held.contains(&(id, r.reference.id)))
                .collect();
            let permissions = mine
                .iter()
                .flat_map(|r| r.pairs.iter())
                .filter(|(m, a)| allowed_pair(m, a))
                .map(pair_text)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            IntegrationView {
                id,
                name,
                description,
                active,
                roles: mine.iter().map(|r| r.reference.clone()).collect(),
                permissions,
                keys: keys_of.remove(&id).unwrap_or_default(),
                created_at,
            }
        })
        .collect())
}

/// What the screen offers: the roles an integration may hold and every
/// permission a key may have.
#[derive(Debug, Serialize, ToSchema)]
pub struct Options {
    pub roles: Vec<RoleRef>,
    pub scopes: Vec<String>,
    /// The events a webhook can subscribe to, with the permission
    /// (`module:view`) its integration needs to receive each.
    pub events: Vec<EventOption>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EventOption {
    pub name: String,
    pub permission: String,
}

pub async fn options(db: &PgPool) -> R<Options> {
    let roles: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, key, name FROM roles WHERE NOT all_permissions
         ORDER BY standard DESC, name, id",
    )
    .fetch_all(db)
    .await?;
    let scopes = obvia::access::CATALOGUE
        .iter()
        .flat_map(|(m, actions)| actions.iter().map(move |a| (m.key(), a.key())))
        .filter(|(m, a)| allowed_pair(m, a))
        .map(|(m, a)| format!("{m}:{a}"))
        .collect();
    Ok(Options {
        roles: roles
            .into_iter()
            .map(|(id, key, name)| RoleRef { id, key, name })
            .collect(),
        scopes,
        events: obvia::integrations::outbox::EVENTS
            .iter()
            .map(|(name, module)| EventOption {
                name: name.to_string(),
                permission: format!("{}:view", module.key()),
            })
            // Events about the integration's own requests need no
            // permission (`outbox::OWN_EVENTS`), only their app in the build.
            .chain(
                obvia::integrations::outbox::OWN_EVENTS
                    .iter()
                    .filter(|_| obvia::modules::is_built("approvals"))
                    .map(|name| EventOption {
                        name: name.to_string(),
                        permission: String::new(),
                    }),
            )
            .collect(),
    })
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct IntegrationInput {
    /// Absent when creating.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Absent when creating (a new integration is active).
    #[serde(default)]
    pub active: Option<bool>,
    pub role_ids: Vec<Uuid>,
}

fn unique_name(e: sqlx::Error) -> Fail {
    let e = RepositoryError::from(e);
    if e.is_unique_violation() {
        Fail::Conflict(NAME_TAKEN)
    } else {
        Fail::Repo(e)
    }
}

/// A new integration: a principal of the company with these roles.
pub async fn create(
    conn: &mut PgConnection,
    actor: Uuid,
    actor_granted: &Granted,
    input: &IntegrationInput,
) -> R<Uuid> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let name = check_name(&input.name, NAME_REQUIRED)?;
    let roles = grantable(conn, actor_granted, &input.role_ids).await?;
    let id = Uuid::now_v7();
    // The address is reserved (RFC 2606) and never receives mail; an
    // integration has no login in the main database at all.
    sqlx::query(
        "INSERT INTO users (id, email, first_name, last_name, status, kind)
         VALUES ($1, $2, 'Integration', $3, 'active', 'integration')",
    )
    .bind(id)
    .bind(format!("integration-{}@integrations.invalid", id.simple()))
    .bind(&name)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO integrations (id, name, description, created_by_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(&name)
    .bind(input.description.trim())
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(unique_name)?;
    for role in &roles {
        sqlx::query("INSERT INTO user_roles (user_id, role_id, granted_by_id) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(role.reference.id)
            .bind(actor)
            .execute(&mut *conn)
            .await?;
    }
    let keys: Vec<&str> = roles.iter().map(|r| r.reference.key.as_str()).collect();
    audit(
        conn,
        actor,
        "integration_created",
        id,
        json!({ "name": name, "roles": keys }),
    )
    .await?;
    Ok(id)
}

/// Changes an integration: name, description, active, roles.
pub async fn update(
    conn: &mut PgConnection,
    actor: Uuid,
    actor_granted: &Granted,
    input: &IntegrationInput,
) -> R<()> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let id = input.id.ok_or(Fail::NotFound(NOT_FOUND))?;
    let before: Option<bool> =
        sqlx::query_scalar("SELECT active FROM integrations WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let was_active = before.ok_or(Fail::NotFound(NOT_FOUND))?;
    let name = check_name(&input.name, NAME_REQUIRED)?;
    let current: Vec<Uuid> =
        sqlx::query_scalar("SELECT role_id FROM user_roles WHERE user_id = $1")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    let wanted: BTreeSet<Uuid> = input.role_ids.iter().copied().collect();
    let added: Vec<Uuid> = wanted
        .iter()
        .filter(|r| !current.contains(r))
        .copied()
        .collect();
    let removed: Vec<Uuid> = current
        .iter()
        .filter(|r| !wanted.contains(r))
        .copied()
        .collect();
    if wanted.is_empty() {
        return Err(Fail::Invalid(ROLE_REQUIRED, None));
    }
    // The roles it keeps were checked when given; the new ones now.
    let wanted_ids: Vec<Uuid> = wanted.iter().copied().collect();
    let roles = roles_by_id(conn, &wanted_ids).await?;
    if roles.len() != wanted_ids.len() {
        return Err(Fail::Invalid(ROLE_UNKNOWN, None));
    }
    if !added.is_empty() {
        grantable(conn, actor_granted, &added).await?;
    }
    let active = input.active.unwrap_or(was_active);
    sqlx::query(
        "UPDATE integrations SET name = $2, description = $3, active = $4, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(input.description.trim())
    .bind(active)
    .execute(&mut *conn)
    .await
    .map_err(unique_name)?;
    sqlx::query("UPDATE users SET last_name = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&name)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1 AND role_id = ANY($2)")
        .bind(id)
        .bind(&removed)
        .execute(&mut *conn)
        .await?;
    for role in &added {
        sqlx::query("INSERT INTO user_roles (user_id, role_id, granted_by_id) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(role)
            .bind(actor)
            .execute(&mut *conn)
            .await?;
    }
    let key_of = |rid: &Uuid| {
        roles
            .iter()
            .find(|r| r.reference.id == *rid)
            .map_or_else(|| rid.to_string(), |r| r.reference.key.clone())
    };
    audit(
        conn,
        actor,
        "integration_changed",
        id,
        json!({
            "name": name,
            "active": active,
            "roles_added": added.iter().map(key_of).collect::<Vec<_>>(),
            "roles_removed": removed.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
        }),
    )
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct KeyInput {
    pub integration_id: Uuid,
    pub name: String,
    /// `module:action` pairs; at least one.
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    /// Addresses or networks (`203.0.113.7`, `198.51.100.0/24`); empty: any.
    #[serde(default)]
    pub ip_allowlist: Vec<String>,
}

/// A new key, shown once.
#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedKey {
    pub key: KeyView,
    /// The whole key: shown only now, stored only as a hash.
    pub token: String,
}

/// Makes a key of an integration of the company `tenant`.
pub async fn create_key(
    conn: &mut PgConnection,
    tenant: Uuid,
    actor: Uuid,
    actor_granted: &Granted,
    input: &KeyInput,
) -> R<CreatedKey> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let active: Option<bool> = sqlx::query_scalar("SELECT active FROM integrations WHERE id = $1")
        .bind(input.integration_id)
        .fetch_optional(&mut *conn)
        .await?;
    match active {
        None => return Err(Fail::NotFound(NOT_FOUND)),
        Some(false) => return Err(Fail::Invalid(INTEGRATION_INACTIVE, None)),
        Some(true) => {}
    }
    let name = check_name(&input.name, KEY_NAME_REQUIRED)?;
    let role_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT role_id FROM user_roles WHERE user_id = $1")
            .bind(input.integration_id)
            .fetch_all(&mut *conn)
            .await?;
    let ceiling = key_permissions(&roles_by_id(conn, &role_ids).await?);
    let mut scopes = BTreeSet::new();
    for text in &input.scopes {
        let pair = parse_pair(text.trim())
            .filter(|(m, a)| allowed_pair(m, a))
            .ok_or_else(|| Fail::Invalid(SCOPE_INVALID, Some(text.clone())))?;
        if !ceiling.contains(&pair) {
            return Err(Fail::Invalid(SCOPE_NOT_IN_ROLES, Some(text.clone())));
        }
        if !actor_granted.all && !actor_granted.pairs.contains(&pair) {
            return Err(Fail::NotHeld(text.clone()));
        }
        scopes.insert(pair);
    }
    if scopes.is_empty() {
        return Err(Fail::Invalid(SCOPE_REQUIRED, None));
    }
    if input.expires_at.is_some_and(|at| at <= Utc::now()) {
        return Err(Fail::Invalid(EXPIRY_IN_PAST, None));
    }
    let mut allow = Vec::new();
    for text in &input.ip_allowlist {
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let net: ipnetwork::IpNetwork = text
            .parse()
            .map_err(|_| Fail::Invalid(IP_INVALID, Some(text.to_string())))?;
        allow.push(net);
    }
    if allow.len() > 50 {
        return Err(Fail::Invalid(IP_INVALID, None));
    }
    let new = keys::generate(tenant);
    let scope_texts: Vec<String> = scopes.iter().map(pair_text).collect();
    let row: KeyRowView = sqlx::query_as(
        "INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, ip_allowlist,
                               expires_at, created_by_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING id, integration_id, name, prefix, scopes, ip_allowlist, expires_at, revoked_at,
                   last_used_at, created_at",
    )
    .bind(input.integration_id)
    .bind(&name)
    .bind(&new.prefix)
    .bind(&new.hash)
    .bind(&scope_texts)
    .bind(&allow)
    .bind(input.expires_at)
    .bind(actor)
    .fetch_one(&mut *conn)
    .await?;
    audit(
        conn,
        actor,
        "api_key_created",
        input.integration_id,
        json!({
            "key_id": row.id,
            "name": name,
            "prefix": new.prefix,
            "scopes": scope_texts,
            "expires_at": input.expires_at,
            "ip_allowlist": allow.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
        }),
    )
    .await?;
    Ok(CreatedKey {
        key: row.into(),
        token: new.token,
    })
}

/// Revokes a key; revoking it again changes nothing.
pub async fn revoke_key(conn: &mut PgConnection, actor: Uuid, id: Uuid) -> R<()> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let found: Option<(Uuid, Option<DateTime<Utc>>, String)> = sqlx::query_as(
        "SELECT integration_id, revoked_at, prefix FROM api_keys WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let (integration, revoked, prefix) = found.ok_or(Fail::NotFound(KEY_NOT_FOUND))?;
    if revoked.is_some() {
        return Ok(());
    }
    sqlx::query("UPDATE api_keys SET revoked_at = now(), revoked_by_id = $2 WHERE id = $1")
        .bind(id)
        .bind(actor)
        .execute(&mut *conn)
        .await?;
    audit(
        conn,
        actor,
        "api_key_revoked",
        integration,
        json!({ "key_id": id, "prefix": prefix }),
    )
    .await
}
