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

//! Members, invitations and custom roles on real databases (step R4a).
//!
//! On a scratch main database and a scratch company database, each with all
//! migrations and nothing else (never real ones); it commits, so recreate
//! them before a rerun:
//!
//!   OBVIA_TEST_MAIN_DATABASE_URL=postgres://.../obvia_scratch_main \
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_company \
//!     cargo test admin_on_databases -- --ignored
//!
//! Addresses are `@example.com` only; no e-mail is sent (the functions
//! return the token; the handler sends it).

use super::admin::{
    self, ACCOUNT_EXISTS, ALREADY_MEMBER, AdminError, Company, ESCALATION, HELD_BY_OTHERS,
    HELD_BY_YOU, Issued, Joiner, KEY_TAKEN, LAST_ADMIN, NewRole, RESERVED_KEY, ROLE_IN_USE,
    RoleChange, SELF_CHANGE, STANDARD_ROLE, WRONG_EMAIL,
};
use super::check::{Checker, Refusal, check_in};
use super::repository::{AccessRepository, prepare_company};
use super::roles::BEDRIJFSBEHEERDER;
use super::{Action, Module, Permission};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

async fn scratch(var: &str) -> PgPool {
    let url = std::env::var(var).unwrap_or_else(|_| panic!("set {var} to a scratch database"));
    let pool = PgPool::connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(name.contains("scratch"), "not a scratch database: {name}");
    pool
}

/// A user of the main database with an `@example.com` address.
async fn user(main: &PgPool, name: &str) -> (Uuid, String) {
    let id = Uuid::now_v7();
    let email = format!("{name}.{}@example.com", id.simple());
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, first_name, status)
         VALUES ($1, $2, 'x', $3, 'active')",
    )
    .bind(id)
    .bind(&email)
    .bind(name)
    .execute(main)
    .await
    .unwrap();
    (id, email)
}

async fn tenant(main: &PgPool, name: &str, created_by: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenants (id, name, is_self_hosted, db_host, db_port, db_name, db_user,
                              db_password, db_max_pool_size, db_ssl_mode, created_by)
         VALUES ($1, $2, false, 'localhost', 5432, 'none', 'none', 'none', 1, 'disable', $3)",
    )
    .bind(id)
    .bind(name)
    .bind(created_by)
    .execute(main)
    .await
    .unwrap();
    id
}

async fn join(main: &PgPool, user: Uuid, tenant: Uuid, role: &str) {
    sqlx::query(
        "INSERT INTO user_tenants (user_id, tenant_id, status, role) VALUES ($1, $2, 'active', $3)",
    )
    .bind(user)
    .bind(tenant)
    .bind(role)
    .execute(main)
    .await
    .unwrap();
}

async fn role_id(db: &PgPool, key: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM roles WHERE key = $1")
        .bind(key)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn keys(db: &PgPool, user: Uuid) -> Vec<String> {
    db.role_keys(user).await.unwrap()
}

fn checker(main: &PgPool, db: &PgPool) -> Checker {
    let repo: Arc<dyn AccessRepository + Send + Sync> = Arc::new(db.clone());
    Checker {
        members: Arc::new(main.clone()),
        company: Arc::new(move |_| Ok(repo.clone())),
        self_service_companies: true,
        two_factor: super::check::TwoFactorPolicy::off(),
    }
}

async fn audit_count(db: &PgPool, event: &str, subject: Option<Uuid>) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM access_audit
         WHERE event = $1 AND ($2::uuid IS NULL OR subject_user_id = $2)",
    )
    .bind(event)
    .bind(subject)
    .fetch_one(db)
    .await
    .unwrap()
}

fn is<T: std::fmt::Debug>(result: Result<T, AdminError>, expected: &str) {
    match result {
        Err(e) => assert_eq!(e.message(), expected, "{e:?}"),
        Ok(v) => panic!("expected {expected}, got {v:?}"),
    }
}

fn invalid<T: std::fmt::Debug>(result: Result<T, AdminError>) {
    assert!(
        matches!(result, Err(AdminError::InvitationInvalid)),
        "{result:?}"
    );
}

/// A new account through the link.
fn new_account(name: &str) -> Joiner<'_> {
    Joiner::New {
        first_name: name,
        last_name: "Test",
        password_hash: "hash",
    }
}

/// Invites a new address and accepts it as a new account, as the
/// registration through the link does.
async fn invite_new(c: Company<'_>, actor: Uuid, name: &str, roles: &[Uuid]) -> Uuid {
    let email = format!("{name}.{}@example.com", Uuid::now_v7().simple());
    let issued = admin::invite(c, actor, &email, roles).await.unwrap();
    assert_eq!(
        admin::invitation_company(c.main, &issued.token)
            .await
            .unwrap(),
        c.tenant
    );
    admin::accept(c, &issued.token, new_account(name))
        .await
        .unwrap()
}

