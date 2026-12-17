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
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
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

/// The members of one company and its creator (`tenants.created_by`).
#[derive(Debug, Clone)]
pub struct CompanyMembers {
    pub created_by: Uuid,
    pub members: Vec<Member>,
}

/// What [`AccessRepository::prepare`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrepareReport {
    pub roles_created: usize,
    pub roles_changed: usize,
    /// User and role key of each grant by the migration.
    pub grants: Vec<(Uuid, &'static str)>,
    pub warnings: Vec<String>,
}

impl PrepareReport {
    pub fn changed(&self) -> bool {
        self.roles_created + self.roles_changed + self.grants.len() > 0
    }
}

#[async_trait]
pub trait AccessRepository: Send + Sync {
    /// The permissions of the user in this company: the sum of his roles.
    async fn granted(&self, user_id: Uuid) -> RepositoryResult<Granted>;
    /// Writes the standard roles from the code and gives each member who
    /// never had a role the role of his `user_tenants.role`. Idempotent:
    /// a second run changes nothing.
    async fn prepare(&self, company: &CompanyMembers) -> RepositoryResult<PrepareReport>;
}

/// Test only: every user holds every permission and nothing is written;
/// the access repository of `MockAppState` unless a test sets another.
#[cfg(test)]
pub struct AllowAll;

