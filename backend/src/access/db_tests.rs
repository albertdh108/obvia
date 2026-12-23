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

//! The roles on a real database (step R1 of `docs/access-control.md`).
//!
//! On a scratch company database with all tenant migrations and nothing
//! else (never a real tenant); it commits, so recreate it before a rerun:
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_access \
//!     cargo test access_on_a_database -- --ignored
//!
//! On copies of a real company and of the main database (never the
//! originals): the migrations of this branch are applied to the copies,
//! extra members are added to the copy of the main database, then the
//! company is prepared twice:
//!
//!   OBVIA_TEST_MAIN_DATABASE_URL=postgres://.../copy_of_main \
//!   OBVIA_TEST_COMPANY_DATABASE_URL=postgres://.../copy_of_tenant \
//!   OBVIA_TEST_TENANT_ID=<tenant id> \
//!     cargo test access_on_copies_of_a_company -- --ignored

use super::check::{Checker, Refusal, check_in};
use super::repository::tests::member;
use super::repository::{
    AccessRepository, CompanyMembers, FlagOutcome, PrepareReport, RecoveryOutcome, members,
    prepare_company, recover, set_instance_admin,
};
use super::roles::{
    BEDRIJFSBEHEERDER, EXTERNE_ACCOUNTANT, LID_OVERGANG, STANDARD_ROLES, catalogue_pairs,
};
use super::{Action, Module, Permission};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::collections::BTreeSet;
use std::sync::Arc;
use uuid::Uuid;

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// Every catalogue pair is allowed: nobody is locked out.
async fn holds_everything(pool: &PgPool, user: Uuid) {
    let granted = pool.granted(user).await.unwrap();
    assert!(granted.all, "{user} is no bedrijfsbeheerder");
    for (module, action) in catalogue_pairs() {
        assert!(granted.allows(Permission::Grant(module, action)));
    }
}

/// The standard roles in the database are those of the code.
async fn standard_roles_match_the_code(pool: &PgPool) {
    for role in STANDARD_ROLES {
        let (id, all): (Uuid, bool) =
            sqlx::query_as("SELECT id, all_permissions FROM roles WHERE key = $1 AND standard")
                .bind(role.key)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(all, role.all_permissions(), "{}", role.key);
        let stored: BTreeSet<(String, String)> =
            sqlx::query_as("SELECT module, action FROM role_permissions WHERE role_id = $1")
                .bind(id)
                .fetch_all(pool)
                .await
                .unwrap()
                .into_iter()
                .collect();
        let code: BTreeSet<(String, String)> = role
            .pairs()
            .into_iter()
            .map(|(m, a)| (m.key().to_string(), a.key().to_string()))
            .collect();
        assert_eq!(stored, code, "{}", role.key);
    }
}

