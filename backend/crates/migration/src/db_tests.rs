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

//! The data import on a real database: per target a test changes
//! nothing, an execution imports, and a second run of the same file
//! updates instead of duplicating; the opening balance must balance; the
//! stock gets its FIFO opening layers; the down migration works after
//! use. Needs a scratch database with all tenant migrations and nothing
//! else (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test -p obvia-migration db_tests -- --ignored
//!
//! The flows follow Odoo 18 `base_import` `test_base_import` (LGPL-3.0):
//! a test (dry run) that changes nothing, then the import, and an import
//! by external id that updates the record; the code is written for Obvia
//! and every name and number is made up.

use crate::mapping::{self, Options};
use crate::repository::{self, JobView, NewJob, Start};
use crate::runner::{self, RunSettings};
use crate::source::{self, Format};
use crate::targets::{Target, fill};
use pretty_assertions::assert_eq;
use serde_json::Value;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

pub const USER: Uuid = Uuid::from_u128(1);
const TENANT: Uuid = Uuid::from_u128(0x7e);
const VAT21: Uuid = Uuid::from_u128(0x21);
const STUK: Uuid = Uuid::from_u128(0xf1);
const BOUT: Uuid = Uuid::from_u128(0xa1);
const MOER: Uuid = Uuid::from_u128(0xa2);
const DIV: Uuid = Uuid::from_u128(0xd);

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO units_of_measure (id, unit_of_measure, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000f1', 'stuk', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, is_default, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000006', 6, 'Btw 6%', 'BE', 'S', false, '00000000-0000-0000-0000-000000000001');
INSERT INTO products (id, name, unit_of_measure_id, default_tax_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000a1', 'Bout', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000021', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000a2', 'Moer', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000021', '00000000-0000-0000-0000-000000000001');
INSERT INTO warehouses (id, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000e1', 'Hoofdmagazijn', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000100000', '100000', 'Geplaatst kapitaal', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000340000', '340000', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000400000', '400000', 'Klanten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000440000', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000550000', '550000', 'Bank', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000604000', '604000', 'Aankopen handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000609400', '609400', 'Voorraadwijziging', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000700000', '700000', 'Omzet', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
SELECT '00000000-0000-0000-0000-0000000f0001', extract(year FROM current_date)::text,
       date_trunc('year', current_date)::date,
       (date_trunc('year', current_date) + interval '1 year - 1 day')::date,
       '00000000-0000-0000-0000-000000000001';
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET default_expense_account_id = '00000000-0000-0000-0000-000000604000';
INSERT INTO customers (id, name, status, customer_type, is_customer, is_supplier, vat_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000c1', 'Zonnebloem Proef BV', 'active', 'legal', true, false, 'BE0000000097', '00000000-0000-0000-0000-000000000001');
"#;

/// The upload folder of a test, removed when the test ends.
struct TempDir(String);

impl std::ops::Deref for TempDir {
    type Target = String;
    fn deref(&self) -> &String {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn setup() -> Option<(PgPool, TempDir)> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    crate::register_hooks();
    #[cfg(feature = "stock-valuation")]
    obvia_stock_valuation::register_hooks();
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let dir = std::env::temp_dir()
        .join(format!("obvia-migration-test-{}", Uuid::now_v7()))
        .to_string_lossy()
        .to_string();
    Some((pool, TempDir(dir)))
}

/// A job as an upload makes it: the file stored, scanned and mapped by
/// its column names.
async fn job(
    pool: &PgPool,
    dir: &str,
    target: Target,
    name: &str,
    content: &str,
    options: Options,
) -> Uuid {
    job_from(pool, dir, target, name, content, options, "").await
}

/// A job of a file from a named source.
async fn job_from(
    pool: &PgPool,
    dir: &str,
    target: Target,
    name: &str,
    content: &str,
    options: Options,
    source_name: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    let format = Format::sniff(name, content.as_bytes());
    let path = source::job_path(dir, TENANT, id, format.stored());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, content).unwrap();
    let (columns, preview, rows) = if target.tabular() {
        let scan = source::csv::scan(
            &path,
            options.separator_byte().unwrap(),
            options.header,
            5,
            1000,
        )
        .unwrap();
        (scan.columns, scan.preview, scan.rows as i64)
    } else {
        (
            Vec::new(),
            Vec::new(),
            runner::ubl_documents(&path, format).unwrap().len as i64,
        )
    };
    let mapping = if target.tabular() {
        mapping::suggest(target, &columns)
    } else {
        Default::default()
    };
    let new = NewJob {
        target: target.key().into(),
        source: "file",
        source_system: "import".into(),
        source_name: source_name.into(),
        status: "uploaded",
        file_name: name.into(),
        file_format: format.key().into(),
        file_size: content.len() as i64,
        file_sha256: None,
        options,
        columns,
        preview,
        row_count: Some(rows),
        mapping,
        odoo_connection_id: None,
        odoo_model: None,
    };
    repository::insert(pool, id, &new, USER).await.unwrap();
    id
}

async fn run(pool: &PgPool, dir: &str, id: Uuid, execute: bool) -> JobView {
    assert_eq!(
        repository::start(pool, id, execute, USER).await.unwrap(),
        Start::Started
    );
    runner::run(
        Arc::new(pool.clone()),
        RunSettings {
            upload_dir: dir.into(),
            tenant: TENANT,
        },
        id,
        execute,
        USER,
    )
    .await;
    repository::get(pool, id).await.unwrap().unwrap()
}

/// Test, then execute; both must pass.
async fn import(pool: &PgPool, dir: &str, target: Target, name: &str, content: &str) -> JobView {
    let id = job(pool, dir, target, name, content, Options::default()).await;
    let tested = run(pool, dir, id, false).await;
    assert_eq!(
        tested.status,
        "tested",
        "{:?}",
        repository::errors(pool, id, 50).await.unwrap()
    );
    let done = run(pool, dir, id, true).await;
    assert_eq!(
        done.status,
        "done",
        "{:?}",
        repository::errors(pool, id, 50).await.unwrap()
    );
    done
}

fn m(text: &str) -> bigdecimal::BigDecimal {
    text.parse().unwrap()
}

fn count(summary: &Option<Value>, key: &str) -> u64 {
    summary
        .as_ref()
        .and_then(|s| s.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

async fn scalar(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

const CONTACTS: &str = "external_id;name;vat_number;email;street;postal_code;city;country_code;is_customer;is_supplier\r\n\
k1;Margriet Proef BV;BE0000000196;info@margriet.example;Stationsstraat 5;2000;Antwerpen;BE;1;0\r\n\
k2;Tulp Proef NV;;tulp@example.com;;;;;1;1\r\n";

#[tokio::test]
#[ignore]
async fn contacts_test_changes_nothing_and_a_second_run_updates() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let before = scalar(&pool, "SELECT count(*) FROM customers").await;
    let id = job(
        &pool,
        &dir,
        Target::Contacts,
        "relaties.csv",
        CONTACTS,
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(
        tested.status,
        "tested",
        "{:?}",
        repository::errors(&pool, id, 50).await.unwrap()
    );
    assert_eq!(count(&tested.summary, "created"), 2);
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM customers").await,
        before
    );
    assert_eq!(scalar(&pool, "SELECT count(*) FROM external_ids").await, 0);

    let done = run(&pool, &dir, id, true).await;
    assert_eq!(done.status, "done");
    assert_eq!(count(&done.summary, "created"), 2);
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM customers").await,
        before + 2
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM external_ids WHERE source_model = 'res.partner'"
        )
        .await,
        2
    );
    assert!(done.file_deleted, "the file goes once imported");
    let audit: Vec<String> = sqlx::query_scalar(
        "SELECT detail->>'action' FROM access_audit WHERE event = 'data_import' ORDER BY at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audit, ["started", "execute", "done"]);

    // The same records again, one changed: updated, not duplicated.
    let changed = CONTACTS.replace("info@margriet.example", "boekhouding@margriet.example");
    let again = import(&pool, &dir, Target::Contacts, "relaties.csv", &changed).await;
    assert_eq!(
        (
            count(&again.summary, "updated"),
            count(&again.summary, "unchanged")
        ),
        (1, 1)
    );
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM customers").await,
        before + 2
    );
    let email: String =
        sqlx::query_scalar("SELECT email FROM customers WHERE name = 'Margriet Proef BV'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(email, "boekhouding@margriet.example");

    // Without an external id, the VAT number finds the seeded contact.
    let by_vat = import(
        &pool,
        &dir,
        Target::Contacts,
        "c.csv",
        "name;vat_number;phone\r\nZonnebloem Proef BV;BE 0000.000.097;+3290000001\r\n",
    )
    .await;
    assert_eq!(count(&by_vat.summary, "updated"), 1);
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM customers").await,
        before + 2
    );
}

#[tokio::test]
#[ignore]
async fn a_bad_row_is_reported_and_blocks_the_execution() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let file = "name;email\r\nIris Proef BV;iris@example.com\r\n;geen-naam@example.com\r\n";
    let id = job(
        &pool,
        &dir,
        Target::Contacts,
        "c.csv",
        file,
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(tested.status, "invalid");
    assert_eq!(count(&tested.summary, "errors"), 1);
    let errors = repository::errors(&pool, id, 50).await.unwrap();
    assert_eq!(errors[0].row_number, 2);
    assert_eq!(errors[0].field.as_deref(), Some("name"));
    assert_eq!(errors[0].level, "error");
    // Not tested without errors: no execution.
    assert_eq!(
        repository::start(&pool, id, true, USER).await.unwrap(),
        Start::WrongState
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Iris Proef BV'"
        )
        .await,
        0
    );
}

#[tokio::test]
#[ignore]
async fn products_get_their_tax_unit_and_reference() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let file = "default_code;name;unit;sale_price;vat_rate\r\nZP-400;Zonnepaneel 400 W;stuk;250,00;21\r\nOMV-1;Omvormer;doos;899,5;6%\r\n";
    let done = import(&pool, &dir, Target::Products, "producten.csv", file).await;
    assert_eq!(count(&done.summary, "created"), 2);
    let (unit, tax, price): (Uuid, Uuid, bigdecimal::BigDecimal) =
        sqlx::query_as("SELECT unit_of_measure_id, default_tax_id, sale_price FROM products WHERE name = 'Zonnepaneel 400 W'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((unit, tax), (STUK, VAT21));
    assert_eq!(price, m("250"));
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM units_of_measure WHERE unit_of_measure = 'doos'"
        )
        .await,
        1
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM external_ids WHERE source_model = 'product.default_code'"
        )
        .await,
        2
    );
    // By reference again: unchanged.
    let again = import(&pool, &dir, Target::Products, "producten.csv", file).await;
    assert_eq!(count(&again.summary, "unchanged"), 2);
    // A rate the company does not have.
    let id = job(
        &pool,
        &dir,
        Target::Products,
        "p.csv",
        "name;vat_rate\r\nKabel;7\r\n",
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(tested.status, "invalid");
    assert_eq!(
        repository::errors(&pool, id, 5).await.unwrap()[0]
            .field
            .as_deref(),
        Some("vat_rate")
    );
}

