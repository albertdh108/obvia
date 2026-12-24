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

//! The restore test (docs/backup.md): an instance with a main database and
//! two companies (invoices, a closed VAT return, purchase attachments, a
//! user with two-factor login) is backed up, verified, lost (databases and
//! company roles dropped), restored and compared: manifest, trial balance,
//! attachments, and the server started on the restored data, where the
//! user logs in with his second factor and reads a company.
//!
//! It needs a PostgreSQL server where the user may create databases and
//! roles, and pg_dump/pg_restore of the server's major version (PATH or
//! OBVIA_PG_BIN_DIR). It takes the server from OBVIA_TEST_DATABASE_URL
//! (backend/testing/db_tests.sh) and creates and drops only databases and
//! roles named `obvia_scratch_bk_<pid>_*` of its own run (a failed run
//! leaves them; drop them by hand):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://user:password@127.0.0.1:5433/x \
//!     cargo test backup_and_restore_on_a_database -- --ignored

use super::*;
use crate::common::config::tests::test_app_config_builder;
use crate::common::config::{AppConfig, auth_config::tests::test_auth_config_builder};
use crate::common::database::PoolManager;
use crate::common::init::{api_routes, init_default_app_state};
use crate::manager::two_factor::{TwoFactorKey, new_secret, service::code_now};
use crate::tenant::vat_returns::repository::CloseOutcome;
use crate::tenant::vat_returns::tests as vat;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;

const EMAIL: &str = "test@example.com";
const PASSWORD: &str = "Restore-test-1";
/// The two-factor key of the instance (32 bytes, base64); kept apart from
/// the backup in a real installation.
const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const OTHER_KEY: &str = "Hx4dHBsaGRgXFhUUExIREA8ODQwLCgkIBwYFBAMCAQA=";

/// postgres://user:password@host:port/database, without percent escapes.
fn server_of(url: &str) -> BasicDatabaseConfig {
    let rest = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .expect("a postgres:// URL");
    let (credentials, address) = rest.rsplit_once('@').expect("user@host in the URL");
    let (user, password) = credentials.split_once(':').unwrap_or((credentials, ""));
    let address = address.split(['/', '?']).next().unwrap();
    let (host, port) = address.rsplit_once(':').unwrap_or((address, "5432"));
    BasicDatabaseConfig {
        host: host.to_string(),
        port: port.parse().expect("a port"),
        username: user.to_string(),
        password: password.to_string(),
        database: "postgres".to_string(),
        max_pool_size: Some(5),
        ssl_mode: Some("prefer".to_string()),
    }
}

fn with_database(server: &BasicDatabaseConfig, database: &str) -> BasicDatabaseConfig {
    BasicDatabaseConfig {
        database: database.to_string(),
        ..server.clone()
    }
}

async fn pool(config: &BasicDatabaseConfig) -> PgPool {
    let pg = Pg::from_config(config);
    let mut options = PgConnectOptions::new()
        .host(&pg.host)
        .port(pg.port)
        .username(&pg.user)
        .password(&pg.password)
        .database(&pg.database);
    if let Some(mode) = &pg.ssl_mode {
        options = options.ssl_mode(mode.parse().unwrap());
    }
    sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .unwrap()
}

/// Drops the scratch databases and roles of this run.
async fn clean(admin: &PgPool, prefix: &str) {
    let like = format!("{}\\_%", prefix.replace('_', "\\_"));
    let databases: Vec<String> =
        sqlx::query_scalar("SELECT datname::text FROM pg_database WHERE datname LIKE $1")
            .bind(&like)
            .fetch_all(admin)
            .await
            .unwrap();
    for db in databases {
        let mut conn = admin.acquire().await.unwrap();
        ddl(
            &mut conn,
            "SELECT format('DROP DATABASE %I WITH (FORCE)', $1::text)",
            &[&db],
        )
        .await
        .unwrap();
    }
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT rolname::text FROM pg_roles WHERE rolname LIKE $1")
            .bind(&like)
            .fetch_all(admin)
            .await
            .unwrap();
    for role in roles {
        let mut conn = admin.acquire().await.unwrap();
        ddl(
            &mut conn,
            "SELECT format('DROP ROLE %I', $1::text)",
            &[&role],
        )
        .await
        .unwrap();
    }
}

