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

//! The migration of the MCP server goes back down after use
//! (`backend/testing/db_tests.sh`): an integration with MCP and its write
//! tools on, a tool call and a refusal in the audit log, which stay.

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

#[tokio::test]
#[ignore]
async fn the_mcp_migration_goes_down_after_use() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    let migrator = sqlx::migrate!("../../migrations/tenant");
    let allows_tool_calls = |pool: PgPool| async move {
        count(
            &pool,
            "SELECT count(*) FROM pg_constraint WHERE conname = 'access_audit_event_check'
               AND pg_get_constraintdef(oid) LIKE '%mcp_tool_call%'",
        )
        .await
            == 1
    };
    // Unused: down gives the check of before, up the new one.
    migrator.undo(&pool, 20261230100000).await.unwrap();
    assert!(!allows_tool_calls(pool.clone()).await);
    migrator.run(&pool).await.unwrap();
    assert!(allows_tool_calls(pool.clone()).await);

    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO users (id, email) VALUES ('{ADMIN}', 'admin@example.com');
         INSERT INTO users (id, email, kind) VALUES ('{SHOP}', 'shop@integrations.invalid', 'integration');
         INSERT INTO integrations (id, name, created_by_id) VALUES ('{SHOP}', 'Shop', '{ADMIN}');
         INSERT INTO mcp_settings (integration_id, enabled, write_tools, updated_by_id)
         VALUES ('{SHOP}', true, true, '{ADMIN}');
         INSERT INTO access_audit (actor_user_id, actor_kind, event, detail) VALUES
             ('{SHOP}', 'integration', 'mcp_tool_call', '{{\"channel\": \"mcp\"}}'),
             ('{SHOP}', 'integration', 'denied', '{{\"channel\": \"mcp\"}}');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    // Write tools without MCP cannot be stored.
    let refused = sqlx::query("UPDATE mcp_settings SET enabled = false")
        .execute(&pool)
        .await;
    assert!(refused.is_err());
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM company_modules WHERE module = 'mcp' AND active"
        )
        .await,
        1
    );

    // Down to the migration before the MCP server.
    migrator.undo(&pool, 20261230100000).await.unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM pg_tables WHERE tablename = 'mcp_settings'"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM company_modules WHERE module = 'mcp'"
        )
        .await,
        0
    );
    // No audit entry is deleted or changed: the tool call keeps its event
    // (still allowed by the check), the refusal stays.
    let audit: Vec<String> =
        sqlx::query_scalar("SELECT event::text FROM access_audit ORDER BY at, id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        audit,
        vec!["mcp_tool_call".to_string(), "denied".to_string()]
    );
    assert!(allows_tool_calls(pool.clone()).await);

    // And up again.
    migrator.run(&pool).await.unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM company_modules WHERE module = 'mcp' AND active"
        )
        .await,
        1
    );
}