#[tokio::test]
#[ignore]
async fn accounts_map_and_the_opening_balance_must_balance() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let accounts = import(
        &pool,
        &dir,
        Target::Accounts,
        "rekeningen.csv",
        "code;name;obvia_code\r\n1000;Bank;550000\r\n2900;Kapitaal;100000\r\n489000;Andere schulden;\r\n",
    )
    .await;
    assert_eq!(
        (
            count(&accounts.summary, "updated"),
            count(&accounts.summary, "created")
        ),
        (2, 1)
    );

    // Unbalanced: nothing is written.
    let id = job(
        &pool,
        &dir,
        Target::OpeningBalance,
        "o.csv",
        "account;debit;credit\r\n1000;1000,00;\r\n2900;;900,00\r\n",
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(tested.status, "invalid");
    assert_eq!(
        repository::errors(&pool, id, 5).await.unwrap()[0].row_number,
        0
    );

    let file = "account;debit;credit\r\n1000;1000,00;\r\n2900;;1000,00\r\n";
    let id = job(
        &pool,
        &dir,
        Target::OpeningBalance,
        "o.csv",
        file,
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(tested.status, "tested");
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM opening_balance_lines").await,
        0,
        "a test writes nothing"
    );
    let done = run(&pool, &dir, id, true).await;
    assert_eq!(done.status, "done");
    let lines: Vec<(String, bigdecimal::BigDecimal, bigdecimal::BigDecimal)> = sqlx::query_as(
        "SELECT a.code, l.debit, l.credit FROM opening_balance_lines l
         JOIN accounting_accounts a ON a.id = l.account_id ORDER BY a.code",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        lines,
        [
            ("100000".to_string(), m("0"), m("1000")),
            ("550000".to_string(), m("1000"), m("0"))
        ]
    );
    let status: String = sqlx::query_scalar("SELECT status FROM opening_balances")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        status, "draft",
        "posting stays on the opening balance screen"
    );
    let again = import(&pool, &dir, Target::OpeningBalance, "o.csv", file).await;
    assert_eq!(count(&again.summary, "unchanged"), 2);
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM opening_balance_lines").await,
        2
    );
}

