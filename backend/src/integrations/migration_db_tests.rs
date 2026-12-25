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

//! The migrations of the integration API go back down after use
//! (`backend/testing/db_tests.sh`): an integration that made a contact,
//! with a key, a webhook, an event, audit entries and an export.

use sqlx::PgPool;
use uuid::Uuid;

const ADMIN: Uuid = Uuid::from_u128(0xad);
const SHOP: Uuid = Uuid::from_u128(0x5a);
const IDLE: Uuid = Uuid::from_u128(0x5b);

#[tokio::test]
#[ignore]
async fn the_integration_migrations_go_down_after_use() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO users (id, email) VALUES ('{ADMIN}', 'admin@example.com');
         INSERT INTO users (id, email, kind) VALUES
             ('{SHOP}', 'shop@integrations.invalid', 'integration'),
             ('{IDLE}', 'idle@integrations.invalid', 'integration');
         INSERT INTO integrations (id, name, created_by_id) VALUES
             ('{SHOP}', 'Shop', '{ADMIN}'), ('{IDLE}', 'Idle', '{ADMIN}');
         INSERT INTO roles (key, name) VALUES ('test_role', 'Test');
         INSERT INTO user_roles (user_id, role_id)
         SELECT u, id FROM roles, unnest(ARRAY['{SHOP}'::uuid, '{IDLE}'::uuid]) u WHERE key = 'test_role';
         INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, created_by_id)
         VALUES ('{SHOP}', 'main', 'abcdef012345', decode(repeat('ab', 32), 'hex'), '{{contacts:view}}', '{ADMIN}');
         INSERT INTO webhook_subscriptions (integration_id, name, url, events, secret, created_by_id)
         VALUES ('{SHOP}', 'hook', 'https://example.com/h', '{{contact.created}}', 'sealed', '{ADMIN}');
         INSERT INTO customers (id, name, status, customer_type, is_customer, created_by_id)
         VALUES (uuidv7(), 'Made by the shop', 'active', 'legal', true, '{SHOP}');
         INSERT INTO access_audit (actor_user_id, actor_kind, event, detail) VALUES
             ('{SHOP}', 'integration', 'denied', '{{}}'),
             ('{ADMIN}', 'user', 'api_key_created', '{{}}'),
             ('{ADMIN}', 'user', 'role_created', '{{}}');
         INSERT INTO data_exports (requested_by_id) VALUES ('{ADMIN}');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM outbox_events")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );

    // Down to the last migration before the integration API.
    let migrator = sqlx::migrate!("./migrations/tenant");
    migrator.undo(&pool, 20261228085959).await.unwrap();

    let column: Option<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
         WHERE table_name = 'users' AND column_name = 'kind'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert_eq!(column, None);
    // The integration that made a contact stays as a user row without
    // roles; the other is gone. The audit entry of the integration stays,
    // as the system's; the entries of the new events are gone.
    let users: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE id IN ($1, $2)")
        .bind(SHOP)
        .bind(IDLE)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(users, vec![SHOP]);
    let roles: i64 = sqlx::query_scalar("SELECT count(*) FROM user_roles WHERE user_id = $1")
        .bind(SHOP)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(roles, 0);
    let audit: Vec<(String, String)> =
        sqlx::query_as("SELECT actor_kind::text, event::text FROM access_audit ORDER BY at, id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        audit,
        vec![
            ("system".to_string(), "denied".to_string()),
            ("user".to_string(), "role_created".to_string()),
        ]
    );

    // And up again.
    migrator.run(&pool).await.unwrap();
}
