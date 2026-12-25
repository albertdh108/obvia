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

//! The full data export on a company database (`backend/testing/db_tests.sh`):
//! its contents, what it leaves out, and who may download it.

use super::*;
use crate::common::config::tests::test_app_config_builder;
use crate::common::handler::tests::generate_valid_jwt;
use crate::common::tests::MockAppState;
use std::io::Read;

const TENANT: Uuid = Uuid::from_u128(0x7e);
const ADMIN: Uuid = Uuid::from_u128(0xad);
const OTHER: Uuid = Uuid::from_u128(0xbe);
const WEBHOOK_SECRET: &str = "whsec_never_in_an_export_0123456789";

async fn pool() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    for (id, email) in [(ADMIN, "admin@example.com"), (OTHER, "other@example.com")] {
        sqlx::query(
            "INSERT INTO users (id, email, first_name, last_name) VALUES ($1, $2, 'Test', 'User')",
        )
        .bind(id)
        .bind(email)
        .execute(&pool)
        .await
        .unwrap();
    }
    Some(pool)
}

fn claims() -> Claims {
    let config = test_app_config_builder().build().unwrap();
    Claims::from_token(
        &generate_valid_jwt(Some(ADMIN), Some(TENANT)),
        config.auth().jwt_secret().as_bytes(),
        config.auth().jwt_issuer(),
        &format!("{}-api", config.auth().jwt_audience()),
    )
    .unwrap()
}

/// A contact, an integration with an API key and a webhook, an
/// attachment, a stored idempotent response.
async fn some_data(pool: &PgPool) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO customers (id, name, status, customer_type, is_customer, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000c0001', '=HYPERLINK(\"x\")', 'active', 'legal', true, '{ADMIN}');
         INSERT INTO users (id, email, first_name, last_name, kind)
         VALUES ('00000000-0000-0000-0000-0000000000a1', 'integration-a1@integrations.invalid', 'Integration', 'Shop', 'integration');
         INSERT INTO integrations (id, name, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000000a1', 'Shop', '{ADMIN}');
         INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000000a1', 'main', 'abcdef012345', decode(repeat('ab', 32), 'hex'),
                 '{{contacts:view}}', '{ADMIN}');
         INSERT INTO webhook_subscriptions (integration_id, name, url, events, secret, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000000a1', 'hook', 'https://shop:pw-in-url@example.com/h?token=tok-in-query#frag', '{{contact.created}}',
                 '{WEBHOOK_SECRET}', '{ADMIN}');
         INSERT INTO idempotency_keys (principal_id, key, request_hash, method, path, status,
                                       response_status, response_body, expires_at)
         VALUES ('{ADMIN}', 'k', decode(repeat('cd', 32), 'hex'), 'POST', '/x', 'done', 201,
                 convert_to('idempotent-response-body', 'UTF8'), now() + interval '1 day');"
    )))
    .execute(pool)
    .await
    .unwrap();
}

fn read_zip(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut out = std::collections::BTreeMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        out.insert(file.name().unwrap().to_string(), bytes);
    }
    out
}