#[tokio::test]
#[ignore]
async fn open_items_go_on_receivable_and_payable() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let file = "kind;contact;document_number;document_date;due_date;amount\r\n\
out_invoice;BE0000000097;VF/2026/0042;15/01/2026;15/02/2026;1210,00\r\n\
in_invoice;Zonnebloem Proef BV;AF-77;01/01/2026;31/01/2026;500,00\r\n";
    let done = import(&pool, &dir, Target::OpenItems, "open.csv", file).await;
    assert_eq!(count(&done.summary, "created"), 2);
    assert_eq!(
        count(&done.summary, "warnings"),
        1,
        "open items alone do not balance"
    );
    let lines: Vec<(
        String,
        String,
        bigdecimal::BigDecimal,
        bigdecimal::BigDecimal,
    )> = sqlx::query_as(
        "SELECT a.code, l.document_number, l.debit, l.credit FROM opening_balance_lines l
         JOIN accounting_accounts a ON a.id = l.account_id ORDER BY a.code",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (lines[0].0.as_str(), lines[0].1.as_str()),
        ("400000", "VF/2026/0042")
    );
    assert_eq!(lines[0].2, m("1210"));
    assert_eq!(
        (lines[1].0.as_str(), lines[1].1.as_str()),
        ("440000", "AF-77")
    );
    assert_eq!(lines[1].3, m("500"));
}

