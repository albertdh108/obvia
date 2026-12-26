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

//! Backlog 21: `obvia_cli secrets rotate` reseals what the crates seal in
//! the company databases (the webhook secrets of `obvia-integrations`, the
//! Odoo API keys of `obvia-migration`), not only the company passwords of
//! the main database.

use obvia::common::secrets::{
    PreviousSecretsKey, SealedCounts, SecretBox, SecretsConfig, companies_sealed,
    company_sealed_counts, new_key, reseal_company, sealed_columns,
};
use sqlx::PgPool;
use uuid::Uuid;

fn config(key: &str, id: &str, previous: Vec<(&str, &str)>) -> SecretsConfig {
    SecretsConfig {
        key: Some(key.to_string()),
        key_id: Some(id.to_string()),
        previous: previous
            .into_iter()
            .map(|(id, key)| PreviousSecretsKey {
                key_id: id.into(),
                key: key.into(),
            })
            .collect(),
    }
}

#[test]
fn the_crates_register_their_sealed_columns() {
    crate::register_hooks();
    let columns = sealed_columns();
    assert!(columns.contains(&obvia_integrations::SEALED));
    assert!(columns.contains(&obvia_migration::SEALED));
    // Registering again changes nothing.
    crate::register_hooks();
    assert_eq!(sealed_columns().len(), columns.len());
}

/// `postgres://user:password@host:port/database`, as the test scripts
/// give it.
fn parts(url: &str) -> (String, String, String, i32, String) {
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
        .unwrap();
    let (login, rest) = rest.rsplit_once('@').unwrap();
    let (user, password) = login.split_once(':').unwrap();
    let (address, database) = rest.split_once('/').unwrap();
    let (host, port) = address.rsplit_once(':').unwrap_or((address, "5432"));
    (
        user.into(),
        password.into(),
        host.into(),
        port.parse().unwrap(),
        database.split('?').next().unwrap().into(),
    )
}

/// On scratch databases (backend/testing/db_tests.sh): a webhook secret
/// and an Odoo key sealed with the earlier key and a plain webhook secret
/// are sealed with the current key, in the company found through the main
/// database; then the current key alone opens them, and a second run
/// changes nothing.
#[tokio::test]
#[ignore]
async fn rotate_reseals_webhook_secrets_and_odoo_keys() {
    let (Ok(url), Ok(main_url)) = (
        std::env::var("OBVIA_TEST_DATABASE_URL"),
        std::env::var("OBVIA_TEST_MAIN_DATABASE_URL"),
    ) else {
        return;
    };
    crate::register_hooks();
    let pool = PgPool::connect(&url).await.unwrap();
    let main = PgPool::connect(&main_url).await.unwrap();
    let (k1, k2) = (new_key(), new_key());
    let old = SecretBox::from_config(&config(&k1, "s1", vec![])).unwrap();
    let rotated = SecretBox::from_config(&config(&k2, "s2", vec![("s1", &k1)])).unwrap();
    let only_new = SecretBox::from_config(&config(&k2, "s2", vec![])).unwrap();

    let (admin, robot) = (Uuid::now_v7(), Uuid::now_v7());
    for (id, kind) in [(admin, "person"), (robot, "integration")] {
        sqlx::query("INSERT INTO users (id, email, kind) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(format!("{}@example.com", id.simple()))
            .bind(kind)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO integrations (id, name, created_by_id) VALUES ($1, 'Shop', $2)")
        .bind(robot)
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    let (hook_old, hook_plain, odoo) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for (id, secret) in [
        (hook_old, old.seal(hook_old, "whsec_old")),
        (hook_plain, "whsec_plain".to_string()),
    ] {
        sqlx::query(
            "INSERT INTO webhook_subscriptions (id, integration_id, name, url, events, secret,
                 created_by_id)
             VALUES ($1, $2, 'Hook', 'https://example.com/hook', '{contact.created}', $3, $4)",
        )
        .bind(id)
        .bind(robot)
        .bind(secret)
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO import_odoo_connections (id, name, url, database, login, api_key_secret,
             created_by_id)
         VALUES ($1, 'Odoo', 'https://odoo.example.com', 'odoo', 'admin', $2, $3)",
    )
    .bind(odoo)
    .bind(old.seal(odoo, "odoo-api-key"))
    .bind(admin)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        company_sealed_counts(&pool, &rotated).await.unwrap(),
        SealedCounts {
            plain: 1,
            current: 0,
            earlier: 2
        }
    );
    assert!(reseal_company(&pool, &SecretBox::default()).await.is_err());

    // The company in the main database, with its password in plain text
    // (no key is installed in the tests), as `secrets rotate` finds it.
    let (user, password, host, port, database) = parts(&url);
    let owner = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, 'x', 'active')",
    )
    .bind(owner)
    .bind(format!("{}@example.com", owner.simple()))
    .execute(&main)
    .await
    .unwrap();
    let tenant = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenants (id, name, is_self_hosted, db_host, db_port, db_name, db_user,
             db_password, db_max_pool_size, db_ssl_mode, created_by)
         VALUES ($1, 'Rotation', true, $2, $3, $4, $5, $6, 2, 'disable', $7)",
    )
    .bind(tenant)
    .bind(host)
    .bind(port)
    .bind(database)
    .bind(user)
    .bind(password)
    .bind(owner)
    .execute(&main)
    .await
    .unwrap();

    let report = companies_sealed(&main, &rotated, true).await.unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.changed, vec![(tenant, 3)]);
    assert_eq!(
        report.counts,
        SealedCounts {
            plain: 0,
            current: 3,
            earlier: 0
        }
    );
    for (table, column, id, want) in [
        ("webhook_subscriptions", "secret", hook_old, "whsec_old"),
        ("webhook_subscriptions", "secret", hook_plain, "whsec_plain"),
        (
            "import_odoo_connections",
            "api_key_secret",
            odoo,
            "odoo-api-key",
        ),
    ] {
        let stored: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT {column} FROM {table} WHERE id = $1"
        )))
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(stored.starts_with("enc:v1:s2:"), "{table}");
        // The earlier key can go: the current key alone opens it.
        assert_eq!(only_new.open(id, &stored).unwrap(), want);
    }
    let again = companies_sealed(&main, &rotated, true).await.unwrap();
    assert!(again.changed.is_empty() && again.failed.is_empty());
}