#[tokio::test]
#[ignore]
async fn the_export_holds_every_table_and_no_secret() {
    let Some(pool) = pool().await else { return };
    some_data(&pool).await;
    let dir = tempfile::tempdir().unwrap();
    let export = Uuid::now_v7();
    let path = zip_path(dir.path().to_str().unwrap(), TENANT, export);
    let app = Arc::new(MockAppState::new());
    let built = build(
        &app,
        &claims(),
        &pool,
        TENANT,
        export,
        &path,
        false,
        Scope::Full,
    )
    .await
    .unwrap();
    assert!(path.exists() && !path.with_extension("zip.part").exists());
    assert_eq!(built.size, std::fs::metadata(&path).unwrap().len());
    let files = read_zip(&path);

    // Every business table, as CSV and JSON.
    let manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    assert_eq!(manifest["format"], "obvia-data-export");
    assert_eq!(manifest["company_id"], TENANT.to_string());
    let tables: Vec<&str> = manifest["tables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let in_db: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for table in &in_db {
        assert_eq!(
            tables.contains(&table.as_str()),
            !EXCLUDED_TABLES.contains(&table.as_str()),
            "{table}"
        );
    }
    for table in &tables {
        assert!(files.contains_key(&format!("csv/{table}.csv")), "{table}");
        assert!(files.contains_key(&format!("json/{table}.json")), "{table}");
    }
    let customers = String::from_utf8(files["csv/customers.csv"].clone()).unwrap();
    assert!(customers.starts_with("id,name,"));
    // A formula is neutralized in the CSV, kept as is in the JSON.
    assert!(customers.contains("'=HYPERLINK"), "{customers}");
    let json: Vec<Value> = serde_json::from_slice(&files["json/customers.json"]).unwrap();
    assert_eq!(json.len(), 1);
    assert_eq!(json[0]["name"], "=HYPERLINK(\"x\")");

    // Never a secret, a key hash or an idempotent response.
    for (name, bytes) in &files {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(WEBHOOK_SECRET), "{name}");
        assert!(!text.contains(&"ab".repeat(32)), "{name}");
        assert!(!text.contains("idempotent-response-body"), "{name}");
        // A webhook URL without its credentials, query string or fragment.
        assert!(
            !text.contains("tok-in-query") && !text.contains("pw-in-url"),
            "{name}"
        );
    }
    let hooks: Vec<Value> =
        serde_json::from_slice(&files["json/webhook_subscriptions.json"]).unwrap();
    assert_eq!(hooks[0]["url"], "https://example.com/h");
    let hooks_csv = String::from_utf8(files["csv/webhook_subscriptions.csv"].clone()).unwrap();
    assert!(hooks_csv.contains("https://example.com/h,"), "{hooks_csv}");
    let keys = String::from_utf8(files["csv/api_keys.csv"].clone()).unwrap();
    assert!(keys.contains("abcdef012345") && !keys.contains("secret_hash"));
    let key_table = manifest["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "api_keys")
        .unwrap();
    assert_eq!(key_table["excluded_columns"], json!(["secret_hash"]));

    // The checksums match the files.
    let sums = String::from_utf8(files["checksums.sha256"].clone()).unwrap();
    let mut checked = 0;
    for line in sums.lines() {
        let (sum, name) = line.split_once("  ").unwrap();
        assert_eq!(hex(&Sha256::digest(&files[name])), sum, "{name}");
        checked += 1;
    }
    assert_eq!(checked, files.len() - 1);
    assert!(sums.contains("  manifest.json"));
}

#[tokio::test]
#[ignore]
async fn only_who_started_an_export_downloads_it_until_it_expires() {
    let Some(pool) = pool().await else { return };
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().to_str().unwrap().to_string();
    let first = begin(&pool, ADMIN).await.unwrap().unwrap();
    // One at a time.
    assert_eq!(begin(&pool, OTHER).await.unwrap(), None);
    assert_eq!(
        download(&pool, &dir, TENANT, ADMIN, first).await.unwrap(),
        Err(NOT_READY)
    );

    let mut state = MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let path = zip_path(&dir, TENANT, first);
    build(
        &Arc::new(state),
        &claims(),
        &pool,
        TENANT,
        first,
        &path,
        false,
        Scope::Full,
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE data_exports SET status = 'done', file_name = 'x.zip', sha256 = repeat('0', 64),
             expires_at = now() + interval '1 hour' WHERE id = $1",
    )
    .bind(first)
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        download(&pool, &dir, TENANT, OTHER, first).await.unwrap(),
        Err(NOT_FOUND)
    );
    let (got, _) = download(&pool, &dir, TENANT, ADMIN, first)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got, path);
    let logged: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM access_audit WHERE event = 'data_export' ORDER BY at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(logged.len(), 2);
    assert_eq!(logged[0]["action"], "started");
    assert_eq!(logged[1]["action"], "downloaded");

    // Expired: the file is deleted and cannot be downloaded.
    sqlx::query("UPDATE data_exports SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    clean_up(&pool, &dir, TENANT).await.unwrap();
    assert!(!path.exists());
    assert_eq!(
        download(&pool, &dir, TENANT, ADMIN, first).await.unwrap(),
        Err(NOT_READY)
    );
    let listed = list(&pool, ADMIN).await.unwrap();
    assert!(listed[0].mine);
    assert!(!list(&pool, OTHER).await.unwrap()[0].mine);
    assert_eq!(listed[0].status, "expired");
    assert_eq!(listed[0].downloads, 1);
    // A new one may start now.
    assert!(begin(&pool, OTHER).await.unwrap().is_some());
}