#[tokio::test]
#[ignore]
async fn signed_open_amounts_take_the_side_of_their_kind() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    // As Odoo's amount_residual_signed: a customer credit note and a
    // supplier invoice are negative, and both are credits.
    let file = "kind;contact;document_number;amount\r\n\
out_refund;BE0000000097;VC/2026/0003;-121,00\r\n\
in_invoice;BE0000000097;AF-78;-60,50\r\n\
in_refund;BE0000000097;AC-2;10,00\r\n";
    import(&pool, &dir, Target::OpenItems, "signed.csv", file).await;
    let lines: Vec<(
        String,
        String,
        bigdecimal::BigDecimal,
        bigdecimal::BigDecimal,
    )> = sqlx::query_as(
        "SELECT a.code, l.document_number, l.debit, l.credit FROM opening_balance_lines l
             JOIN accounting_accounts a ON a.id = l.account_id ORDER BY l.document_number",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        lines,
        [
            ("440000".to_string(), "AC-2".to_string(), m("10"), m("0")),
            ("440000".to_string(), "AF-78".to_string(), m("0"), m("60.5")),
            (
                "400000".to_string(),
                "VC/2026/0003".to_string(),
                m("0"),
                m("121")
            ),
        ]
    );
    // A negative customer invoice contradicts its kind.
    let id = job(
        &pool,
        &dir,
        Target::OpenItems,
        "bad.csv",
        "kind;contact;document_number;amount\r\nout_invoice;BE0000000097;VF-9;-5,00\r\n",
        Options::default(),
    )
    .await;
    assert_eq!(run(&pool, &dir, id, false).await.status, "invalid");
    let errors = repository::errors(&pool, id, 9).await.unwrap();
    assert!(
        errors.iter().any(|e| e.row_number == 1
            && e.field.as_deref() == Some("amount")
            && e.message == crate::messages::SIGN_CONFLICT),
        "{errors:?}"
    );
}

#[tokio::test]
#[ignore]
async fn a_line_twice_in_one_file_is_refused() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let id = job(
        &pool,
        &dir,
        Target::OpeningBalance,
        "dubbel.csv",
        "account;debit;credit\r\n550000;100,00;\r\n550000;100,00;\r\n100000;;200,00\r\n",
        Options::default(),
    )
    .await;
    assert_eq!(run(&pool, &dir, id, false).await.status, "invalid");
    let errors = repository::errors(&pool, id, 9).await.unwrap();
    assert_eq!(
        errors
            .iter()
            .map(|e| (e.row_number, e.message.clone()))
            .collect::<Vec<_>>(),
        [
            (0, fill(crate::messages::OPENING_UNBALANCED, &["-100.00"])),
            (2, fill(crate::messages::DUPLICATE_IN_FILE, &["1"])),
        ]
    );
}

#[tokio::test]
#[ignore]
async fn two_sources_never_update_each_others_records() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let file = "external_id;name\r\nk1;Anemoon Proef\r\n";
    for (source, created) in [("oud pakket", 1), ("oud pakket", 0), ("webwinkel", 1)] {
        let id = job_from(
            &pool,
            &dir,
            Target::Contacts,
            "k.csv",
            file,
            Options::default(),
            source,
        )
        .await;
        run(&pool, &dir, id, false).await;
        let done = run(&pool, &dir, id, true).await;
        assert_eq!(done.status, "done");
        assert_eq!(count(&done.summary, "created"), created, "{source}");
    }
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Anemoon Proef'"
        )
        .await,
        2
    );
}

#[tokio::test]
#[ignore]
async fn a_unit_of_a_failed_row_is_made_again_by_the_next_row() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    // The first row makes the unit "doos", then fails (its external id is
    // too long to keep): its savepoint takes the unit away again.
    let long = "x".repeat(300);
    let file = format!(
        "external_id;name;unit;sale_price\r\n{long};Schroef;doos;1,00\r\nm2;Moer M6;doos;2,00\r\n"
    );
    let id = job(
        &pool,
        &dir,
        Target::Products,
        "p.csv",
        &file,
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(tested.status, "invalid");
    let errors = repository::errors(&pool, id, 9).await.unwrap();
    assert_eq!(
        errors.iter().map(|e| e.row_number).collect::<Vec<_>>(),
        [1],
        "{errors:?}"
    );
}