#[tokio::test]
#[ignore]
async fn admin_on_databases() {
    let main = scratch("OBVIA_TEST_MAIN_DATABASE_URL").await;
    let db = scratch("OBVIA_TEST_DATABASE_URL").await;
    let (owner, _) = user(&main, "owner").await;
    let a = tenant(&main, "Bedrijf A", owner).await;
    join(&main, owner, a, "owner").await;
    prepare_company(&main, &db, a).await.unwrap();
    let c = Company {
        tenant: a,
        main: &main,
        db: &db,
    };
    let checker = checker(&main, &db);
    let (admin_role, boekhouder, verkoper) = (
        role_id(&db, BEDRIJFSBEHEERDER).await,
        role_id(&db, "boekhouder").await,
        role_id(&db, "verkoper").await,
    );

    // --- Invitation: a new address registers through the link. --------
    let email = format!("nieuw.{}@example.com", Uuid::now_v7().simple());
    let issued = admin::invite(c, owner, &email, &[boekhouder])
        .await
        .unwrap();
    // The token is stored only as its hash; never in the audit log.
    let plain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM invitations WHERE token_hash = convert_to($1, 'UTF8')
            OR email <> lower(email)",
    )
    .bind(&issued.token)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(plain, 0);
    let listed = admin::list_invitations(c).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].roles[0].key, "boekhouder");
    let preview = admin::preview(c, &issued.token).await.unwrap();
    assert_eq!(
        (preview.company_name.as_str(), preview.email.as_str()),
        ("Bedrijf A", email.as_str())
    );
    // An existing account of another address cannot take it.
    let (stranger, _) = user(&main, "stranger").await;
    is(
        admin::accept(c, &issued.token, Joiner::Existing(stranger)).await,
        WRONG_EMAIL,
    );
    let new_user = admin::accept(c, &issued.token, new_account("Nieuw"))
        .await
        .unwrap();
    let (status, verified): (String, bool) =
        sqlx::query_as("SELECT status, email_verified_at IS NOT NULL FROM users WHERE id = $1")
            .bind(new_user)
            .fetch_one(&main)
            .await
            .unwrap();
    assert_eq!((status.as_str(), verified), ("active", true));
    assert_eq!(keys(&db, new_user).await, ["boekhouder"]);
    assert!(
        check_in(
            &checker,
            new_user,
            a,
            Permission::Grant(Module::JournalEntries, Action::Post)
        )
        .await
        .is_ok()
    );
    assert_eq!(audit_count(&db, "member_joined", Some(new_user)).await, 1);
    assert_eq!(audit_count(&db, "role_granted", Some(new_user)).await, 1);
    // Replay: used once.
    invalid(admin::accept(c, &issued.token, Joiner::Existing(new_user)).await);
    invalid(admin::preview(c, &issued.token).await);

    // Inviting a member again is refused.
    is(
        admin::invite(c, owner, &email.to_uppercase(), &[boekhouder]).await,
        ALREADY_MEMBER,
    );

    // --- No enumeration: an address with an account and one without get
    // the same answer. ------------------------------------------------
    let (existing, existing_email) = user(&main, "existing").await;
    let with_account = admin::invite(c, owner, &existing_email, &[verkoper])
        .await
        .unwrap();
    let without = admin::invite(c, owner, "nobody.x@example.com", &[verkoper])
        .await
        .unwrap();
    for issued in [&with_account, &without] {
        assert_eq!(issued.token.len(), 43);
    }
    // The existing account logs in and accepts; registering is refused.
    is(
        admin::accept(c, &with_account.token, new_account("x")).await,
        ACCOUNT_EXISTS,
    );
    admin::accept(c, &with_account.token, Joiner::Existing(existing))
        .await
        .unwrap();
    assert_eq!(keys(&db, existing).await, ["verkoper"]);

    // --- Expired, revoked, resent. ------------------------------------
    let expired = admin::invite(c, owner, "expired@example.com", &[verkoper])
        .await
        .unwrap();
    sqlx::query("UPDATE invitations SET expires_at = now() - interval '1 minute' WHERE id = $1")
        .bind(expired.id)
        .execute(&main)
        .await
        .unwrap();
    invalid(admin::preview(c, &expired.token).await);
    invalid(admin::accept(c, &expired.token, new_account("late")).await);
    // Resending gives a new link; the old one stops working.
    let resent = admin::resend(c, owner, expired.id).await.unwrap();
    assert_ne!(resent.token, expired.token);
    invalid(admin::preview(c, &expired.token).await);
    assert!(admin::preview(c, &resent.token).await.is_ok());
    admin::revoke(c, owner, expired.id).await.unwrap();
    invalid(admin::preview(c, &resent.token).await);
    assert!(matches!(
        admin::resend(c, owner, expired.id).await,
        Err(AdminError::NotFound(_))
    ));
    // A new invitation for the same address replaces the open one.
    let first = admin::invite(c, owner, "twice@example.com", &[verkoper])
        .await
        .unwrap();
    let second = admin::invite(c, owner, "TWICE@example.com", &[verkoper])
        .await
        .unwrap();
    invalid(admin::preview(c, &first.token).await);
    assert!(admin::preview(c, &second.token).await.is_ok());

    // --- Cross-tenant: an invitation of A is not one of B. -------------
    let (owner_b, _) = user(&main, "owner_b").await;
    let b = tenant(&main, "Bedrijf B", owner_b).await;
    join(&main, owner_b, b, "owner").await;
    let in_b = Company {
        tenant: b,
        main: &main,
        db: &db,
    };
    let (joiner, joiner_email) = user(&main, "joiner").await;
    let to_a = admin::invite(c, owner, &joiner_email, &[verkoper])
        .await
        .unwrap();
    // Accepting it "into B" (B's database opened) is refused.
    invalid(admin::accept(in_b, &to_a.token, Joiner::Existing(joiner)).await);
    // B cannot resend or revoke it.
    for result in [
        admin::resend(in_b, owner_b, to_a.id).await.map(|_| ()),
        admin::revoke(in_b, owner_b, to_a.id).await,
    ] {
        assert!(matches!(result, Err(AdminError::NotFound(_))), "{result:?}");
    }
    assert_eq!(
        admin::invitation_company(&main, &to_a.token).await.unwrap(),
        a
    );
    admin::accept(c, &to_a.token, Joiner::Existing(joiner))
        .await
        .unwrap();
    // Member of A reads nothing of B.
    assert_eq!(
        check_in(&checker, joiner, b, Permission::Member).await,
        Err(Refusal::NotAMember)
    );
    assert!(
        check_in(&checker, joiner, a, Permission::Member)
            .await
            .is_ok()
    );
    let b_members = admin::list_members(in_b).await.unwrap();
    assert!(b_members.iter().all(|m| m.user_id == owner_b));

    // --- Escalation. -----------------------------------------------------
    // A custom role with user administration but no VAT close.
    let beheer = admin::create_role(
        c,
        owner,
        &NewRole {
            name: "Personeelsbeheer".into(),
            permissions: vec![
                "users:view".into(),
                "users:administer".into(),
                "vat_returns:view".into(),
            ],
            ..NewRole::default()
        },
    )
    .await
    .unwrap();
    let manager = invite_new(c, owner, "manager", &[beheer]).await;
    let close = NewRole {
        name: "Afsluiter".into(),
        permissions: vec!["vat_returns:close".into()],
        ..NewRole::default()
    };
    is(admin::create_role(c, manager, &close).await, ESCALATION);
    is(
        admin::create_role(
            c,
            manager,
            &NewRole {
                name: "Kopie".into(),
                copy_from: Some(admin_role),
                ..NewRole::default()
            },
        )
        .await,
        ESCALATION,
    );
    is(
        admin::update_role(
            c,
            manager,
            &RoleChange {
                id: beheer,
                name: "Personeelsbeheer".into(),
                description: String::new(),
                permissions: vec![
                    "users:view".into(),
                    "users:administer".into(),
                    "vat_returns:close".into(),
                ],
            },
        )
        .await,
        ESCALATION,
    );
    // He cannot grant bedrijfsbeheerder, nor a role he does not hold.
    is(
        admin::set_member_roles(c, manager, joiner, &[admin_role]).await,
        ESCALATION,
    );
    is(
        admin::invite(c, manager, "x1@example.com", &[boekhouder]).await,
        ESCALATION,
    );
    // He changes neither his own roles nor the bedrijfsbeheerder.
    is(
        admin::set_member_roles(c, manager, manager, &[beheer, verkoper]).await,
        SELF_CHANGE,
    );
    is(admin::suspend_member(c, manager, owner).await, ESCALATION);
    is(admin::remove_member(c, manager, owner).await, ESCALATION);
    // He may give what he holds himself.
    let small = admin::create_role(
        c,
        manager,
        &NewRole {
            key: Some("alleen_btw_lezen".into()),
            name: "Alleen btw lezen".into(),
            permissions: vec!["vat_returns:view".into()],
            ..NewRole::default()
        },
    )
    .await
    .unwrap();
    admin::invite(c, manager, "x2@example.com", &[small])
        .await
        .unwrap();
    // The bedrijfsbeheerder grants anything, also bedrijfsbeheerder.
    admin::set_member_roles(c, owner, joiner, &[verkoper, admin_role])
        .await
        .unwrap();
    assert_eq!(keys(&db, joiner).await, [BEDRIJFSBEHEERDER, "verkoper"]);
    // Not even he changes his own roles.
    is(
        admin::set_member_roles(c, owner, owner, &[verkoper]).await,
        SELF_CHANGE,
    );
    admin::set_member_roles(c, owner, joiner, &[verkoper])
        .await
        .unwrap();

    // --- Custom roles: standard ones are fixed, keys reserved. -----------
    let change = |id| RoleChange {
        id,
        name: "x".into(),
        description: String::new(),
        permissions: vec![],
    };
    is(
        admin::update_role(c, owner, &change(boekhouder)).await,
        STANDARD_ROLE,
    );
    is(
        admin::delete_role(c, owner, boekhouder).await,
        STANDARD_ROLE,
    );
    is(
        admin::create_role(
            c,
            owner,
            &NewRole {
                key: Some("boekhouder".into()),
                name: "Boekhouder 2".into(),
                ..NewRole::default()
            },
        )
        .await,
        RESERVED_KEY,
    );
    is(
        admin::create_role(
            c,
            owner,
            &NewRole {
                name: "Alleen btw lezen".into(),
                ..NewRole::default()
            },
        )
        .await,
        KEY_TAKEN,
    );
    // A copy of a standard role, then changed.
    let copy = admin::create_role(
        c,
        owner,
        &NewRole {
            name: "Boekhouder plus".into(),
            copy_from: Some(boekhouder),
            permissions: vec!["vat_returns:close".into()],
            ..NewRole::default()
        },
    )
    .await
    .unwrap();
    let roles = admin::list_roles(&db).await.unwrap();
    let copied = roles.iter().find(|r| r.id == copy).unwrap();
    assert!(!copied.standard);
    assert!(
        copied
            .permissions
            .contains(&"vat_returns:close".to_string())
    );
    assert!(
        copied
            .permissions
            .contains(&"journal_entries:post".to_string())
    );
    // Held by a user, or in an open invitation: not deleted.
    is(admin::delete_role(c, manager, small).await, ROLE_IN_USE);
    // Changed by the bedrijfsbeheerder: then the manager no longer holds
    // all of it and cannot change it back.
    admin::update_role(
        c,
        owner,
        &RoleChange {
            id: small,
            name: "Btw lezen en exporteren".into(),
            description: "Lezen en exporteren".into(),
            permissions: vec!["vat_returns:view".into(), "vat_returns:export".into()],
        },
    )
    .await
    .unwrap();
    is(
        admin::update_role(
            c,
            manager,
            &RoleChange {
                id: small,
                name: "Btw lezen".into(),
                description: String::new(),
                permissions: vec!["vat_returns:view".into()],
            },
        )
        .await,
        ESCALATION,
    );
    let changed: serde_json::Value = sqlx::query_scalar(
        "SELECT detail FROM access_audit WHERE event = 'role_changed' AND role_id = $1",
    )
    .bind(small)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(changed["added"], serde_json::json!(["vat_returns:export"]));
    assert_eq!(changed["old"]["name"], "Alleen btw lezen");
    assert_eq!(changed["new"]["name"], "Btw lezen en exporteren");
    admin::set_member_roles(c, owner, joiner, &[copy])
        .await
        .unwrap();
    is(admin::delete_role(c, owner, copy).await, ROLE_IN_USE);
    admin::set_member_roles(c, owner, joiner, &[verkoper])
        .await
        .unwrap();
    admin::delete_role(c, owner, copy).await.unwrap();
    assert_eq!(audit_count(&db, "role_deleted", None).await, 1);

    // Taking a permission out of a role held by a member the user may not
    // change is refused; the bedrijfsbeheerder may.
    let shared = admin::create_role(
        c,
        owner,
        &NewRole {
            name: "Btw lezen gedeeld".into(),
            permissions: vec!["vat_returns:view".into(), "users:view".into()],
            ..NewRole::default()
        },
    )
    .await
    .unwrap();
    admin::set_member_roles(c, owner, existing, &[verkoper, shared])
        .await
        .unwrap();
    let narrower = RoleChange {
        id: shared,
        name: "Btw lezen gedeeld".into(),
        description: String::new(),
        permissions: vec!["vat_returns:view".into()],
    };
    is(
        admin::update_role(c, manager, &narrower).await,
        HELD_BY_OTHERS,
    );
    // Adding is not taking: allowed.
    admin::update_role(
        c,
        manager,
        &RoleChange {
            permissions: vec![
                "vat_returns:view".into(),
                "users:view".into(),
                "users:administer".into(),
            ],
            ..narrower.clone()
        },
    )
    .await
    .unwrap();
    admin::update_role(c, owner, &narrower).await.unwrap();
    // A role the user holds himself: another administrator must narrow it.
    let own = admin::create_role(
        c,
        owner,
        &NewRole {
            name: "Eigen rol".into(),
            permissions: vec!["vat_returns:view".into(), "users:view".into()],
            ..NewRole::default()
        },
    )
    .await
    .unwrap();
    admin::set_member_roles(c, owner, manager, &[beheer, own])
        .await
        .unwrap();
    is(
        admin::update_role(
            c,
            manager,
            &RoleChange {
                id: own,
                name: "Eigen rol".into(),
                description: String::new(),
                permissions: vec!["vat_returns:view".into()],
            },
        )
        .await,
        HELD_BY_YOU,
    );
    admin::set_member_roles(c, owner, manager, &[beheer])
        .await
        .unwrap();

    // --- Suspension and removal take effect at once. --------------------
    admin::suspend_member(c, owner, joiner).await.unwrap();
    assert_eq!(
        check_in(&checker, joiner, a, Permission::Member).await,
        Err(Refusal::NotAMember)
    );
    admin::reactivate_member(c, owner, joiner).await.unwrap();
    assert!(
        check_in(&checker, joiner, a, Permission::Member)
            .await
            .is_ok()
    );
    admin::remove_member(c, owner, joiner).await.unwrap();
    assert_eq!(
        check_in(&checker, joiner, a, Permission::Member).await,
        Err(Refusal::NotAMember)
    );
    assert!(keys(&db, joiner).await.is_empty());
    assert_eq!(audit_count(&db, "member_removed", Some(joiner)).await, 1);
    // The role setup at start gives a removed or re-roled member nothing.
    let report = prepare_company(&main, &db, a).await.unwrap();
    assert!(report.grants.is_empty(), "{report:?}");
    assert!(report.problems.is_empty(), "{report:?}");
    // He can be invited again.
    let again = admin::invite(c, owner, &joiner_email, &[verkoper])
        .await
        .unwrap();
    admin::accept(c, &again.token, Joiner::Existing(joiner))
        .await
        .unwrap();
    assert!(
        check_in(&checker, joiner, a, Permission::Member)
            .await
            .is_ok()
    );

    // --- The last bedrijfsbeheerder. -------------------------------------
    // Two admins, the owner leaves: then each tries to take the other's
    // role at the same moment; the lock lets exactly one through.
    let x = invite_new(c, owner, "admin_x", &[admin_role]).await;
    let y = invite_new(c, owner, "admin_y", &[admin_role]).await;
    admin::remove_member(c, x, owner).await.unwrap();
    let mut guarded = 0;
    for round in 0..6 {
        let (cx, cy) = (c, c);
        let demote = [verkoper];
        let (rx, ry) = match round % 3 {
            0 => tokio::join!(
                admin::set_member_roles(cx, x, y, &demote),
                admin::set_member_roles(cy, y, x, &demote),
            ),
            1 => tokio::join!(
                admin::suspend_member(cx, x, y),
                admin::suspend_member(cy, y, x),
            ),
            _ => tokio::join!(
                admin::set_member_roles(cx, x, y, &demote),
                admin::suspend_member(cy, y, x),
            ),
        };
        let outcomes = [rx.is_ok(), ry.is_ok()];
        assert_eq!(
            outcomes.iter().filter(|ok| **ok).count(),
            1,
            "round {round}: {rx:?} {ry:?}"
        );
        // The loser is refused by the last-admin guard, or, when he lost
        // his own role first, by the escalation rule (read under the lock).
        for result in [rx, ry] {
            if let Err(e) = result {
                assert!(
                    [LAST_ADMIN, ESCALATION].contains(&e.message()),
                    "round {round}: {e:?}"
                );
                guarded += usize::from(e.message() == LAST_ADMIN);
            }
        }
        let admins: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM user_roles ur JOIN roles r ON r.id = ur.role_id
             WHERE r.key = 'bedrijfsbeheerder' AND ur.user_id = ANY($1)",
        )
        .bind([x, y])
        .fetch_one(&db)
        .await
        .unwrap();
        let active: Vec<Uuid> = sqlx::query_scalar(
            "SELECT user_id FROM user_tenants
             WHERE tenant_id = $1 AND user_id = ANY($2) AND status = 'active'",
        )
        .bind(a)
        .bind([x, y])
        .fetch_all(&main)
        .await
        .unwrap();
        assert!(admins >= 1 && !active.is_empty(), "round {round}");
        // Restore both as active admins for the next round.
        let (winner, loser) =
            if keys(&db, x).await.contains(&BEDRIJFSBEHEERDER.to_string()) && active.contains(&x) {
                (x, y)
            } else {
                (y, x)
            };
        if !active.contains(&loser) {
            admin::reactivate_member(c, winner, loser).await.unwrap();
        }
        admin::set_member_roles(c, winner, loser, &[admin_role])
            .await
            .unwrap();
    }
    assert!(guarded >= 2, "the guard refused {guarded} times");
    // Without a race: an admin suspended a moment ago (his request was
    // already past the permission check) cannot take the last one away.
    admin::suspend_member(c, x, y).await.unwrap();
    is(
        admin::set_member_roles(c, y, x, &[verkoper]).await,
        LAST_ADMIN,
    );
    is(admin::suspend_member(c, y, x).await, LAST_ADMIN);
    is(admin::remove_member(c, y, x).await, LAST_ADMIN);
    admin::reactivate_member(c, x, y).await.unwrap();

    // --- The audit log: every change, never a token or an address. -----
    let (entries, total) = admin::audit_log(&db, None, None, 1000, 0).await.unwrap();
    assert_eq!(entries.len() as i64, total);
    let text: String = entries.iter().map(|e| e.detail.to_string()).collect();
    for token in [&issued.token, &with_account.token, &resent.token] {
        assert!(!text.contains(token.as_str()));
    }
    assert!(!text.contains("example.com"));
    for event in [
        "member_invited",
        "member_joined",
        "role_granted",
        "role_revoked",
        "role_created",
        "role_changed",
        "role_deleted",
        "member_blocked",
        "member_unblocked",
        "member_removed",
        "invitation_resent",
        "invitation_revoked",
    ] {
        assert!(entries.iter().any(|e| e.event == event), "no {event} entry");
    }
    assert!(
        entries
            .iter()
            .filter(|e| e.event != "denied" && e.actor_kind == "user")
            .all(|e| e.actor_user_id.is_some())
    );
    let blocked = entries
        .iter()
        .find(|e| e.event == "member_blocked")
        .unwrap();
    assert_eq!(blocked.detail["old"], "active");
    assert_eq!(blocked.detail["new"], "suspended");

    // --- Inviter no longer active: the link is dead, nothing is created. -
    let inviter = invite_new(c, x, "inviter", &[admin_role]).await;
    let orphan = format!("orphan.{}@example.com", Uuid::now_v7().simple());
    let dead = admin::invite(c, inviter, &orphan, &[verkoper])
        .await
        .unwrap();
    admin::suspend_member(c, x, inviter).await.unwrap();
    invalid(admin::preview(c, &dead.token).await);
    invalid(admin::accept(c, &dead.token, new_account("orphan")).await);
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE email = $1")
        .bind(&orphan)
        .fetch_one(&main)
        .await
        .unwrap();
    assert_eq!(accounts, 0, "an orphaned account was created");
    admin::reactivate_member(c, x, inviter).await.unwrap();
    assert!(admin::preview(c, &dead.token).await.is_ok());

    // --- An address registered but never confirmed is taken over. ------
    let (squatter, squatted) = user(&main, "squatter").await;
    sqlx::query("UPDATE users SET status = 'unchecked_email', password_hash = 'old' WHERE id = $1")
        .bind(squatter)
        .execute(&main)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO email_verifications (user_id, valid_until) VALUES ($1, now() + interval '1 day')",
    )
    .bind(squatter)
    .execute(&main)
    .await
    .unwrap();
    let take = admin::invite(c, x, &squatted, &[verkoper]).await.unwrap();
    let taken = admin::accept(c, &take.token, new_account("Rightful"))
        .await
        .unwrap();
    assert_eq!(taken, squatter);
    let (status, hash, first, open_links): (String, String, String, i64) = sqlx::query_as(
        "SELECT status, password_hash, first_name,
                (SELECT count(*) FROM email_verifications
                 WHERE user_id = u.id AND deleted_at IS NULL)
         FROM users u WHERE id = $1",
    )
    .bind(squatter)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), hash.as_str(), first.as_str(), open_links),
        ("active", "hash", "Rightful", 0)
    );
    let joined: serde_json::Value = sqlx::query_scalar(
        "SELECT detail FROM access_audit WHERE event = 'member_joined' AND subject_user_id = $1",
    )
    .bind(squatter)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(joined["account"], "taken_over");
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_event_log
         WHERE user_id = $1 AND event_type = 'password_change' AND metadata->>'via' = 'invitation'",
    )
    .bind(squatter)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(logged, 1);

    // --- Mail limits: per invitation, per recipient. ---------------------
    let often = admin::invite(c, x, "often@example.com", &[verkoper])
        .await
        .unwrap();
    for _ in 0..3 {
        admin::resend(c, x, often.id).await.unwrap();
    }
    assert!(matches!(
        admin::resend(c, x, often.id).await,
        Err(AdminError::TooMany)
    ));
    // One address: after 5 e-mails today (from any company) the next is
    // held back, with the same answer.
    let mut issued = Vec::new();
    for _ in 0..6 {
        issued.push(
            admin::invite(c, x, "popular@example.com", &[verkoper])
                .await
                .unwrap(),
        );
    }
    let delivered: Vec<bool> = issued.iter().map(|i| i.deliver).collect();
    assert_eq!(delivered, [true, true, true, true, true, false]);
    // Held back: the open invitation is kept, with its link, and a held
    // back resend does not change the link either.
    let last_sent = &issued[4];
    assert_eq!(issued[5].id, last_sent.id);
    assert!(issued[5].token.is_empty());
    assert!(admin::preview(c, &last_sent.token).await.is_ok());
    let resent = admin::resend(c, x, last_sent.id).await.unwrap();
    assert!(!resent.deliver && resent.token.is_empty());
    assert!(admin::preview(c, &last_sent.token).await.is_ok());
    // The limit counts per company: another company still reaches the
    // address.
    let elsewhere = admin::invite(in_b, x, "popular@example.com", &[verkoper])
        .await
        .unwrap();
    assert!(elsewhere.deliver);

    // --- Rate limit on invitations. --------------------------------------
    let mut sent: Vec<Issued> = Vec::new();
    let refused = loop {
        let address = format!("burst{}@example.com", sent.len());
        match admin::invite(c, x, &address, &[verkoper]).await {
            Ok(issued) => sent.push(issued),
            Err(e) => break e,
        }
        assert!(sent.len() <= 20, "no limit");
    };
    assert!(matches!(refused, AdminError::TooMany), "{refused:?}");
    assert!(matches!(
        admin::resend(c, x, sent[0].id).await,
        Err(AdminError::TooMany)
    ));

    // --- The access lock: busy while held, and a cancelled waiter leaves
    // nothing held (its connection is closed, never pooled). -----------
    let wait = std::time::Duration::from_millis;
    let holder = admin::lock_within(&db, wait(1000)).await.unwrap();
    let waiter = tokio::spawn({
        let db = db.clone();
        async move { admin::lock_within(&db, wait(30_000)).await.map(|_| ()) }
    });
    tokio::time::sleep(wait(200)).await;
    waiter.abort();
    assert!(waiter.await.unwrap_err().is_cancelled());
    assert!(matches!(
        admin::lock_within(&db, wait(200)).await,
        Err(AdminError::Busy)
    ));
    holder.commit().await.unwrap();
    let again = admin::lock_within(&db, wait(500)).await.unwrap();
    again.commit().await.unwrap();
    tokio::time::sleep(wait(200)).await;
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND granted
           AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(held, 0, "an advisory lock is still held");
}