async fn changes_are_refused(pool: &PgPool) {
    for sql in [
        "UPDATE roles SET name = 'x' WHERE key = 'boekhouder'",
        "DELETE FROM roles WHERE key = 'auditor'",
        "INSERT INTO role_permissions (role_id, module, action)
         SELECT id, 'vat_returns', 'close' FROM roles WHERE key = 'boekhouder'",
        "DELETE FROM role_permissions
         WHERE role_id = (SELECT id FROM roles WHERE key = 'verkoper')",
        "INSERT INTO roles (key, name, standard) VALUES ('fake', 'Fake', true)",
        "UPDATE access_audit SET event = 'denied'",
        "DELETE FROM access_audit",
        "TRUNCATE access_audit",
    ] {
        assert!(sqlx::query(sql).execute(pool).await.is_err(), "{sql}");
    }
    // A custom role may change.
    sqlx::query("INSERT INTO roles (key, name) VALUES ('eigen_rol', 'Eigen rol')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO role_permissions (role_id, module, action)
         SELECT id, 'quotes', 'view' FROM roles WHERE key = 'eigen_rol'",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM roles WHERE key = 'eigen_rol'")
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore]
async fn access_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        panic!("set OBVIA_TEST_DATABASE_URL to a scratch company database");
    };
    let pool = PgPool::connect(&url).await.unwrap();
    let (owner, plain, accountant, odd, clash) = (
        member("owner"),
        member("member"),
        member("accountant"),
        member("boss"),
        member("member"),
    );
    // Another user of the company database already has the e-mail address
    // of one member.
    let squatter = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, email, status) VALUES ($1, $2, 'active')")
        .bind(squatter)
        .bind(&clash.email)
        .execute(&pool)
        .await
        .unwrap();
    let company = CompanyMembers {
        created_by: owner.user_id,
        members: vec![
            clash.clone(),
            owner.clone(),
            plain.clone(),
            accountant.clone(),
            odd.clone(),
        ],
    };

    // The clash does not stop the others; the company is not set up.
    let report = pool.prepare(&company).await.unwrap();
    assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
    assert!(report.problems[0].contains("e-mail address"));
    let state = pool.setup().await.unwrap().unwrap();
    assert!(!state.complete);
    assert_eq!(state.problems, report.problems);
    assert_eq!(report.roles_created, STANDARD_ROLES.len());
    assert_eq!(report.roles_changed, 0);
    assert_eq!(
        report.grants,
        vec![
            (owner.user_id, BEDRIJFSBEHEERDER),
            (plain.user_id, LID_OVERGANG),
            (accountant.user_id, EXTERNE_ACCOUNTANT),
            (odd.user_id, LID_OVERGANG),
        ]
    );
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    standard_roles_match_the_code(&pool).await;

    // No lockout: the owner holds everything; a member everything but user
    // and company administration; the accountant what his role has.
    holds_everything(&pool, owner.user_id).await;
    let lid = pool.granted(plain.user_id).await.unwrap();
    assert!(!lid.allows(Permission::Grant(Module::Users, Action::Administer)));
    assert!(!lid.allows(Permission::Grant(Module::Company, Action::Administer)));
    assert!(lid.allows(Permission::Grant(Module::VatReturns, Action::Close)));
    let accountant_granted = pool.granted(accountant.user_id).await.unwrap();
    assert!(accountant_granted.allows(Permission::Grant(Module::VatReturns, Action::Close)));
    assert!(!accountant_granted.allows(Permission::Grant(Module::JournalEntries, Action::Post)));
    // The members were copied into the company's users table.
    assert_eq!(count(&pool, "SELECT count(*) FROM users").await, 5);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM access_audit").await,
        STANDARD_ROLES.len() as i64 + 4
    );

    // Once the clash is solved, the next start sets the member up.
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(squatter)
        .execute(&pool)
        .await
        .unwrap();
    let healed = pool.prepare(&company).await.unwrap();
    assert_eq!(healed.grants, vec![(clash.user_id, LID_OVERGANG)]);
    assert!(healed.problems.is_empty(), "{:?}", healed.problems);
    assert!(pool.setup().await.unwrap().unwrap().complete);
    let audit = count(&pool, "SELECT count(*) FROM access_audit").await;
    assert_eq!(audit, STANDARD_ROLES.len() as i64 + 5);

    // Idempotent: a second run changes nothing.
    let user_roles = count(&pool, "SELECT count(*) FROM user_roles").await;
    let again = pool.prepare(&company).await.unwrap();
    assert_eq!(again, PrepareReport::default());
    assert_eq!(
        count(&pool, "SELECT count(*) FROM access_audit").await,
        audit
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM user_roles").await,
        user_roles
    );

    // A member whose role was taken away does not get it back.
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
        .bind(plain.user_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(pool.prepare(&company).await.unwrap().grants.is_empty());

    // A standard role changed in the database is put back from the code.
    sqlx::raw_sql(
        "BEGIN; SET LOCAL obvia.access_sync = 'on';
         DELETE FROM role_permissions WHERE role_id = (SELECT id FROM roles WHERE key = 'verkoper')
            AND module = 'quotes' AND action = 'post';
         COMMIT;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repaired = pool.prepare(&company).await.unwrap();
    assert_eq!(repaired.roles_changed, 1);
    standard_roles_match_the_code(&pool).await;

    changes_are_refused(&pool).await;

    // Report mode by role: a boekhouder closes VAT returns (decision 26,
    // revising decision 9), an auditor does not.
    let boekhouder = member("member");
    sqlx::query("INSERT INTO users (id, email, status) VALUES ($1, $2, 'active')")
        .bind(boekhouder.user_id)
        .bind(&boekhouder.email)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id)
         SELECT $1, id FROM roles WHERE key = 'boekhouder'",
    )
    .bind(boekhouder.user_id)
    .execute(&pool)
    .await
    .unwrap();
    // The role keys for the screens (R3).
    assert_eq!(
        pool.role_keys(boekhouder.user_id).await.unwrap(),
        vec!["boekhouder".to_string()]
    );
    // Enforcement on the real tables: a boekhouder may update and close a
    // VAT return, an auditor may not close it; a user without any role gets
    // nothing; refusals are written to access_audit.
    struct Everyone;
    #[async_trait::async_trait]
    impl super::repository::MembershipRepository for Everyone {
        async fn is_active_member(
            &self,
            _user: Uuid,
            _tenant: Uuid,
        ) -> crate::common::error::RepositoryResult<bool> {
            Ok(true)
        }
        async fn company_members(
            &self,
            _tenant: Uuid,
        ) -> crate::common::error::RepositoryResult<CompanyMembers> {
            unreachable!("the company is set up")
        }
    }
    let repo: Arc<dyn AccessRepository + Send + Sync> = Arc::new(pool.clone());
    let checker = Checker {
        members: Arc::new(Everyone),
        company: Arc::new(move |_| Ok(repo.clone())),
        self_service_companies: true,
        two_factor: super::check::TwoFactorPolicy::off(),
    };
    let tenant = Uuid::now_v7();
    let close = Permission::Grant(Module::VatReturns, Action::Close);
    assert!(
        check_in(&checker, boekhouder.user_id, tenant, close)
            .await
            .is_ok()
    );
    let auditor = member("member");
    sqlx::query("INSERT INTO users (id, email, status) VALUES ($1, $2, 'active')")
        .bind(auditor.user_id)
        .bind(&auditor.email)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id)
         SELECT $1, id FROM roles WHERE key = 'auditor'",
    )
    .bind(auditor.user_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        check_in(&checker, auditor.user_id, tenant, close).await,
        Err(Refusal::Missing(close))
    );
    assert!(
        check_in(
            &checker,
            boekhouder.user_id,
            tenant,
            Permission::Grant(Module::VatReturns, Action::Update)
        )
        .await
        .is_ok()
    );
    assert!(
        check_in(&checker, owner.user_id, tenant, close)
            .await
            .is_ok()
    );
    let quotes = Permission::Grant(Module::Quotes, Action::View);
    assert_eq!(
        check_in(&checker, Uuid::now_v7(), tenant, quotes).await,
        Err(Refusal::Missing(quotes))
    );
    pool.record_denied(
        auditor.user_id,
        serde_json::json!({"route": "/api/vat_returns/close"}),
    )
    .await
    .unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM access_audit WHERE event = 'denied'"
        )
        .await,
        1
    );
}