#[cfg(feature = "stock-valuation")]
#[tokio::test]
#[ignore]
async fn stock_on_hand_before_the_start_is_refused() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    start_valuation(&pool).await;
    // Bout has 4 in stock from a movement before the start.
    sqlx::raw_sql(
        "INSERT INTO inventory (id, product_id, warehouse_id, currency_code, created_by_id) VALUES
          ('00000000-0000-0000-0000-0000000001a1', '00000000-0000-0000-0000-0000000000a1',
           '00000000-0000-0000-0000-0000000000e1', 'EUR', '00000000-0000-0000-0000-000000000001');
         INSERT INTO inventory_movements (inventory_id, movement_type, quantity, unit_price, tax_id,
                                          movement_date, created_by_id) VALUES
          ('00000000-0000-0000-0000-0000000001a1', 'in', 4, 2, '00000000-0000-0000-0000-000000000021',
           date_trunc('year', now()) - interval '10 days', '00000000-0000-0000-0000-000000000001');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let id = job(
        &pool,
        &dir,
        Target::Stock,
        "v.csv",
        "product;quantity;unit_cost\r\nBout;10;2,50\r\nMoer;5;1,00\r\n",
        Options::default(),
    )
    .await;
    assert_eq!(run(&pool, &dir, id, false).await.status, "invalid");
    let errors = repository::errors(&pool, id, 9).await.unwrap();
    assert_eq!(
        errors
            .iter()
            .map(|e| (e.row_number, e.message.as_str(), e.value.as_deref()))
            .collect::<Vec<_>>(),
        [(1, crate::messages::STOCK_ON_HAND, Some("4"))]
    );
}

#[cfg(feature = "stock-valuation")]
async fn start_valuation(pool: &PgPool) {
    use chrono::Datelike;
    use obvia_stock_valuation::dto::{CategoryInput, SettingsInput};
    use obvia_stock_valuation::repository as valuation;
    let mut conn = pool.acquire().await.unwrap();
    let today = chrono::Utc::now().date_naive();
    valuation::save_settings(
        &mut conn,
        &SettingsInput {
            start_date: chrono::NaiveDate::from_ymd_opt(today.year(), 1, 1),
            journal_id: Some(DIV),
        },
        USER,
    )
    .await
    .unwrap();
    let default = valuation::categories(&mut conn).await.unwrap()[0].clone();
    valuation::save_category(
        &mut conn,
        &CategoryInput {
            id: Some(default.id),
            name: "Alles".into(),
            cost_method: "fifo".into(),
            valuation: "perpetual".into(),
            stock_account_id: Some(Uuid::from_u128(0x340000)),
            input_account_id: Some(Uuid::from_u128(0x604000)),
            output_account_id: Some(Uuid::from_u128(0x609400)),
            is_default: true,
        },
        USER,
    )
    .await
    .unwrap();
}

#[cfg(feature = "stock-valuation")]
#[tokio::test]
#[ignore]
async fn stock_gets_opening_fifo_layers() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    start_valuation(&pool).await;
    let file =
        "product;warehouse;quantity;unit_cost\r\nBout;Hoofdmagazijn;10;2,50\r\nMoer;;5;1,00\r\n";
    let id = job(
        &pool,
        &dir,
        Target::Stock,
        "voorraad.csv",
        file,
        Options::default(),
    )
    .await;
    let tested = run(&pool, &dir, id, false).await;
    assert_eq!(
        tested.status,
        "tested",
        "{:?}",
        repository::errors(&pool, id, 50).await.unwrap()
    );
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM stock_valuation_layers").await,
        0
    );
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM inventory_movements").await,
        0
    );
    let done = run(&pool, &dir, id, true).await;
    assert_eq!(
        done.status,
        "done",
        "{:?}",
        repository::errors(&pool, id, 50).await.unwrap()
    );
    let layers: Vec<(Uuid, bigdecimal::BigDecimal, bigdecimal::BigDecimal)> = sqlx::query_as(
        "SELECT product_id, quantity, unit_cost FROM stock_valuation_layers WHERE kind = 'opening' ORDER BY product_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(layers.len(), 2);
    assert_eq!(
        (
            layers[0].0,
            layers[0].1.normalized(),
            layers[0].2.normalized()
        ),
        (BOUT, m("10"), m("2.5"))
    );
    assert_eq!(layers[1].0, MOER);
    let on_hand: bigdecimal::BigDecimal =
        sqlx::query_scalar("SELECT quantity_on_hand FROM inventory WHERE product_id = $1")
            .bind(BOUT)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(on_hand.normalized(), m("10"));
    let before_start: bool = sqlx::query_scalar(
        "SELECT bool_and(m.movement_date::date < s.start_date) FROM inventory_movements m, stock_valuation_settings s",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        before_start,
        "the valuation run leaves the opening movements alone"
    );
    // The same file again: unchanged; another quantity: refused.
    let again = import(&pool, &dir, Target::Stock, "voorraad.csv", file).await;
    assert_eq!(count(&again.summary, "unchanged"), 2);
    let id = job(
        &pool,
        &dir,
        Target::Stock,
        "v.csv",
        &file.replace(";10;", ";12;"),
        Options::default(),
    )
    .await;
    assert_eq!(run(&pool, &dir, id, false).await.status, "invalid");
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM stock_valuation_layers").await,
        2
    );
}