/// Decided by the owner on 25 Dec 2026: the export of the externe
/// accountant (anyone but the bedrijfsbeheerder) has no people of the
/// company and no access log; the bedrijfsbeheerder's has both. The
/// manifest says what was left out and why.
#[tokio::test]
#[ignore]
async fn the_accountant_export_has_no_people_and_no_access_log() {
    let Some(pool) = pool().await else { return };
    some_data(&pool).await;
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, detail)
         VALUES ($1, 'user', 'data_export', '{}')",
    )
    .bind(ADMIN)
    .execute(&pool)
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(MockAppState::new());
    let mut zips = Vec::new();
    for scope in [Scope::Full, Scope::WithoutPeople] {
        let export = Uuid::now_v7();
        let path = zip_path(dir.path().to_str().unwrap(), TENANT, export);
        build(&app, &claims(), &pool, TENANT, export, &path, false, scope)
            .await
            .unwrap();
        zips.push(read_zip(&path));
    }
    let (full, accountant) = (&zips[0], &zips[1]);
    for table in ["users", "access_audit"] {
        for kind in ["csv", "json"] {
            let file = format!("{kind}/{table}.{kind}");
            assert!(full.contains_key(&file), "{file}");
            assert!(!accountant.contains_key(&file), "{file}");
        }
    }
    // No e-mail address of a person anywhere in the accountant's export.
    for (name, bytes) in accountant {
        assert!(
            !String::from_utf8_lossy(bytes).contains("admin@example.com"),
            "{name}"
        );
    }
    assert!(accountant.contains_key("csv/customers.csv"));
    let manifest: Value = serde_json::from_slice(&accountant["manifest.json"]).unwrap();
    assert_eq!(manifest["scope"], "without_people");
    let left: Vec<&str> = manifest["excluded_tables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["table"].as_str().unwrap())
        .collect();
    assert!(
        left.contains(&"users") && left.contains(&"access_audit"),
        "{left:?}"
    );
    assert!(
        manifest["excluded_tables"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| !t["reason"].as_str().unwrap().is_empty())
    );
    let full_manifest: Value = serde_json::from_slice(&full["manifest.json"]).unwrap();
    assert_eq!(full_manifest["scope"], "full");
}

/// The clean-up deletes the files of failed and expired exports and files
/// of no export, and takes a running export for interrupted only when its
/// heartbeat stopped, however long it runs.
#[tokio::test]
#[ignore]
async fn the_clean_up_deletes_left_files_and_keeps_a_live_export() {
    let Some(pool) = pool().await else { return };
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().to_str().unwrap().to_string();
    let company = company_dir(&dir, TENANT);
    std::fs::create_dir_all(&company).unwrap();
    let insert = |status: &'static str, heartbeat: &'static str| {
        let pool = pool.clone();
        async move {
            let id: Uuid = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "INSERT INTO data_exports (requested_by_id, status, created_at, heartbeat_at, error)
                 VALUES ($1, '{status}', now() - interval '8 hours', {heartbeat},
                         CASE WHEN '{status}' = 'failed' THEN 'x' END) RETURNING id"
            )))
            .bind(ADMIN)
            .fetch_one(&pool)
            .await
            .unwrap();
            id
        }
    };
    let failed = insert("failed", "NULL").await;
    let alive = insert("running", "now()").await;
    let dead = insert("running", "now() - interval '1 hour'").await;
    let files = [
        (failed, "zip"),
        (failed, "zip.part"),
        (alive, "zip.part"),
        (dead, "zip.part"),
    ];
    for (id, ext) in files {
        std::fs::write(company.join(format!("{id}.{ext}")), b"x").unwrap();
    }
    std::fs::write(company.join(format!("{}.zip", Uuid::now_v7())), b"orphan").unwrap();
    std::fs::write(company.join("stray.txt"), b"orphan").unwrap();

    clean_up(&pool, &dir, TENANT).await.unwrap();

    let left: std::collections::BTreeSet<String> = std::fs::read_dir(&company)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(left, [format!("{alive}.zip.part")].into_iter().collect());
    let status = |id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT status FROM data_exports WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(status(alive).await, "running");
    assert_eq!(status(dead).await, "failed");
}