fn app_config(main: &BasicDatabaseConfig, key: &str) -> AppConfig {
    test_app_config_builder()
        .main_database(main.clone())
        .auth(
            test_auth_config_builder()
                .two_factor_key(Some(key.to_string()))
                .build()
                .unwrap(),
        )
        .build()
        .unwrap()
}

/// A company: its role (with login), its database, the tenant migrations
/// run as that role (as the server does), and its row in the main database.
async fn create_company(
    admin: &PgPool,
    main: &PgPool,
    server: &BasicDatabaseConfig,
    id: Uuid,
    name: &str,
    db: &str,
) -> PgPool {
    let password = format!("pw{}", id.simple());
    let mut conn = admin.acquire().await.unwrap();
    ddl(
        &mut conn,
        "SELECT format('CREATE ROLE %I WITH LOGIN PASSWORD %L', $1::text, $2::text)",
        &[db, &password],
    )
    .await
    .unwrap();
    ddl(
        &mut conn,
        "SELECT format('CREATE DATABASE %I OWNER %I', $1::text, $1::text)",
        &[db],
    )
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO tenants (id, name, is_self_hosted, db_host, db_port, db_name, db_user,
             db_password, db_max_pool_size, db_ssl_mode, created_by)
         VALUES ($1, $2, false, $3, $4, $5, $5, $6, 5, 'prefer', $7::uuid)",
    )
    .bind(id)
    .bind(name)
    .bind(&server.host)
    .bind(i32::from(server.port))
    .bind(db)
    .bind(crate::common::secrets::installed().seal(id, &password))
    .bind(vat::USER)
    .execute(main)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_tenants (user_id, tenant_id, status, role)
         VALUES ($1::uuid, $2, 'active', 'owner')",
    )
    .bind(vat::USER)
    .bind(id)
    .execute(main)
    .await
    .unwrap();
    let company = pool(&BasicDatabaseConfig {
        username: db.to_string(),
        password,
        ..with_database(server, db)
    })
    .await;
    sqlx::migrate!("./migrations/tenant")
        .run(&company)
        .await
        .unwrap();
    sqlx::raw_sql(vat::SEED).execute(&company).await.unwrap();
    crate::access::repository::prepare_company(main, &company, id)
        .await
        .unwrap();
    company
}

/// Deterministic bytes that do not compress (TOAST, a real file).
fn file_bytes(seed: u8, len: usize) -> Vec<u8> {
    let mut x: u32 = 0x9e37_79b9 ^ u32::from(seed);
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

async fn attach(company: &PgPool, invoice: Uuid, name: &str, data: &[u8]) {
    sqlx::query(
        "INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name, content_type,
             size, sha256, data, created_by_id)
         VALUES ($1, $2, 'application/pdf', $3, encode(sha256($4), 'hex'), $4, $5::uuid)",
    )
    .bind(invoice)
    .bind(name)
    .bind(i32::try_from(data.len()).unwrap())
    .bind(data)
    .bind(vat::USER)
    .execute(company)
    .await
    .unwrap();
}

/// What a company holds, as the business sees it.
#[derive(Debug, PartialEq)]
struct Business {
    trial_balance: Vec<(String, String, String)>,
    invoices: Vec<(String, String, String)>,
    vat_returns: Vec<(String, String, Option<String>)>,
    attachments: Vec<(String, i32, String, bool)>,
}