#[cfg(feature = "ubl")]
const UBL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
 xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
 xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
 <cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0</cbc:CustomizationID>
 <cbc:ProfileID>urn:fdc:peppol.eu:2017:poacc:billing:01:1.0</cbc:ProfileID>
 <cbc:ID>MP-2026-001</cbc:ID>
 <cbc:IssueDate>2026-01-10</cbc:IssueDate>
 <cbc:DueDate>2026-02-09</cbc:DueDate>
 <cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>
 <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
 <cac:AccountingSupplierParty><cac:Party>
  <cbc:EndpointID schemeID="0208">0000000196</cbc:EndpointID>
  <cac:PostalAddress><cbc:StreetName>Kerkstraat 1</cbc:StreetName><cbc:CityName>Gent</cbc:CityName><cbc:PostalZone>9000</cbc:PostalZone><cac:Country><cbc:IdentificationCode>BE</cbc:IdentificationCode></cac:Country></cac:PostalAddress>
  <cac:PartyTaxScheme><cbc:CompanyID>BE0000000196</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>
  <cac:PartyLegalEntity><cbc:RegistrationName>Margriet Proef BV</cbc:RegistrationName></cac:PartyLegalEntity>
 </cac:Party></cac:AccountingSupplierParty>
 <cac:AccountingCustomerParty><cac:Party>
  <cbc:EndpointID schemeID="0208">0000000097</cbc:EndpointID>
  <cac:PartyLegalEntity><cbc:RegistrationName>Proefbedrijf</cbc:RegistrationName></cac:PartyLegalEntity>
 </cac:Party></cac:AccountingCustomerParty>
 <cac:TaxTotal><cbc:TaxAmount currencyID="EUR">21.00</cbc:TaxAmount>
  <cac:TaxSubtotal><cbc:TaxableAmount currencyID="EUR">100.00</cbc:TaxableAmount><cbc:TaxAmount currencyID="EUR">21.00</cbc:TaxAmount>
   <cac:TaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>21</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory></cac:TaxSubtotal>
 </cac:TaxTotal>
 <cac:LegalMonetaryTotal>
  <cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount>
  <cbc:TaxExclusiveAmount currencyID="EUR">100.00</cbc:TaxExclusiveAmount>
  <cbc:TaxInclusiveAmount currencyID="EUR">121.00</cbc:TaxInclusiveAmount>
  <cbc:PayableAmount currencyID="EUR">121.00</cbc:PayableAmount>
 </cac:LegalMonetaryTotal>
 <cac:InvoiceLine><cbc:ID>1</cbc:ID><cbc:InvoicedQuantity unitCode="C62">4</cbc:InvoicedQuantity>
  <cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount>
  <cac:Item><cbc:Name>Zaaigoed</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>21</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item>
  <cac:Price><cbc:PriceAmount currencyID="EUR">25.00</cbc:PriceAmount></cac:Price>
 </cac:InvoiceLine>
</Invoice>
"#;

#[cfg(feature = "ubl")]
#[tokio::test]
#[ignore]
async fn a_ubl_invoice_becomes_a_draft_purchase_invoice_once() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let done = import(&pool, &dir, Target::Ubl, "MP-2026-001.xml", UBL).await;
    assert_eq!(count(&done.summary, "created"), 1);
    let (status, supplier, number): (String, String, String) = sqlx::query_as(
        "SELECT p.status, c.name, p.supplier_number FROM purchase_invoices p JOIN customers c ON c.id = p.supplier_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), supplier.as_str(), number.as_str()),
        ("draft", "Margriet Proef BV", "MP-2026-001")
    );
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM purchase_invoice_attachments").await,
        1,
        "the XML is kept"
    );
    assert_eq!(scalar(&pool, "SELECT count(*) FROM peppol_documents WHERE provider = 'upload' AND status = 'imported'").await, 1);
    let again = import(&pool, &dir, Target::Ubl, "MP-2026-001.xml", UBL).await;
    assert_eq!(count(&again.summary, "unchanged"), 1);
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM purchase_invoices").await,
        1
    );
}