#[tokio::test]
#[ignore]
async fn access_on_copies_of_a_company() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let main = PgPool::connect(&var("OBVIA_TEST_MAIN_DATABASE_URL"))
        .await
        .unwrap();
    let company = PgPool::connect(&var("OBVIA_TEST_COMPANY_DATABASE_URL"))
        .await
        .unwrap();
    let tenant_id: Uuid = var("OBVIA_TEST_TENANT_ID").parse().unwrap();
    for name in ["main", "company"] {
        let database: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(if name == "main" { &main } else { &company })
            .await
            .unwrap();
        assert!(
            database.contains("scratch"),
            "{name} is not a scratch copy: {database}"
        );
    }
    let mut migrator = sqlx::migrate!("./migrations/main");
    migrator.set_ignore_missing(true);
    migrator.run(&main).await.unwrap();
    let mut migrator = sqlx::migrate!("./migrations/tenant");
    migrator.set_ignore_missing(true);
    migrator.run(&company).await.unwrap();

    // The real members, plus a member and an accountant added to the copy.
    let owners: Vec<Uuid> = members(&main, tenant_id)
        .await
        .unwrap()
        .into_iter()
        .filter(|m| m.role == "owner")
        .map(|m| m.user_id)
        .collect();
    assert!(!owners.is_empty());
    let mut added = Vec::new();
    for role in ["member", "accountant"] {
        let extra = member(role);
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, 'x', 'active')",
        )
        .bind(extra.user_id)
        .bind(&extra.email)
        .execute(&main)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO user_tenants (user_id, tenant_id, status, role)
             VALUES ($1, $2, 'active', $3)",
        )
        .bind(extra.user_id)
        .bind(tenant_id)
        .bind(role)
        .execute(&main)
        .await
        .unwrap();
        added.push(extra);
    }

    let report = prepare_company(&main, &company, tenant_id).await.unwrap();
    assert_eq!(report.roles_created, STANDARD_ROLES.len());
    assert_eq!(report.grants.len(), owners.len() + 2, "{report:?}");
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    standard_roles_match_the_code(&company).await;
    for owner in &owners {
        holds_everything(&company, *owner).await;
        // R2 reads the membership per request.
        assert!(
            super::repository::MembershipRepository::is_active_member(&main, *owner, tenant_id)
                .await
                .unwrap()
        );
        assert!(
            super::repository::MembershipRepository::user_state(&main, *owner)
                .await
                .unwrap()
                .active
        );
    }
    assert!(
        !super::repository::MembershipRepository::is_active_member(
            &main,
            owners[0],
            Uuid::now_v7()
        )
        .await
        .unwrap()
    );
    assert!(
        super::repository::MembershipRepository::company_exists(&main, tenant_id)
            .await
            .unwrap()
    );
    assert!(
        !super::repository::MembershipRepository::company_exists(&main, Uuid::now_v7())
            .await
            .unwrap()
    );
    assert_eq!(
        super::repository::MembershipRepository::user_state(&main, Uuid::now_v7())
            .await
            .unwrap(),
        super::repository::UserState::default()
    );
    assert!(
        !company
            .granted(added[0].user_id)
            .await
            .unwrap()
            .allows(Permission::Grant(Module::Users, Action::Administer))
    );
    assert!(
        company
            .granted(added[1].user_id)
            .await
            .unwrap()
            .allows(Permission::Grant(Module::VatReturns, Action::Close))
    );

    // Idempotent.
    let audit = count(&company, "SELECT count(*) FROM access_audit").await;
    assert_eq!(
        prepare_company(&main, &company, tenant_id).await.unwrap(),
        PrepareReport::default()
    );
    assert_eq!(
        count(&company, "SELECT count(*) FROM access_audit").await,
        audit
    );

    // R4a on the real company: an owner invites a new address, it
    // registers through the link, is suspended and removed.
    {
        use super::admin;
        let c = admin::Company {
            tenant: tenant_id,
            main: &main,
            db: &company,
        };
        let boekhouder: Uuid = sqlx::query_scalar("SELECT id FROM roles WHERE key = 'boekhouder'")
            .fetch_one(&company)
            .await
            .unwrap();
        let address = format!("invited.{}@example.com", Uuid::now_v7().simple());
        let issued = admin::invite(c, owners[0], &address, &[boekhouder])
            .await
            .unwrap();
        let new_user = admin::accept(
            c,
            &issued.token,
            admin::Joiner::New {
                first_name: "Invited",
                last_name: "Test",
                password_hash: "hash",
            },
        )
        .await
        .unwrap();
        assert_eq!(company.role_keys(new_user).await.unwrap(), ["boekhouder"]);
        assert!(
            admin::list_members(c)
                .await
                .unwrap()
                .iter()
                .any(|m| m.user_id == new_user && m.status == "active")
        );
        admin::suspend_member(c, owners[0], new_user).await.unwrap();
        assert!(
            !super::repository::MembershipRepository::is_active_member(&main, new_user, tenant_id)
                .await
                .unwrap()
        );
        admin::remove_member(c, owners[0], new_user).await.unwrap();
        assert!(company.role_keys(new_user).await.unwrap().is_empty());
        assert!(
            admin::audit_log(&company, Some("member_removed"), Some(new_user), 10, 0)
                .await
                .unwrap()
                .1
                == 1
        );
    }

    // The systeembeheerder flag.
    let email = &added[0].email;
    assert_eq!(
        set_instance_admin(&main, email, true, Some("tester"))
            .await
            .unwrap(),
        FlagOutcome::Changed
    );
    assert_eq!(
        set_instance_admin(&main, email, true, Some("tester"))
            .await
            .unwrap(),
        FlagOutcome::Unchanged
    );
    assert_eq!(
        set_instance_admin(&main, "nobody@example.invalid", true, Some("tester"))
            .await
            .unwrap(),
        FlagOutcome::UnknownUser
    );
    assert_eq!(
        set_instance_admin(&main, email, false, Some("tester"))
            .await
            .unwrap(),
        FlagOutcome::Changed
    );

    // Recovery only when no bedrijfsbeheerder is left.
    assert!(matches!(
        recover(&main, &company, tenant_id, email, Some("tester"))
            .await
            .unwrap(),
        RecoveryOutcome::HasAdmins(_)
    ));
    assert_eq!(
        recover(
            &main,
            &company,
            tenant_id,
            "nobody@example.invalid",
            Some("tester")
        )
        .await
        .unwrap(),
        RecoveryOutcome::NotAMember
    );
    // The owners leave the company (in the copy): their roles stay in the
    // company database, but only active members count.
    sqlx::query(
        "UPDATE user_tenants SET deleted_at = now() WHERE tenant_id = $1 AND role = 'owner'",
    )
    .bind(tenant_id)
    .execute(&main)
    .await
    .unwrap();
    let orphaned = prepare_company(&main, &company, tenant_id).await.unwrap();
    assert_eq!(orphaned.problems.len(), 1, "{:?}", orphaned.problems);
    assert!(orphaned.problems[0].contains("no active member is bedrijfsbeheerder"));
    assert!(!company.setup().await.unwrap().unwrap().complete);
    assert_eq!(
        recover(&main, &company, tenant_id, email, Some("tester"))
            .await
            .unwrap(),
        RecoveryOutcome::Granted
    );
    holds_everything(&company, added[0].user_id).await;
    assert_eq!(
        count(
            &company,
            "SELECT count(*) FROM access_audit
             WHERE event = 'recovery_grant' AND actor_kind = 'cli'
               AND detail ->> 'operator' = 'tester'"
        )
        .await,
        1
    );
    assert!(
        prepare_company(&main, &company, tenant_id)
            .await
            .unwrap()
            .problems
            .is_empty()
    );
    assert!(company.setup().await.unwrap().unwrap().complete);

    // Two addresses that differ only in case: the exact one is needed.
    for email in ["Case@example.com", "case@example.com"] {
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, 'x', 'active')",
        )
        .bind(Uuid::now_v7())
        .bind(email)
        .execute(&main)
        .await
        .unwrap();
    }
    assert!(matches!(
        set_instance_admin(&main, "CASE@example.com", true, Some("tester"))
            .await
            .unwrap(),
        FlagOutcome::Ambiguous(_)
    ));
    assert_eq!(count(&main, "SELECT count(*) FROM instance_audit").await, 3);
    assert!(
        sqlx::query("DELETE FROM instance_audit")
            .execute(&main)
            .await
            .is_err()
    );
}