async fn business(company: &PgPool) -> Business {
    Business {
        trial_balance: sqlx::query_as(
            "SELECT a.code::text, sum(l.debit)::text, sum(l.credit)::text
             FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id AND e.status = 'posted'
             JOIN accounting_accounts a ON a.id = l.account_id
             GROUP BY a.code ORDER BY a.code",
        )
        .fetch_all(company)
        .await
        .unwrap(),
        invoices: sqlx::query_as(
            "SELECT coalesce(number::text, ''), status::text, invoice_date::text FROM invoices
             ORDER BY invoice_date, id",
        )
        .fetch_all(company)
        .await
        .unwrap(),
        vat_returns: sqlx::query_as(
            "SELECT period_start::text || '..' || period_end::text, status::text,
                    settlement_entry_id::text
             FROM vat_returns ORDER BY period_start",
        )
        .fetch_all(company)
        .await
        .unwrap(),
        attachments: sqlx::query_as(
            "SELECT file_name::text, size, sha256::text, encode(sha256(data), 'hex') = sha256
             FROM purchase_invoice_attachments ORDER BY file_name",
        )
        .fetch_all(company)
        .await
        .unwrap(),
    }
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("Content-Type", "application/json")
        .header("x-real-ip", "127.0.0.1");
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Run between the reading of the sequences and pg_dump of every database:
/// moves the probe sequence where there is one.
const PROBE: &str = "DO $$ BEGIN IF to_regclass('public.bk_probe') IS NOT NULL THEN \
    PERFORM nextval('public.bk_probe'); END IF; END $$";

/// Restore options with the temporary databases under the run's prefix.
fn options_in(prefix: &str) -> RestoreOptions {
    RestoreOptions {
        scratch_prefix: format!("{prefix}_r"),
        ..RestoreOptions::default()
    }
}

/// A copy of a backup whose manifest is changed by `change`, with a
/// matching manifest.sha256.
fn tampered(
    dir: &Path,
    manifest: &Manifest,
    change: impl FnOnce(&mut Manifest),
) -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    std::fs::create_dir(copy.path().join("tenants")).unwrap();
    for f in &manifest.files {
        std::fs::copy(dir.join(&f.path), copy.path().join(&f.path)).unwrap();
    }
    let mut changed = manifest.clone();
    change(&mut changed);
    write_manifest(copy.path(), &changed).unwrap();
    copy
}