#[cfg(test)]
#[async_trait]
impl AccessRepository for AllowAll {
    async fn granted(&self, _user_id: Uuid) -> RepositoryResult<Granted> {
        Ok(Granted::everything())
    }
    async fn prepare(&self, _company: &CompanyMembers) -> RepositoryResult<PrepareReport> {
        Ok(PrepareReport::default())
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
}

#[async_trait]
impl AccessRepository for PgPool {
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
        for role in STANDARD_ROLES {
            sync_standard_role(&mut tx, role, &mut report).await?;
        }
        migrate_members(&mut tx, company, &mut report).await?;
        tx.commit().await?;
        Ok(report)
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
        return Err(RepositoryError::Custom(format!(
            "a custom role has the key of the standard role {}",
            role.key
        )));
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
/// yet (only the creator of a company is copied today).
async fn copy_user(conn: &mut PgConnection, member: &Member) -> RepositoryResult<()> {
    sqlx::query(
        "INSERT INTO users (id, email, first_name, last_name, phone, status, locale,
                            email_verified_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT DO NOTHING",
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
    Ok(())
}

async fn grant(conn: &mut PgConnection, member: &Member, key: &str) -> RepositoryResult<Uuid> {
    copy_user(&mut *conn, member).await?;
    let role_id: Uuid = sqlx::query_scalar(
        "INSERT INTO user_roles (user_id, role_id)
         SELECT $1, id FROM roles WHERE key = $2
         ON CONFLICT DO NOTHING
         RETURNING role_id",
    )
    .bind(member.user_id)
    .bind(key)
    .fetch_optional(&mut *conn)
    .await?
    .map_or_else(
        || {
            Err(RepositoryError::Custom(format!(
                "role {key} not granted to {}",
                member.user_id
            )))
        },
        Ok,
    )?;
    Ok(role_id)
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

async fn migrate_members(
    conn: &mut PgConnection,
    company: &CompanyMembers,
    report: &mut PrepareReport,
) -> RepositoryResult<()> {
    for member in &company.members {
        // A member who has a role, or who got one from the migration before
        // (and may since have lost it), is left alone.
        let done: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM user_roles WHERE user_id = $1)
                 OR EXISTS (SELECT 1 FROM access_audit
                            WHERE subject_user_id = $1 AND actor_kind = 'migration'
                              AND event = 'role_granted')",
        )
        .bind(member.user_id)
        .fetch_one(&mut *conn)
        .await?;
        if done {
            continue;
        }
        let (key, warning) = migration_role(company, member);
        if let Some(warning) = warning {
            report.warnings.push(warning);
        }
        let role_id = grant(conn, member, key).await?;
        audit(
            conn,
            "migration",
            "role_granted",
            Some(member.user_id),
            Some(role_id),
            json!({"key": key, "from": member.role}),
        )
        .await?;
        report.grants.push((member.user_id, key));
    }
    let has_owner = company.members.iter().any(|m| m.role == "owner");
    let creator_member = company
        .members
        .iter()
        .any(|m| m.user_id == company.created_by);
    if !company.members.is_empty() && !has_owner && !creator_member {
        let admins: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM user_roles ur JOIN roles r ON r.id = ur.role_id
             WHERE r.key = $1",
        )
        .bind(BEDRIJFSBEHEERDER)
        .fetch_one(&mut *conn)
        .await?;
        if admins == 0 {
            report.warnings.push(
                "no owner and the creator is no longer a member: no bedrijfsbeheerder; \
                 use the recovery command (obvia_cli access recover)"
                    .into(),
            );
        }
    }
    Ok(())
}

/// The members of a company, from the main database.
pub async fn members(main: &PgPool, tenant_id: Uuid) -> RepositoryResult<Vec<Member>> {
    Ok(sqlx::query_as::<_, Member>(
        "SELECT ut.user_id, ut.role, u.email, u.first_name, u.last_name, u.phone, u.status,
                u.locale, u.email_verified_at
         FROM user_tenants ut
         JOIN users u ON u.id = ut.user_id
         WHERE ut.tenant_id = $1 AND ut.deleted_at IS NULL AND u.deleted_at IS NULL
         ORDER BY ut.created_at, ut.user_id",
    )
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

/// Outcome of a change to the systeembeheerder flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagOutcome {
    Changed,
    Unchanged,
    UnknownUser,
}

/// Sets or clears `users.is_instance_admin`, logged in `instance_audit`.
pub async fn set_instance_admin(
    main: &PgPool,
    email: &str,
    on: bool,
) -> RepositoryResult<FlagOutcome> {
    let mut tx = main.begin().await?;
    let user: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, is_instance_admin FROM users
         WHERE lower(email) = lower($1) AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(email)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((user_id, current)) = user else {
        return Ok(FlagOutcome::UnknownUser);
    };
    if current == on {
        return Ok(FlagOutcome::Unchanged);
    }
    sqlx::query("UPDATE users SET is_instance_admin = $2 WHERE id = $1")
        .bind(user_id)
        .bind(on)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO instance_audit (actor_kind, event, subject_user_id) VALUES ('cli', $1, $2)",
    )
    .bind(if on {
        "instance_admin_granted"
    } else {
        "instance_admin_revoked"
    })
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(FlagOutcome::Changed)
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
    /// The company still has bedrijfsbeheerders; nothing changed.
    HasAdmins(Vec<String>),
    NotAMember,
}

/// Break glass: makes a member bedrijfsbeheerder of a company that has none
/// left. Logged in the company's `access_audit` and in `instance_audit`.
pub async fn recover(
    main: &PgPool,
    company: &PgPool,
    tenant_id: Uuid,
    email: &str,
) -> RepositoryResult<RecoveryOutcome> {
    let Some(member) = members(main, tenant_id)
        .await?
        .into_iter()
        .find(|m| m.email.eq_ignore_ascii_case(email))
    else {
        return Ok(RecoveryOutcome::NotAMember);
    };
    let mut tx = company.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia.access'))")
        .execute(&mut *tx)
        .await?;
    let admins: Vec<String> = sqlx::query_scalar(
        "SELECT u.email FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         JOIN users u ON u.id = ur.user_id
         WHERE r.key = $1
         ORDER BY u.email",
    )
    .bind(BEDRIJFSBEHEERDER)
    .fetch_all(&mut *tx)
    .await?;
    if !admins.is_empty() {
        return Ok(RecoveryOutcome::HasAdmins(admins));
    }
    let role_id = grant(&mut tx, &member, BEDRIJFSBEHEERDER).await?;
    audit(
        &mut tx,
        "instance_admin",
        "recovery_grant",
        Some(member.user_id),
        Some(role_id),
        json!({"key": BEDRIJFSBEHEERDER, "via": "cli"}),
    )
    .await?;
    tx.commit().await?;
    sqlx::query(
        "INSERT INTO instance_audit (actor_kind, event, subject_user_id, tenant_id)
         VALUES ('cli', 'recovery_grant', $1, $2)",
    )
    .bind(member.user_id)
    .bind(tenant_id)
    .execute(main)
    .await?;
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
