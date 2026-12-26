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

//! The tables of the approvals on a company database
//! (`backend/testing/db_tests.sh`): what was asked cannot change, a
//! request is never deleted and moves only forward, only a person decides,
//! revoking the key cancels its waiting requests (with an audit entry and
//! the event), and the migration goes back down after use without
//! deleting an audit entry.

use sqlx::PgPool;
use uuid::Uuid;

const ADMIN: Uuid = Uuid::from_u128(0xad);
const SHOP: Uuid = Uuid::from_u128(0x5a);

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn fails(pool: &PgPool, sql: &str) -> bool {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .is_err()
}

#[tokio::test]
#[ignore]
async fn approval_requests_are_guarded_and_the_migration_goes_down_after_use() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    let migrator = sqlx::migrate!("../../migrations/tenant");
    let allows_approval_events = |pool: PgPool| async move {
        count(
            &pool,
            "SELECT count(*) FROM pg_constraint WHERE conname = 'access_audit_event_check'
               AND pg_get_constraintdef(oid) LIKE '%approval_requested%'",
        )
        .await
            == 1
    };
    // Unused: down gives the check of before, up the new one.
    migrator.undo(&pool, 20270103000000).await.unwrap();
    assert!(!allows_approval_events(pool.clone()).await);
    migrator.run(&pool).await.unwrap();
    assert!(allows_approval_events(pool.clone()).await);

    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO users (id, email) VALUES ('{ADMIN}', 'admin@example.com');
         INSERT INTO users (id, email, kind) VALUES ('{SHOP}', 'shop@integrations.invalid', 'integration');
         INSERT INTO integrations (id, name, created_by_id) VALUES ('{SHOP}', 'Shop', '{ADMIN}');
         INSERT INTO api_keys (id, integration_id, name, prefix, secret_hash, scopes, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000000e1', '{SHOP}', 'k', 'aaaaaaaaaaaa',
                 sha256('x'), '{{sales_invoices:post}}', '{ADMIN}'),
                ('00000000-0000-0000-0000-0000000000e2', '{SHOP}', 'k2', 'bbbbbbbbbbbb',
                 sha256('y'), '{{sales_invoices:post}}', '{ADMIN}');
         INSERT INTO approval_requests (id, integration_id, key_id, channel, method, path, body,
                 body_sha256, reason, expires_at)
         VALUES ('00000000-0000-0000-0000-0000000000a1', '{SHOP}',
                 '00000000-0000-0000-0000-0000000000e1', 'api', 'POST', '/invoices/finalize',
                 '{{}}'::bytea, sha256('{{}}'::bytea), 'policy', now() + interval '7 days'),
                ('00000000-0000-0000-0000-0000000000a2', '{SHOP}',
                 '00000000-0000-0000-0000-0000000000e2', 'mcp', 'POST', '/invoices/finalize',
                 '{{}}'::bytea, sha256('{{}}'::bytea), 'policy', now() + interval '7 days');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let a1 = "'00000000-0000-0000-0000-0000000000a1'";
    // What was asked never changes; a request is never deleted.
    assert!(
        fails(
            &pool,
            &format!("UPDATE approval_requests SET body = 'x'::bytea WHERE id = {a1}")
        )
        .await
    );
    assert!(
        fails(
            &pool,
            &format!("UPDATE approval_requests SET path = '/x' WHERE id = {a1}")
        )
        .await
    );
    assert!(
        fails(
            &pool,
            &format!("DELETE FROM approval_requests WHERE id = {a1}")
        )
        .await
    );
    // Only a person decides, and never the integration itself.
    assert!(
        fails(
            &pool,
            &format!(
                "UPDATE approval_requests SET status = 'rejected', decided_at = now(),
             decided_by_id = '{SHOP}' WHERE id = {a1}"
            )
        )
        .await
    );
    // Forward only: not from pending to executed.
    assert!(
        fails(
            &pool,
            &format!(
                "UPDATE approval_requests SET status = 'executed', decided_at = now(),
             decided_by_id = '{ADMIN}', result_status = 200, finished_at = now() WHERE id = {a1}"
            )
        )
        .await
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "UPDATE approval_requests SET status = 'rejected', decided_at = now(),
             decided_by_id = '{ADMIN}' WHERE id = {a1}"
    )))
    .execute(&pool)
    .await
    .unwrap();
    // A decision stays.
    assert!(
        fails(
            &pool,
            &format!("UPDATE approval_requests SET decision_note = 'other' WHERE id = {a1}")
        )
        .await
    );
    // Revoking the second key cancels its request, with an audit entry.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "UPDATE api_keys SET revoked_at = now(), revoked_by_id = '{ADMIN}'
         WHERE id = '00000000-0000-0000-0000-0000000000e2'"
    )))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM approval_requests WHERE status = 'cancelled'
                      AND decision_note = 'key_revoked'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM access_audit WHERE event = 'approval_cancelled'"
        )
        .await,
        1
    );

    // Down to the migration before the approvals.
    migrator.undo(&pool, 20270103000000).await.unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM pg_tables WHERE tablename LIKE 'approval%'"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM company_modules WHERE module = 'approvals'"
        )
        .await,
        0
    );
    // No audit entry is deleted; its event stays allowed.
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM access_audit WHERE event = 'approval_cancelled'"
        )
        .await,
        1
    );
    assert!(allows_approval_events(pool.clone()).await);
    // A key is still revoked as before (its trigger is gone with the table).
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "UPDATE api_keys SET revoked_at = now(), revoked_by_id = '{ADMIN}'
         WHERE id = '00000000-0000-0000-0000-0000000000e1'"
    )))
    .execute(&pool)
    .await
    .unwrap();

    // And up again.
    migrator.run(&pool).await.unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM company_modules WHERE module = 'approvals' AND active"
        )
        .await,
        1
    );
}