#[tokio::test]
#[ignore]
async fn backup_and_restore_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let server = server_of(&url);
    // The company passwords are stored sealed (docs/security.md, "Secrets"):
    // backup and restore open them with the configured key.
    crate::common::secrets::install(&crate::common::secrets::SecretsConfig {
        key: Some(crate::common::secrets::new_key()),
        key_id: Some("test".into()),
        previous: Vec::new(),
    })
    .unwrap();
    let prefix = format!("obvia_scratch_bk_{}", std::process::id());
    let admin = pool(&server).await;
    clean(&admin, &prefix).await;
    let main_name = format!("{prefix}_main");
    let main_config = with_database(&server, &main_name);

    // The instance: the main database with the user (two-factor login on)
    // and two companies.
    let mut conn = admin.acquire().await.unwrap();
    ddl(
        &mut conn,
        "SELECT format('CREATE DATABASE %I', $1::text)",
        &[&main_name],
    )
    .await
    .unwrap();
    drop(conn);
    let main = pool(&main_config).await;
    sqlx::migrate!("./migrations/main")
        .run(&main)
        .await
        .unwrap();
    let user = Uuid::parse_str(vat::USER).unwrap();
    let key = TwoFactorKey::from_config(app_config(&main_config, KEY).auth()).unwrap();
    let secret = new_secret();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status, locale, email_verified_at,
             is_mfa_enabled, mfa_secret_enc)
         VALUES ($1, $2, $3, 'active', 'nl-BE', now(), true, $4)",
    )
    .bind(user)
    .bind(EMAIL)
    .bind(crate::manager::auth::service::generate_password_hash(PASSWORD.as_bytes()).unwrap())
    .bind(key.seal(user, &secret))
    .execute(&main)
    .await
    .unwrap();

    let (t1, t2) = (Uuid::from_u128(0xb0c0_0001), Uuid::from_u128(0xb0c0_0002));
    let (db1, db2) = (format!("{prefix}_t1"), format!("{prefix}_t2"));
    let one = create_company(&admin, &main, &server, t1, "Eerste BV", &db1).await;
    let two = create_company(&admin, &main, &server, t2, "Tweede BV", &db2).await;

    // Company one: sales and purchases with attachments, a closed VAT
    // return (settlement entry, period locked).
    for (n, date, net) in [(1, "2027-01-15", "1000.00"), (2, "2027-02-10", "250.50")] {
        let id = vat::sales_draft(&one, n, 1, date, vat::TAX_21, net).await;
        vat::finalize_sale(&one, id).await.unwrap();
    }
    let purchase =
        vat::purchase_draft(&one, 1, 3, "2027-02-20", false, vat::ACC_604, "200.00").await;
    attach(&one, purchase, "factuur-f1.pdf", &file_bytes(1, 300_000)).await;
    attach(&one, purchase, "bijlage.pdf", &file_bytes(2, 1_000)).await;
    vat::finalize_purchase(&one, purchase).await;
    let vat_return = vat::next_return(&one).await;
    assert_eq!(
        vat::close_return(&one, vat_return).await,
        CloseOutcome::Closed
    );
    // Company two: other amounts, a draft purchase with an attachment.
    let id = vat::sales_draft(&two, 1, 5, "2027-03-01", vat::TAX_21, "77.77").await;
    vat::finalize_sale(&two, id).await.unwrap();
    let draft = vat::purchase_draft(&two, 1, 4, "2027-03-02", true, vat::ACC_604, "10.00").await;
    attach(&two, draft, "offerte.pdf", &file_bytes(3, 50_000)).await;

    let before = (business(&one).await, business(&two).await);
    assert_eq!(before.0.vat_returns.len(), 1);
    assert_eq!(before.0.vat_returns[0].1, "closed");
    assert_eq!(before.0.attachments.len(), 2);
    assert!(before.0.attachments.iter().all(|a| a.3));
    // A sequence that moves while the backup runs: once before, and once
    // between the reading of the sequences and pg_dump (PROBE).
    sqlx::raw_sql("CREATE SEQUENCE bk_probe; SELECT nextval('bk_probe')")
        .execute(&two)
        .await
        .unwrap();
    one.close().await;
    two.close().await;

    // Backup.
    let parent = tempfile::tempdir().unwrap();
    // An unfinished backup of a killed earlier run is removed when older
    // than a day; a younger one is left.
    let stale = parent.path().join(".obvia-backup-20000101T000000Z.partial");
    let young = parent.path().join(".obvia-backup-20990101T000000Z.partial");
    for dir in [&stale, &young] {
        std::fs::create_dir(dir).unwrap();
    }
    std::fs::File::open(&stale)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86400))
        .unwrap();
    let outcome = backup_with(&main_config, parent.path(), Some(PROBE))
        .await
        .unwrap();
    assert_eq!(outcome.removed_partials, std::slice::from_ref(&stale));
    assert!(!stale.exists() && young.exists());
    let manifest = &outcome.manifest;
    assert_eq!(
        read_manifest(&outcome.dir, Some(&outcome.manifest_sha256)).unwrap(),
        *manifest
    );
    assert_eq!(
        manifest.tenants[1].database.state.sequences["public.bk_probe"],
        Some(1)
    );
    assert_eq!(manifest.tenants.len(), 2);
    assert_eq!(manifest.files.len(), 3);
    assert!(manifest.skipped.is_empty());
    assert_eq!(manifest.main.database, main_name);
    assert_eq!(manifest.main.state.tables["public.users"].rows, 1);
    assert_eq!(manifest.main.state.tables["public.tenants"].rows, 2);
    let first = &manifest.tenants[0];
    assert_eq!((first.id, first.role.as_str()), (t1, db1.as_str()));
    assert_eq!(
        first.database.state.tables["public.purchase_invoice_attachments"].rows,
        2
    );
    assert_eq!(first.database.state.tables["public.vat_returns"].rows, 1);
    assert_eq!(
        first.database.state.migrations.len(),
        sqlx::migrate!("./migrations/tenant")
            .iter()
            .filter(|m| !m.migration_type.is_down_migration())
            .count()
    );
    assert!(check_files(&outcome.dir, manifest).is_empty());

    // Verify: restored into scratch databases and compared.
    let options = VerifyOptions {
        files_only: false,
        scratch_prefix: format!("{prefix}_v"),
        maintenance_db: "postgres".into(),
        manifest_sha256: None,
    };
    let verified = verify(&main_config, &outcome.dir, &options).await.unwrap();
    assert!(verified.is_good(), "{:?}", verified.problems);
    assert_eq!((verified.files_checked, verified.databases_checked), (3, 3));
    // A damaged copy is found.
    let damaged = tempfile::tempdir().unwrap();
    std::fs::create_dir(damaged.path().join("tenants")).unwrap();
    for f in [MANIFEST, MANIFEST_SHA256]
        .into_iter()
        .chain(manifest.files.iter().map(|f| f.path.as_str()))
    {
        std::fs::copy(outcome.dir.join(f), damaged.path().join(f)).unwrap();
    }
    let file = damaged.path().join(&manifest.tenants[1].database.file);
    let mut bytes = std::fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(&file, bytes).unwrap();
    let found = verify(&main_config, damaged.path(), &options)
        .await
        .unwrap();
    assert_eq!(
        found.problems,
        [format!(
            "{}: sha256 differs from the manifest",
            manifest.tenants[1].database.file
        )]
    );
    assert!(
        restore(&main_config, damaged.path(), &options_in(&prefix))
            .await
            .unwrap_err()
            .to_string()
            .contains("damaged")
    );

    // A restore onto the live databases is refused and changes nothing.
    let refused = restore(&main_config, &outcome.dir, &options_in(&prefix))
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("exist already"), "{refused}");
    assert!(refused.contains(&main_name), "{refused}");

    // A manifest that names another role or database is refused before
    // anything is touched (manifest.sha256 made to match).
    for (role, database) in [("postgres", db2.as_str()), (db2.as_str(), "template1")] {
        let copy = tampered(&outcome.dir, manifest, |m| {
            m.tenants[1].role = role.to_string();
            m.tenants[1].database.database = database.to_string();
        });
        let refused = restore(
            &main_config,
            copy.path(),
            &RestoreOptions {
                overwrite: true,
                ..options_in(&prefix)
            },
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            refused.contains("is not the name of a company"),
            "{refused}"
        );
    }

    // The disaster: databases and company roles gone.
    main.close().await;
    {
        let mut conn = admin.acquire().await.unwrap();
        for db in [&main_name, &db1, &db2] {
            ddl(
                &mut conn,
                "SELECT format('DROP DATABASE %I WITH (FORCE)', $1::text)",
                &[db],
            )
            .await
            .unwrap();
        }
        for role in [&db1, &db2] {
            ddl(
                &mut conn,
                "SELECT format('DROP ROLE %I', $1::text)",
                &[role],
            )
            .await
            .unwrap();
        }
    }

    // Restore into the empty server.
    let restored = restore(&main_config, &outcome.dir, &options_in(&prefix))
        .await
        .unwrap();
    assert_eq!(
        restored.databases,
        [main_name.clone(), db1.clone(), db2.clone()]
    );
    assert_eq!(restored.roles_created, [db1.clone(), db2.clone()]);
    assert!(restored.elsewhere.is_empty(), "{:?}", restored.elsewhere);
    assert!(
        compare_restored(&main_config, manifest)
            .await
            .unwrap()
            .is_empty()
    );
    // The sequence moved during the dump: the restored value is ahead of
    // the manifest, which is no problem.
    let probe = pool(&with_database(&server, &db2)).await;
    let last: i64 = sqlx::query_scalar("SELECT last_value FROM bk_probe")
        .fetch_one(&probe)
        .await
        .unwrap();
    probe.close().await;
    assert_eq!(last, 2);

    // An overwrite whose checks fail leaves the live databases as they are:
    // a dump pg_restore cannot read (refused before anything is created),
    // and a manifest that differs from what the dumps hold (found after
    // restoring under temporary names, which are removed again).
    let unreadable = tampered(&outcome.dir, manifest, |_| {});
    let dump = unreadable.path().join(&manifest.tenants[1].database.file);
    std::fs::write(&dump, b"not a dump").unwrap();
    let mut m = read_manifest(unreadable.path(), None).unwrap();
    let (size, sha256) = sha256_file(&dump).unwrap();
    m.files[2].size = size;
    m.files[2].sha256 = sha256;
    write_manifest(unreadable.path(), &m).unwrap();
    let differing = tampered(&outcome.dir, manifest, |m| {
        m.tenants[1]
            .database
            .state
            .tables
            .get_mut("public.customers")
            .unwrap()
            .checksum = "0".repeat(32);
    });
    for (copy, expected) in [
        (&unreadable, "pg_restore --list"),
        (&differing, "public.customers: other content"),
    ] {
        let failed = restore(
            &main_config,
            copy.path(),
            &RestoreOptions {
                overwrite: true,
                ..options_in(&prefix)
            },
        )
        .await
        .unwrap_err();
        assert!(format!("{failed:#}").contains(expected), "{failed:#}");
        assert!(
            compare_restored(&main_config, manifest)
                .await
                .unwrap()
                .is_empty()
        );
        let left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM pg_database WHERE datname LIKE $1")
                .bind(format!("{prefix}\\_r\\_%"))
                .fetch_one(&admin)
                .await
                .unwrap();
        assert_eq!(left, 0, "temporary databases left");
    }

    // A change after the restore is seen by the comparison (the server
    // below changes more: logins, sessions, access setup).
    let changed = pool(&with_database(&server, &db2)).await;
    sqlx::query("UPDATE customers SET name = 'Gewijzigd' WHERE name = 'Klant BE'")
        .execute(&changed)
        .await
        .unwrap();
    changed.close().await;
    assert_eq!(
        compare_restored(&main_config, manifest).await.unwrap(),
        [format!("company {t2}: public.customers: other content")]
    );

    // The server on the restored data: it starts (migrations, a pool per
    // company through the restored roles), the user logs in with password
    // and second factor, opens company one and reads its VAT returns.
    let state = init_default_app_state(app_config(&main_config, KEY))
        .await
        .unwrap();
    let pools = state.pool_manager();
    let one = pools.get_tenant_pool(t1).unwrap();
    let two = pools.get_tenant_pool(t2).unwrap();
    assert_eq!(business(&one).await, before.0);
    assert_eq!(business(&two).await, before.1);
    let app = api_routes(Arc::new(state));
    let (status, body) = call(
        &app,
        "POST",
        "/auth/login",
        None,
        json!({"email": EMAIL, "password": PASSWORD}),
    )
    .await;
    assert_ne!(
        status,
        StatusCode::OK,
        "logged in without the second factor: {body}"
    );
    let (status, body) = call(
        &app,
        "POST",
        "/auth/login",
        None,
        json!({"email": EMAIL, "password": PASSWORD, "otp": code_now(&secret, Utc::now())}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = body["data"]["token"].as_str().expect("a token").to_string();
    let (status, body) = call(
        &app,
        "POST",
        "/tenants/activate",
        Some(&token),
        json!({"uuid": t1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = body["data"]["token"].as_str().expect("a token").to_string();
    let (status, body) = call(&app, "GET", "/vat_returns/list", Some(&token), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.to_string().contains("closed"), "{body}");

    // Without the two-factor key of the instance the secrets are lost.
    let other = TwoFactorKey::from_config(app_config(&main_config, OTHER_KEY).auth()).unwrap();
    let restored_main = pool(&main_config).await;
    let sealed: Vec<u8> = sqlx::query_scalar("SELECT mfa_secret_enc FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(&restored_main)
        .await
        .unwrap();
    assert_eq!(key.open(user, &sealed), Some(secret.clone()));
    assert_eq!(other.open(user, &sealed), None);

    // A second restore replaces the databases only with --overwrite, and
    // while the server is connected only with --force; the roles exist and
    // get the password of the backup.
    let overwrite = RestoreOptions {
        overwrite: true,
        ..options_in(&prefix)
    };
    let refused = restore(&main_config, &outcome.dir, &overwrite)
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("session(s) are connected"), "{refused}");
    assert!(
        !compare_restored(&main_config, manifest)
            .await
            .unwrap()
            .is_empty(),
        "the server's changes are still there"
    );
    let again = restore(
        &main_config,
        &outcome.dir,
        &RestoreOptions {
            force: true,
            ..overwrite
        },
    )
    .await
    .unwrap();
    assert!(again.disconnected > 0);
    assert_eq!(again.replaced.len(), 3);
    assert!(again.roles_created.is_empty());
    assert_eq!(again.roles_updated, [db1.clone(), db2.clone()]);
    assert!(
        compare_restored(&main_config, manifest)
            .await
            .unwrap()
            .is_empty()
    );
    one.close().await;
    two.close().await;
    restored_main.close().await;
    drop(app);

    clean(&admin, &prefix).await;
}

/// The statement that creates a company role carries the SCRAM verifier,
/// never the password.
#[test]
fn the_company_role_statement_holds_no_password() {
    use crate::manager::tenants::repository::create_user_sql;
    let password = "Abcdefghij0123456789Abcdefghij0123456789";
    let sql = create_user_sql("0123abcd", password).unwrap();
    assert!(
        sql.starts_with("CREATE USER tenant_0123abcd WITH PASSWORD 'SCRAM-SHA-256$4096:"),
        "{sql}"
    );
    assert!(!sql.contains(password));
    assert!(create_user_sql("0123abcd", "pässwort").is_err());
}

/// The server's company creation on a real server: the role it creates
/// stores a SCRAM verifier and logs in with the generated password. Uses a
/// fresh random company id (role `tenant_<id>`) and drops the role again.
#[tokio::test]
#[ignore]
async fn a_new_company_role_logs_in_with_its_scram_verifier() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let server = server_of(&url);
    let admin = pool(&server).await;
    let tenant = crate::manager::tenants::model::Tenant {
        id: Uuid::new_v4(),
        db_password: crate::common::utils::generate_string_csprng(40).unwrap(),
        ..Default::default()
    };
    let role = format!("tenant_{}", tenant.id.simple());
    let config = app_config(&server, KEY);
    let mut conn = admin.acquire().await.unwrap();
    let created = crate::manager::tenants::repository::create_database_user_for_managed(
        &mut conn, &tenant, &config,
    )
    .await;
    let stored: Option<String> =
        sqlx::query_scalar("SELECT rolpassword FROM pg_authid WHERE rolname = $1")
            .bind(&role)
            .fetch_optional(&mut *conn)
            .await
            .unwrap()
            .flatten();
    let login = Pg {
        user: role.clone(),
        password: tenant.db_password.clone(),
        ..Pg::from_config(&server)
    }
    .connect()
    .await;
    let logged_in = match login {
        Ok(c) => c.close().await.is_ok(),
        Err(_) => false,
    };
    let _ = ddl(
        &mut conn,
        "SELECT format('DROP ROLE IF EXISTS %I', $1::text)",
        &[&role],
    )
    .await;
    created.unwrap();
    assert!(
        stored
            .as_deref()
            .is_some_and(|s| s.starts_with("SCRAM-SHA-256$4096:")),
        "{stored:?}"
    );
    assert!(logged_in, "the company role does not log in");
}