#[tokio::test]
#[ignore]
async fn interrupted_jobs_fail_and_files_of_no_job_go() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let id = job(
        &pool,
        &dir,
        Target::Contacts,
        "c.csv",
        CONTACTS,
        Options::default(),
    )
    .await;
    assert_eq!(
        repository::start(&pool, id, false, USER).await.unwrap(),
        Start::Started
    );
    let other = job(
        &pool,
        &dir,
        Target::Contacts,
        "d.csv",
        CONTACTS,
        Options::default(),
    )
    .await;
    assert_eq!(
        repository::start(&pool, other, false, USER).await.unwrap(),
        Start::Busy,
        "one at a time"
    );
    sqlx::query("UPDATE import_jobs SET heartbeat_at = now() - interval '1 hour' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let stray = source::company_dir(&dir, TENANT).join("stray.csv");
    std::fs::write(&stray, "x").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&stray)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - 2 * repository::STRAY_AFTER)
        .unwrap();
    // An upload in progress while the other job runs: its part file and
    // the file it is being read into have no job row yet.
    let uploading = Uuid::now_v7();
    let part = source::job_path(&dir, TENANT, uploading, "part");
    let read_into = source::job_path(&dir, TENANT, uploading, "csv");
    std::fs::write(&part, "x").unwrap();
    std::fs::write(&read_into, "x").unwrap();
    repository::clean_up(&pool, &dir, TENANT, 7).await.unwrap();
    assert!(
        part.exists() && read_into.exists(),
        "an upload in progress keeps its files"
    );
    let job = repository::get(&pool, id).await.unwrap().unwrap();
    assert_eq!(
        (job.status.as_str(), job.error.as_deref()),
        ("invalid", Some(crate::messages::INTERRUPTED))
    );
    assert!(!stray.exists());
    assert!(source::job_path(&dir, TENANT, other, "csv").exists());
    assert!(
        repository::delete(&pool, &dir, TENANT, other, USER)
            .await
            .unwrap()
    );
    assert!(!source::job_path(&dir, TENANT, other, "csv").exists());
    let _ = std::fs::remove_dir_all(&*dir);
}

/// The example files of `docs/migration.md` import cleanly, in the
/// order the guide gives.
#[tokio::test]
#[ignore]
async fn the_example_files_import_in_order() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    #[cfg(feature = "stock-valuation")]
    start_valuation(&pool).await;
    for (target, name, content) in crate::mapping::tests::EXAMPLES {
        if !target.built() {
            continue;
        }
        let done = import(&pool, &dir, *target, name, content).await;
        let rows = content.lines().count() as u64 - 1;
        assert_eq!(
            count(&done.summary, "created") + count(&done.summary, "updated"),
            rows,
            "{name}: {:?}",
            done.summary
        );
    }
    // Zonnebloem was there (same VAT number): updated, not doubled.
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Zonnebloem Proef BV'"
        )
        .await,
        1
    );
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM opening_balance_lines").await,
        5
    );
}

#[tokio::test]
#[ignore]
async fn the_down_migration_works_after_use() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    import(&pool, &dir, Target::Contacts, "relaties.csv", CONTACTS).await;
    let named = job_from(
        &pool,
        &dir,
        Target::Contacts,
        "b.csv",
        "external_id;name\r\nb1;Anemoon Proef\r\n",
        Options::default(),
        "bron b",
    )
    .await;
    run(&pool, &dir, named, false).await;
    assert_eq!(run(&pool, &dir, named, true).await.status, "done");
    sqlx::raw_sql(include_str!(
        "../../../migrations/tenant/20261230100000_data_import_sources.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../migrations/tenant/20261230090000_data_import.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM pg_tables WHERE tablename IN ('import_jobs', 'external_ids')"
        )
        .await,
        0
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM company_modules WHERE module = 'data_import'"
        )
        .await,
        0
    );
    // The imported records stay; the audit log takes no data_import entry.
    assert!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Tulp Proef NV'"
        )
        .await
            == 1
    );
    assert!(
        sqlx::query("INSERT INTO access_audit (actor_user_id, actor_kind, event, detail) VALUES ($1, 'user', 'data_import', '{}')")
            .bind(USER)
            .execute(&pool)
            .await
            .is_err()
    );
    for up in [
        include_str!("../../../migrations/tenant/20261230090000_data_import.up.sql"),
        include_str!("../../../migrations/tenant/20261230100000_data_import_sources.up.sql"),
    ] {
        sqlx::raw_sql(up).execute(&pool).await.unwrap();
    }
    assert_eq!(scalar(&pool, "SELECT count(*) FROM import_jobs").await, 0);
    let _ = std::fs::remove_dir_all(&*dir);
}