fn claims_of(
    user: Uuid,
    tenant: Option<Uuid>,
    mfa: bool,
) -> crate::manager::auth::dto::claims::Claims {
    let now = usize::try_from(chrono::Utc::now().timestamp()).unwrap();
    crate::manager::auth::dto::claims::Claims::new(
        user,
        now + 300,
        now,
        now,
        "obvia".into(),
        "obvia-api".into(),
        Uuid::now_v7(),
        "hu-HU".into(),
        chrono_tz::UTC,
        None,
        tenant,
    )
    .with_mfa(mfa)
}

/// R4c on real databases: the requirement recorded at a grant and at the
/// first request, the SQL of the second factor (encrypted secret, codes
/// once, lock), the gate, the command-line reset with its audit.
///
///   OBVIA_TEST_MAIN_DATABASE_URL=... OBVIA_TEST_DATABASE_URL=... \
///     cargo test two_factor_on_databases -- --ignored
#[tokio::test]
#[ignore]
async fn two_factor_on_databases() {
    use super::check::{TwoFactorPolicy, check};
    use super::repository::{ResetOutcome, reset_two_factor, set_instance_admin};
    use crate::manager::two_factor::repository::TwoFactorRepository;
    use crate::manager::two_factor::service::{self, Factor, Passed, TwoFactorError};
    use crate::manager::two_factor::{
        MAX_FAILURES, STEP_SECONDS, TwoFactorKey, base32, code_at_step, new_secret,
    };
    let main = scratch("OBVIA_TEST_MAIN_DATABASE_URL").await;
    let db = scratch("OBVIA_TEST_DATABASE_URL").await;
    let (owner, owner_email) = user(&main, "owner2fa").await;
    let a = tenant(&main, "Bedrijf 2FA", owner).await;
    join(&main, owner, a, "owner").await;
    prepare_company(&main, &db, a).await.unwrap();
    let c = Company {
        tenant: a,
        main: &main,
        db: &db,
    };
    let mut checker = checker(&main, &db);
    checker.two_factor = TwoFactorPolicy::default();
    let required_at = |user: Uuid| {
        let main = main.clone();
        async move {
            sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
                "SELECT mfa_required_at FROM users WHERE id = $1",
            )
            .bind(user)
            .fetch_one(&main)
            .await
            .unwrap()
        }
    };
    let quotes = Permission::Grant(Module::Quotes, Action::View);

    // --- The bedrijfsbeheerder's first request records the requirement
    // and is refused; the setup routes stay open. -----------------------
    assert_eq!(required_at(owner).await, None);
    assert_eq!(
        check(&checker, Some(&claims_of(owner, Some(a), false)), quotes).await,
        Err(Refusal::TwoFactorSetup)
    );
    assert!(required_at(owner).await.is_some());
    assert_eq!(
        check(
            &checker,
            Some(&claims_of(owner, None, false)),
            Permission::SelfService
        )
        .await
        .unwrap_err(),
        Refusal::TwoFactorSetup
    );
    assert!(
        check(
            &checker,
            Some(&claims_of(owner, None, false)),
            Permission::TwoFactorSetup
        )
        .await
        .is_ok()
    );

    // --- A member granted bedrijfsbeheerder: recorded at the grant. -----
    let (member, _) = user(&main, "member2fa").await;
    join(&main, member, a, "member").await;
    // The setup copies the new member into the company database.
    prepare_company(&main, &db, a).await.unwrap();
    let verkoper = role_id(&db, "verkoper").await;
    admin::set_member_roles(c, owner, member, &[verkoper])
        .await
        .unwrap();
    assert_eq!(required_at(member).await, None);
    assert!(
        check(&checker, Some(&claims_of(member, Some(a), false)), quotes)
            .await
            .is_ok()
    );
    let admin_role = role_id(&db, BEDRIJFSBEHEERDER).await;
    admin::set_member_roles(c, owner, member, &[admin_role])
        .await
        .unwrap();
    assert!(required_at(member).await.is_some());
    assert_eq!(
        check(
            &checker,
            Some(&claims_of(member, None, false)),
            Permission::SelfService
        )
        .await
        .unwrap_err(),
        Refusal::TwoFactorSetup
    );

    // --- Setup on the database: the secret only encrypted. --------------
    let config = crate::common::config::tests::test_app_config_builder()
        .build()
        .unwrap();
    let key = TwoFactorKey::from_config(config.auth()).unwrap();
    let repo: &dyn TwoFactorRepository = &main;
    let setup = service::begin_setup(repo, &key, owner).await.unwrap();
    let secret = totp_rs::Secret::try_from_base32(&setup.secret)
        .unwrap()
        .as_ref()
        .to_vec();
    let now = chrono::Utc::now();
    let step = u64::try_from(now.timestamp()).unwrap() / STEP_SECONDS;
    let codes = service::confirm_setup(
        repo,
        &key,
        owner,
        &code_at_step(&secret, step).unwrap(),
        now,
    )
    .await
    .unwrap();
    let (plain, sealed, stored_codes): (Option<String>, Vec<u8>, i64) = sqlx::query_as(
        "SELECT mfa_secret, mfa_secret_enc,
                (SELECT count(*) FROM mfa_recovery_codes WHERE user_id = users.id)
         FROM users WHERE id = $1",
    )
    .bind(owner)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(plain, None);
    assert!(!sealed.windows(secret.len()).any(|w| w == secret.as_slice()));
    assert_eq!(stored_codes, codes.len() as i64);
    let in_plain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM mfa_recovery_codes WHERE code_hash = convert_to($1, 'UTF8')",
    )
    .bind(&codes[0])
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(in_plain, 0);

    // A token from before the setup: log in again; one that passed: in.
    assert_eq!(
        check(&checker, Some(&claims_of(owner, Some(a), false)), quotes).await,
        Err(Refusal::TwoFactorLogin)
    );
    assert!(
        check(
            &checker,
            Some(&claims_of(owner, Some(a), true).with_mfa_epoch(1)),
            quotes
        )
        .await
        .is_ok()
    );
    // Passed at another setup (before it was turned off and on): refused.
    assert_eq!(
        check(&checker, Some(&claims_of(owner, Some(a), true)), quotes).await,
        Err(Refusal::TwoFactorLogin)
    );

    // --- A code once (the confirming step is used), a recovery code once.
    let later = now + chrono::Duration::seconds(30);
    let next = code_at_step(&secret, step + 1).unwrap();
    assert!(matches!(
        service::verify(
            repo,
            &key,
            owner,
            Factor::Code(&code_at_step(&secret, step).unwrap()),
            later
        )
        .await,
        Err(TwoFactorError::Invalid)
    ));
    assert_eq!(
        service::verify(repo, &key, owner, Factor::Code(&next), later)
            .await
            .unwrap(),
        Passed::Code
    );
    assert!(matches!(
        service::verify(repo, &key, owner, Factor::Code(&next), later).await,
        Err(TwoFactorError::Invalid)
    ));
    assert!(matches!(
        service::verify(repo, &key, owner, Factor::Recovery(&codes[1]), later).await,
        Ok(Passed::Recovery { left: 9 })
    ));
    assert!(matches!(
        service::verify(repo, &key, owner, Factor::Recovery(&codes[1]), later).await,
        Err(TwoFactorError::Invalid)
    ));
    // Disabling is refused: he is bedrijfsbeheerder.
    // (The handler computes `required`; here the service rule.)
    assert!(matches!(
        service::disable(repo, &key, owner, "000000", true, later).await,
        Err(TwoFactorError::StillRequired)
    ));

    // --- Brute force: locked after five wrong codes, on the database. ----
    // A success resets the count of wrong entries.
    assert!(
        service::verify(repo, &key, owner, Factor::Recovery(&codes[2]), later)
            .await
            .is_ok()
    );
    for _ in 1..MAX_FAILURES {
        assert!(matches!(
            service::verify(repo, &key, owner, Factor::Code("000000"), later).await,
            Err(TwoFactorError::Invalid)
        ));
    }
    assert!(matches!(
        service::verify(repo, &key, owner, Factor::Code("000000"), later).await,
        Err(TwoFactorError::LockedNow)
    ));
    let much_later = later + chrono::Duration::seconds(60);
    assert!(matches!(
        service::verify(
            repo,
            &key,
            owner,
            Factor::Code(&code_at_step(&secret, step + 3).unwrap()),
            much_later
        )
        .await,
        Err(TwoFactorError::Locked(_))
    ));

    // --- The command-line reset: off, codes and sessions gone, audited
    // with the operator; the token that passed stops at once. ------------
    sqlx::query(
        "INSERT INTO refresh_tokens (user_id, family_id, jti, iat, exp)
         VALUES ($1, $2, $3, now(), now() + interval '1 hour')",
    )
    .bind(owner)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&main)
    .await
    .unwrap();
    assert_eq!(
        reset_two_factor(&main, &owner_email.to_uppercase(), Some("tester"))
            .await
            .unwrap(),
        ResetOutcome::Reset
    );
    let (on, sealed, codes_left, open_sessions): (bool, Option<Vec<u8>>, i64, i64) =
        sqlx::query_as(
            "SELECT is_mfa_enabled, mfa_secret_enc,
                    (SELECT count(*) FROM mfa_recovery_codes WHERE user_id = users.id),
                    (SELECT count(*) FROM refresh_tokens
                     WHERE user_id = users.id AND revoked_at IS NULL)
             FROM users WHERE id = $1",
        )
        .bind(owner)
        .fetch_one(&main)
        .await
        .unwrap();
    assert_eq!((on, sealed, codes_left, open_sessions), (false, None, 0, 0));
    let operator: serde_json::Value = sqlx::query_scalar(
        "SELECT detail FROM instance_audit
         WHERE event = 'two_factor_reset' AND subject_user_id = $1 AND actor_kind = 'cli'",
    )
    .bind(owner)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(operator["operator"], "tester");
    let epoch_of = |user: Uuid| {
        let main = main.clone();
        async move {
            sqlx::query_scalar::<_, i32>("SELECT mfa_epoch FROM users WHERE id = $1")
                .bind(user)
                .fetch_one(&main)
                .await
                .unwrap()
        }
    };
    assert_eq!(epoch_of(owner).await, 2, "on, then reset");
    // The reset ends the sessions: a token issued before it is refused on
    // the routes outside a company too (docs/security.md, "Sessions").
    let revoked: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT sessions_revoked_at FROM users WHERE id = $1")
            .bind(owner)
            .fetch_one(&main)
            .await
            .unwrap();
    assert!(revoked.is_some());
    let old_token = crate::manager::auth::dto::claims::Claims::new(
        owner,
        (revoked.unwrap().timestamp() + 300) as usize,
        (revoked.unwrap().timestamp() - 10) as usize,
        (revoked.unwrap().timestamp() - 10) as usize,
        "obvia".into(),
        "obvia-api".into(),
        // The token id carries the issue time (a UUIDv7), ten seconds
        // before the reset.
        Uuid::new_v7(uuid::Timestamp::from_unix(
            uuid::NoContext,
            (revoked.unwrap().timestamp() - 10) as u64,
            0,
        )),
        "hu".into(),
        chrono_tz::Europe::Brussels,
        None,
        Some(a),
    );
    assert_eq!(
        check(&checker, Some(&old_token), Permission::SelfService).await,
        Err(Refusal::NotLoggedIn)
    );
    assert_eq!(
        check(
            &checker,
            Some(&claims_of(owner, Some(a), true).with_mfa_epoch(1)),
            quotes
        )
        .await,
        Err(Refusal::TwoFactorSetup)
    );
    assert_eq!(
        reset_two_factor(&main, "nobody@example.com", None)
            .await
            .unwrap(),
        ResetOutcome::UnknownUser
    );

    // --- An upstream plain secret works once and is then encrypted. -----
    let (old, _) = user(&main, "upstream2fa").await;
    let old_secret = new_secret();
    sqlx::query("UPDATE users SET is_mfa_enabled = true, mfa_secret = $2 WHERE id = $1")
        .bind(old)
        .bind(base32(&old_secret))
        .execute(&main)
        .await
        .unwrap();
    assert!(
        service::verify(
            repo,
            &key,
            old,
            Factor::Code(&code_at_step(&old_secret, step).unwrap()),
            now
        )
        .await
        .is_ok()
    );
    let (plain, sealed): (Option<String>, Option<Vec<u8>>) =
        sqlx::query_as("SELECT mfa_secret, mfa_secret_enc FROM users WHERE id = $1")
            .bind(old)
            .fetch_one(&main)
            .await
            .unwrap();
    assert_eq!(plain, None);
    assert_eq!(key.open(old, &sealed.unwrap()), Some(old_secret));

    // --- Confirm turns on only the secret it checked (a setup started
    // again meanwhile is not turned on); off raises the counter. --------
    let (second, _) = user(&main, "second2fa").await;
    service::begin_setup(repo, &key, second).await.unwrap();
    let checked: Vec<u8> =
        sqlx::query_scalar("SELECT mfa_pending_secret_enc FROM users WHERE id = $1")
            .bind(second)
            .fetch_one(&main)
            .await
            .unwrap();
    let again = service::begin_setup(repo, &key, second).await.unwrap();
    assert!(!repo.enable(second, 1, Vec::new(), checked).await.unwrap());
    assert!(!repo.row(second).await.unwrap().unwrap().is_on());
    let again = totp_rs::Secret::try_from_base32(&again.secret)
        .unwrap()
        .as_ref()
        .to_vec();
    service::confirm_setup(
        repo,
        &key,
        second,
        &code_at_step(&again, step).unwrap(),
        now,
    )
    .await
    .unwrap();
    assert_eq!(epoch_of(second).await, 1);
    repo.disable(second).await.unwrap();
    assert_eq!(epoch_of(second).await, 2);

    // `is_mfa_enabled` without a secret: not on, can be set up.
    sqlx::query("UPDATE users SET is_mfa_enabled = true WHERE id = $1")
        .bind(second)
        .execute(&main)
        .await
        .unwrap();
    assert!(!repo.row(second).await.unwrap().unwrap().is_on());
    let third = service::begin_setup(repo, &key, second).await.unwrap();
    let third = totp_rs::Secret::try_from_base32(&third.secret)
        .unwrap()
        .as_ref()
        .to_vec();
    service::confirm_setup(
        repo,
        &key,
        second,
        &code_at_step(&third, step).unwrap(),
        now,
    )
    .await
    .unwrap();
    assert!(repo.row(second).await.unwrap().unwrap().is_on());

    // --- 50 wrong codes at once: at most five checked, one lock. ---------
    crate::manager::two_factor::tests::fifty_at_once(&main, &key, second).await;
    let locked: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT mfa_locked_until FROM users WHERE id = $1")
            .bind(second)
            .fetch_one(&main)
            .await
            .unwrap();
    assert!(locked.is_some_and(|until| until > chrono::Utc::now()));

    // --- A password reset ends the sessions and raises the counter. -----
    sqlx::query(
        "INSERT INTO refresh_tokens (user_id, family_id, jti, iat, exp)
         VALUES ($1, $2, $3, now(), now() + interval '1 hour')",
    )
    .bind(second)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&main)
    .await
    .unwrap();
    let before = epoch_of(second).await;
    crate::manager::auth::repository::AuthRepository::end_sessions(&main, second)
        .await
        .unwrap();
    assert_eq!(epoch_of(second).await, before + 1);
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM refresh_tokens WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(second)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(open, 0);

    // --- A new systeembeheerder: recorded at the grant. -----------------
    let (sys, sys_email) = user(&main, "sys2fa").await;
    set_instance_admin(&main, &sys_email, true, Some("tester"))
        .await
        .unwrap();
    assert!(required_at(sys).await.is_some());
    assert_eq!(
        check(
            &checker,
            Some(&claims_of(sys, None, false)),
            Permission::Instance
        )
        .await
        .unwrap_err(),
        Refusal::TwoFactorSetup
    );
}
