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

//! Retention on a real database (`backend/testing/db_tests.sh retention`):
//! the facts of a company with a posted entry, the TRUNCATE guards, and
//! the migration going down after use.

use super::repository::RetentionRepository;
use pretty_assertions::assert_eq;
use sqlx::PgPool;

const SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO company_country (country_code) VALUES ('BE')
    ON CONFLICT (id) DO UPDATE SET country_code = 'BE', derived = false;
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a550', '550', 'Bank', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2025', '2025', '2025-01-01', '2025-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000d', '00000000-0000-0000-0000-0000000f2025', '2025-06-30', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000d', '00000000-0000-0000-0000-0000000f2026', '2026-06-30', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit) VALUES
 ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a550', 10),
 ('00000000-0000-0000-0000-0000000e0002', 1, '00000000-0000-0000-0000-00000000a550', 10);
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, credit) VALUES
 ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a700', 10),
 ('00000000-0000-0000-0000-0000000e0002', 2, '00000000-0000-0000-0000-00000000a700', 10);
UPDATE accounting_entries SET status = 'posted', number = 1, posted_at = now(),
    posted_by_id = '00000000-0000-0000-0000-000000000001' WHERE id = '00000000-0000-0000-0000-0000000e0001';
"#;

async fn truncate(pool: &PgPool, table: &str) -> Result<(), String> {
    // In a transaction that is rolled back: a test does not empty a table.
    let mut tx = pool.begin().await.unwrap();
    let result = sqlx::query(sqlx::AssertSqlSafe(format!("TRUNCATE {table} CASCADE")))
        .execute(&mut *tx)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string());
    tx.rollback().await.unwrap();
    result
}

async fn guards(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM pg_trigger WHERE tgname LIKE '%\\_retention'")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore]
async fn a_posted_year_keeps_the_company_and_its_tables() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();

    // Only the posted entry counts: its year 2025, not the draft's 2026.
    let facts = pool.facts().await.unwrap();
    assert_eq!(facts.country.as_deref(), Some("BE"));
    assert_eq!(
        facts.last_books_year_end,
        Some("2025-12-31".parse().unwrap())
    );
    assert_eq!(facts.last_document_date, None);
    #[cfg(feature = "be")]
    assert_eq!(
        super::check_company_delete(&pool, "2026-12-26".parse().unwrap())
            .await
            .unwrap(),
        super::Verdict::Kept(Some("2036-01-01".parse().unwrap()))
    );

    // TRUNCATE skips the row triggers: refused while posted rows exist,
    // also through CASCADE from the fiscal years.
    for table in [
        "accounting_entries",
        "accounting_entry_lines",
        "accounting_fiscal_years",
    ] {
        let error = truncate(&pool, table).await.unwrap_err();
        assert!(error.contains("legal retention period"), "{table}: {error}");
    }
    // Tables without kept rows can still be emptied.
    for table in ["invoices", "purchase_invoices", "vat_returns"] {
        truncate(&pool, table).await.unwrap();
    }
    // Audit rows: refused as soon as there is one; none here yet.
    truncate(&pool, "payment_events").await.unwrap();

    // The migration goes down after use and up again; no row is touched.
    assert_eq!(guards(&pool).await, 11);
    let migrator = sqlx::migrate!("./migrations/tenant");
    migrator.undo(&pool, 20261231090000).await.unwrap();
    assert_eq!(guards(&pool).await, 0);
    let posted: i64 =
        sqlx::query_scalar("SELECT count(*) FROM accounting_entries WHERE status = 'posted'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(posted, 1);
    migrator.run(&pool).await.unwrap();
    assert_eq!(guards(&pool).await, 11);
}

/// The break-glass delete: refused while the company's database exists,
/// allowed (and audited) once it does not; the audit row stays.
#[tokio::test]
#[ignore]
async fn a_company_without_database_can_be_deleted_by_the_cli() {
    use super::{MissingDatabaseDelete, delete_company_without_database};
    let Ok(url) = std::env::var("OBVIA_TEST_MAIN_DATABASE_URL") else {
        return;
    };
    let main = PgPool::connect(&url).await.unwrap();
    let user = uuid::Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, first_name, status)
         VALUES ($1, $2, 'x', 'Test', 'active')",
    )
    .bind(user)
    .bind(format!("{user}@example.com"))
    .execute(&main)
    .await
    .unwrap();
    let insert = |id: uuid::Uuid, db_name: String| {
        let main = main.clone();
        async move {
            sqlx::query(
                "INSERT INTO tenants (id, name, is_self_hosted, db_host, db_port, db_name,
                     db_user, db_password, db_max_pool_size, db_ssl_mode, created_by)
                 VALUES ($1, 'x', false, 'localhost', 5432, $3, 'x', 'x', 1, 'disable', $2)",
            )
            .bind(id)
            .bind(user)
            .bind(db_name)
            .execute(&main)
            .await
            .unwrap();
        }
    };
    let missing = uuid::Uuid::now_v7();
    insert(missing, format!("tenant_{}", missing.simple())).await;
    // A company whose database exists: the main database of this test run
    // stands in for it.
    let present = uuid::Uuid::now_v7();
    let current: String = sqlx::query_scalar("SELECT current_database()::text")
        .fetch_one(&main)
        .await
        .unwrap();
    insert(present, current).await;
    assert_eq!(
        delete_company_without_database(&main, present, Some("test"))
            .await
            .unwrap(),
        MissingDatabaseDelete::DatabaseExists
    );

    assert_eq!(
        delete_company_without_database(&main, missing, Some("test"))
            .await
            .unwrap(),
        MissingDatabaseDelete::Deleted
    );
    assert_eq!(
        delete_company_without_database(&main, missing, Some("test"))
            .await
            .unwrap(),
        MissingDatabaseDelete::NotFound
    );
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM instance_audit
         WHERE event = 'company_deleted_no_database' AND tenant_id = $1",
    )
    .bind(missing)
    .fetch_one(&main)
    .await
    .unwrap();
    assert_eq!(audit, 1);
}