#[tokio::test]
#[ignore]
async fn odoo_contacts_are_fetched_and_imported_by_their_odoo_ids() {
    let Some((pool, dir)) = setup().await else {
        return;
    };
    let (url, exported) = crate::odoo::tests::fake_odoo_switch().await;
    let saved = crate::odoo::save(
        &pool,
        &crate::odoo::SaveConnection {
            id: None,
            name: "Oude Odoo".into(),
            url: url.clone(),
            database: "proef".into(),
            login: "admin@example.com".into(),
            api_key: crate::odoo::tests::KEY.into(),
        },
        USER,
    )
    .await
    .unwrap()
    .unwrap();
    let config = obvia::common::config::MigrationConfig {
        upload_dir: dir.clone(),
        allow_local_odoo: true,
        ..Default::default()
    };
    for round in 0..3 {
        // Before the third fetch an export in Odoo gave Tulp (no VAT
        // number) an XML id: found by its Odoo id, not made again.
        exported.store(round == 2, std::sync::atomic::Ordering::SeqCst);
        let connection = crate::odoo::open(&pool, saved).await.unwrap().unwrap();
        let id = Uuid::now_v7();
        let new = NewJob {
            target: "contacts".into(),
            source: "odoo",
            source_system: "odoo".into(),
            source_name: crate::odoo::source_name(&url, "proef"),
            status: "fetching",
            file_name: "odoo-res.partner.csv".into(),
            file_format: "csv".into(),
            file_size: 0,
            file_sha256: None,
            options: Options {
                separator: ",".into(),
                decimal: ".".into(),
                dates: crate::values::DateOrder::Ymd,
                ..Options::default()
            },
            columns: Vec::new(),
            preview: Vec::new(),
            row_count: None,
            mapping: Default::default(),
            odoo_connection_id: Some(saved),
            odoo_model: Some("res.partner".into()),
        };
        repository::insert(&pool, id, &new, USER).await.unwrap();
        crate::handler::fetch_into_job(
            Arc::new(pool.clone()),
            config.clone(),
            TENANT,
            id,
            connection,
            Target::Contacts,
            None,
        )
        .await;
        let fetched = repository::get(&pool, id).await.unwrap().unwrap();
        assert_eq!(
            (fetched.status.as_str(), fetched.row_count),
            ("uploaded", Some(2)),
            "{:?}",
            fetched.error
        );
        assert_eq!(
            run(&pool, &dir, id, false).await.status,
            "tested",
            "{:?}",
            repository::errors(&pool, id, 9).await.unwrap()
        );
        let done = run(&pool, &dir, id, true).await;
        assert_eq!(done.status, "done");
        if round == 0 {
            // Zonnebloem exists (by VAT number); Tulp is new.
            assert_eq!(
                (
                    count(&done.summary, "updated"),
                    count(&done.summary, "created")
                ),
                (1, 1)
            );
        } else {
            assert_eq!(count(&done.summary, "unchanged"), 2);
            assert_eq!(count(&done.summary, "created"), 0);
        }
    }
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM customers WHERE name = 'Tulp Proef NV'"
        )
        .await,
        1
    );
    let ids: Vec<(String, String, Option<i64>)> = sqlx::query_as(
        "SELECT source_id, source_name, odoo_id FROM external_ids WHERE source_system = 'odoo' ORDER BY source_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let name = crate::odoo::source_name(&url, "proef");
    assert_eq!(
        ids,
        [
            (
                "__export__.res_partner_7_abc".to_string(),
                name.clone(),
                Some(7)
            ),
            ("__export__.res_partner_8_def".to_string(), name, Some(8)),
        ]
    );
    // A changed address keeps no key: it must be given again.
    assert_eq!(
        crate::odoo::save(
            &pool,
            &crate::odoo::SaveConnection {
                id: Some(saved),
                name: "Oude Odoo".into(),
                url: "https://odoo.elders.example".into(),
                database: "proef".into(),
                login: "admin@example.com".into(),
                api_key: String::new(),
            },
            USER,
        )
        .await
        .unwrap(),
        Err(crate::messages::ODOO_KEY_AGAIN)
    );
    // The name alone may change without it.
    assert_eq!(
        crate::odoo::save(
            &pool,
            &crate::odoo::SaveConnection {
                id: Some(saved),
                name: "Odoo van vroeger".into(),
                url: url.clone(),
                database: "proef".into(),
                login: "admin@example.com".into(),
                api_key: String::new(),
            },
            USER,
        )
        .await
        .unwrap(),
        Ok(saved)
    );
    let _ = std::fs::remove_dir_all(&*dir);
}
