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

//! Integrations and API keys on a real company database (the tenant
//! migrations, `backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test -p obvia-integrations db_tests -- --ignored

use crate::repository::{self as repo, Fail, IntegrationInput, KeyInput};
use chrono::{Duration, Utc};
use obvia::access::repository::{AccessRepository, CompanyMembers};
use obvia::access::roles::Granted;
use obvia::integrations::keys::{self, Rejected};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

pub(crate) const ADMIN: Uuid = Uuid::from_u128(0xad);

pub(crate) async fn pool() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    obvia::modules::register_built(&[obvia::integrations::MODULE_ID]);
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, email) VALUES ($1, 'admin@example.com') ON CONFLICT DO NOTHING",
    )
    .bind(ADMIN)
    .execute(&pool)
    .await
    .unwrap();
    // The standard roles, as the server writes them at start.
    pool.prepare(&CompanyMembers {
        created_by: ADMIN,
        members: Vec::new(),
    })
    .await
    .unwrap();
    Some(pool)
}

pub(crate) async fn role_id(pool: &PgPool, key: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM roles WHERE key = $1")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub(crate) async fn integration(pool: &PgPool, name: &str, roles: &[&str]) -> Uuid {
    let mut ids = Vec::new();
    for key in roles {
        ids.push(role_id(pool, key).await);
    }
    let mut tx = pool.begin().await.unwrap();
    let id = repo::create(
        &mut tx,
        ADMIN,
        &Granted::everything(),
        &IntegrationInput {
            id: None,
            name: name.into(),
            description: String::new(),
            active: None,
            role_ids: ids,
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    id
}

pub(crate) async fn key(pool: &PgPool, integration: Uuid, scopes: &[&str]) -> repo::CreatedKey {
    let mut tx = pool.begin().await.unwrap();
    let created = repo::create_key(
        &mut tx,
        Uuid::now_v7(),
        ADMIN,
        &Granted::everything(),
        &key_input(integration, scopes),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    created
}

fn key_input(integration: Uuid, scopes: &[&str]) -> KeyInput {
    KeyInput {
        integration_id: integration,
        name: "main".into(),
        scopes: scopes.iter().map(|s| s.to_string()).collect(),
        expires_at: None,
        ip_allowlist: Vec::new(),
    }
}

async fn try_key(pool: &PgPool, input: KeyInput) -> Result<repo::CreatedKey, Fail> {
    let mut tx = pool.begin().await.unwrap();
    repo::create_key(
        &mut tx,
        Uuid::now_v7(),
        ADMIN,
        &Granted::everything(),
        &input,
    )
    .await
}

async fn verify(pool: &PgPool, token: &str, ip: &str) -> Result<(), Rejected> {
    let (_, prefix, secret) = keys::parse(token).unwrap();
    let row = keys::lookup(pool, prefix)
        .await
        .unwrap()
        .ok_or(Rejected::Unknown)?;
    keys::verify(&row, secret, ip.parse::<IpAddr>().unwrap(), Utc::now())
}

fn invalid(result: Result<impl std::fmt::Debug, Fail>) -> &'static str {
    match result {
        Err(Fail::Invalid(message, _)) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

#[tokio::test]
#[ignore]
async fn integrations_get_roles_but_never_the_bedrijfsbeheerder() {
    let Some(pool) = pool().await else { return };
    let id = integration(&pool, "Webshop", &["verkoper"]).await;
    let kind: String = sqlx::query_scalar("SELECT kind FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kind, "integration");
    let (granted, complete) = pool.check(id).await.unwrap();
    assert_eq!(complete, Some(true));
    assert!(
        granted
            .pairs
            .contains(&("contacts".into(), "create".into()))
    );
    let admin = role_id(&pool, "bedrijfsbeheerder").await;
    let mut tx = pool.begin().await.unwrap();
    let refused = repo::create(
        &mut tx,
        ADMIN,
        &Granted::everything(),
        &IntegrationInput {
            id: None,
            name: "Boss".into(),
            description: String::new(),
            active: None,
            role_ids: vec![admin],
        },
    )
    .await;
    assert_eq!(invalid(refused), repo::ROLE_NOT_FOR_INTEGRATIONS);
    drop(tx);
    // An actor grants only what he holds himself.
    let verkoper = role_id(&pool, "verkoper").await;
    let mut tx = pool.begin().await.unwrap();
    let narrow = Granted {
        all: false,
        pairs: [("contacts".to_string(), "view".to_string())]
            .into_iter()
            .collect(),
    };
    let refused = repo::create(
        &mut tx,
        ADMIN,
        &narrow,
        &IntegrationInput {
            id: None,
            name: "Shop 2".into(),
            description: String::new(),
            active: None,
            role_ids: vec![verkoper],
        },
    )
    .await;
    assert!(matches!(refused, Err(Fail::NotHeld(_))), "{refused:?}");
    drop(tx);
    // The name is unique, whatever its case.
    let mut tx = pool.begin().await.unwrap();
    let refused = repo::create(
        &mut tx,
        ADMIN,
        &Granted::everything(),
        &IntegrationInput {
            id: None,
            name: "WEBSHOP".into(),
            description: String::new(),
            active: None,
            role_ids: vec![verkoper],
        },
    )
    .await;
    assert!(matches!(refused, Err(Fail::Conflict(_))), "{refused:?}");
    drop(tx);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM access_audit WHERE event = 'integration_created' AND subject_user_id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

#[tokio::test]
#[ignore]
async fn keys_are_scoped_hashed_and_revoked_for_good() {
    let Some(pool) = pool().await else { return };
    let id = integration(&pool, "Webshop", &["verkoper"]).await;
    // Scopes: from the catalogue, never what keys may not hold, and within
    // the integration's roles.
    assert_eq!(
        invalid(try_key(&pool, key_input(id, &["users:view"])).await),
        repo::SCOPE_INVALID
    );
    assert_eq!(
        invalid(try_key(&pool, key_input(id, &["company:administer"])).await),
        repo::SCOPE_INVALID
    );
    assert_eq!(
        invalid(try_key(&pool, key_input(id, &["vat_returns:close"])).await),
        repo::SCOPE_NOT_IN_ROLES
    );
    assert_eq!(
        invalid(try_key(&pool, key_input(id, &[])).await),
        repo::SCOPE_REQUIRED
    );
    let mut past = key_input(id, &["contacts:view"]);
    past.expires_at = Some(Utc::now() - Duration::hours(1));
    assert_eq!(invalid(try_key(&pool, past).await), repo::EXPIRY_IN_PAST);
    let mut wrong_ip = key_input(id, &["contacts:view"]);
    wrong_ip.ip_allowlist = vec!["not an address".into()];
    assert_eq!(invalid(try_key(&pool, wrong_ip).await), repo::IP_INVALID);

    let created = key(&pool, id, &["contacts:view", "contacts:create"]).await;
    let stored: Vec<u8> = sqlx::query_scalar("SELECT secret_hash FROM api_keys WHERE id = $1")
        .bind(created.key.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (_, _, secret) = keys::parse(&created.token).unwrap();
    assert_eq!(stored, keys::hash(secret));
    assert!(!created.key.shown.contains(secret));
    assert_eq!(verify(&pool, &created.token, "203.0.113.1").await, Ok(()));
    let row = keys::lookup(&pool, keys::parse(&created.token).unwrap().1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(keys::grant(&row).scopes.len(), 2);

    // A key never changes and is never deleted.
    for sql in [
        "UPDATE api_keys SET scopes = '{users:administer}' WHERE id = $1",
        "UPDATE api_keys SET expires_at = now() + interval '10 years' WHERE id = $1",
        "DELETE FROM api_keys WHERE id = $1",
    ] {
        let refused = sqlx::query(sql).bind(created.key.id).execute(&pool).await;
        assert!(refused.is_err(), "{sql}");
    }

    // Revoked: refused at once, and for good.
    let mut tx = pool.begin().await.unwrap();
    repo::revoke_key(&mut tx, ADMIN, created.key.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        verify(&pool, &created.token, "203.0.113.1").await,
        Err(Rejected::Revoked)
    );
    let refused = sqlx::query("UPDATE api_keys SET revoked_at = NULL WHERE id = $1")
        .bind(created.key.id)
        .execute(&pool)
        .await;
    assert!(refused.is_err());
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT event FROM access_audit WHERE subject_user_id = $1 ORDER BY at, id",
    )
    .bind(id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        ["integration_created", "api_key_created", "api_key_revoked"]
    );
}

#[tokio::test]
#[ignore]
async fn expired_keys_foreign_addresses_inactive_integrations_and_modules_are_refused() {
    let Some(pool) = pool().await else { return };
    let id = integration(&pool, "Webshop", &["verkoper"]).await;
    // Expiry and allowlist.
    let mut input = key_input(id, &["contacts:view"]);
    input.expires_at = Some(Utc::now() + Duration::hours(1));
    input.ip_allowlist = vec!["198.51.100.0/24".into(), "2001:db8::/32".into()];
    let mut tx = pool.begin().await.unwrap();
    let limited = repo::create_key(
        &mut tx,
        Uuid::now_v7(),
        ADMIN,
        &Granted::everything(),
        &input,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(verify(&pool, &limited.token, "198.51.100.20").await, Ok(()));
    assert_eq!(verify(&pool, &limited.token, "2001:db8::1").await, Ok(()));
    assert_eq!(
        verify(&pool, &limited.token, "203.0.113.1").await,
        Err(Rejected::AddressNotAllowed)
    );
    let new = keys::generate(Uuid::now_v7());
    sqlx::query(
        "INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, expires_at,
                               created_by_id)
         VALUES ($1, 'old', $2, $3, '{contacts:view}', now() - interval '1 minute', $4)",
    )
    .bind(id)
    .bind(&new.prefix)
    .bind(&new.hash)
    .bind(ADMIN)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        verify(&pool, &new.token, "198.51.100.20").await,
        Err(Rejected::Expired)
    );
    // The module off: every key of the company is refused.
    let open = key(&pool, id, &["contacts:view"]).await;
    sqlx::query("UPDATE company_modules SET active = false WHERE module = 'integrations'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        verify(&pool, &open.token, "203.0.113.1").await,
        Err(Rejected::ModuleInactive)
    );
    sqlx::query("UPDATE company_modules SET active = true WHERE module = 'integrations'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(verify(&pool, &open.token, "203.0.113.1").await, Ok(()));
    // The integration switched off: its keys are refused.
    let verkoper = role_id(&pool, "verkoper").await;
    let mut tx = pool.begin().await.unwrap();
    repo::update(
        &mut tx,
        ADMIN,
        &Granted::everything(),
        &IntegrationInput {
            id: Some(id),
            name: "Webshop".into(),
            description: "paused".into(),
            active: Some(false),
            role_ids: vec![verkoper],
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        verify(&pool, &open.token, "203.0.113.1").await,
        Err(Rejected::IntegrationInactive)
    );
    // A refusal of the integration is audited as the integration.
    pool.record_denied(id, serde_json::json!({"route": "/api/members/list"}))
        .await
        .unwrap();
    let kind: String = sqlx::query_scalar(
        "SELECT actor_kind FROM access_audit WHERE event = 'denied' AND actor_user_id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kind, "integration");
}