/// A custom role holding the key of a standard role (possible once R4 lets
/// companies make roles) does not stop the rest: the owner still becomes
/// bedrijfsbeheerder, the member who needed that role is reported.
#[tokio::test]
#[ignore]
async fn access_with_a_taken_key_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        panic!("set OBVIA_TEST_DATABASE_URL to a scratch company database");
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query("INSERT INTO roles (key, name) VALUES ($1, 'Eigen')")
        .bind(LID_OVERGANG)
        .execute(&pool)
        .await
        .unwrap();
    let (owner, plain) = (member("owner"), member("member"));
    let company = CompanyMembers {
        created_by: owner.user_id,
        members: vec![plain.clone(), owner.clone()],
    };
    let report = pool.prepare(&company).await.unwrap();
    assert_eq!(report.roles_created, STANDARD_ROLES.len() - 1);
    assert_eq!(report.grants, vec![(owner.user_id, BEDRIJFSBEHEERDER)]);
    assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
    assert!(report.problems[0].contains("standard role lid_overgang"));
    assert!(report.problems[1].contains(&plain.user_id.to_string()));
    holds_everything(&pool, owner.user_id).await;
    assert!(!pool.setup().await.unwrap().unwrap().complete);
    // The member got no role, not the custom one.
    assert_eq!(
        pool.granted(plain.user_id).await.unwrap(),
        Default::default()
    );
}
