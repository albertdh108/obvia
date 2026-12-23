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

//! The follow-up and the partner reports on a real database, with real
//! invoices, credit notes, bank statements and an opening item. Needs a
//! scratch database with all tenant migrations and nothing else
//! (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test followup::db_tests -- --ignored
//!
//! Each test commits; recreate the scratch database before running again.
//! The flow (a level per run, a partial payment leaving the rest to the
//! next level, nothing more once paid, an automatic run not sending twice)
//! follows OCA's `test_multi_credit_control_run` and `test_credit_control_run`
//! (account_credit_control, AGPL-3.0).

use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::accounting_reports::repository::AccountingReportsRepository;
use crate::tenant::bank_statements::repository::{
    AllocateOutcome, AllocationRequest, AllocationTarget, BankStatementsRepository, PostOutcome,
};
use crate::tenant::followup::jobs;
use crate::tenant::followup::levels::Status;
use crate::tenant::followup::repository::{self as repo, Actor, Channel};
use crate::tenant::invoices::repository::{FinalizeOutcome, InvoicesRepository};
use crate::tenant::partner_reports::model::Side;
use crate::tenant::partner_reports::repository as reports;
use crate::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use pretty_assertions::assert_eq;
use sqlx::{PgConnection, PgPool};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";
const YEAR: Uuid = Uuid::from_u128(0xf2026);
const BANK: Uuid = Uuid::from_u128(0xb);
const KLANT: Uuid = Uuid::from_u128(0xc0001);
const PARTICULIER: Uuid = Uuid::from_u128(0xc0002);
const UIT: Uuid = Uuid::from_u128(0xc0003);
const LEVERANCIER: Uuid = Uuid::from_u128(0xc0004);
const OUD: Uuid = Uuid::from_u128(0xc0005);

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a100', '100000', 'Kapitaal', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a400', '400000', 'Klanten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a411', '411000', 'Terug te vorderen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a499', '499', 'Wachtrekening', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a550', '550', 'Bank', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a604', '604000', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'VER', 'Verkopen', 'sale', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000c', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000e', 'OPE2', 'Opening', 'opening', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000b', 'BNK', 'Bank', 'financial', '00000000-0000-0000-0000-00000000a550',
  'BE71096123456769', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 sales_journal_id = '00000000-0000-0000-0000-00000000000a',
 purchase_journal_id = '00000000-0000-0000-0000-00000000000c',
 receivable_account_id = '00000000-0000-0000-0000-00000000a400',
 revenue_account_id = '00000000-0000-0000-0000-00000000a700',
 vat_account_id = '00000000-0000-0000-0000-00000000a451',
 payable_account_id = '00000000-0000-0000-0000-00000000a440',
 deductible_vat_account_id = '00000000-0000-0000-0000-00000000a411',
 iban = 'BE71096123456769';
INSERT INTO customers (id, name, status, customer_type, contact_name, vat_number, email, language, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant BV', 'active', 'legal', 'Jan', 'BE0987654394', 'klant@example.com', 'nl', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0002', 'Marie Dubois', 'active', 'natural', NULL, NULL, 'marie@example.com', 'fr', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0003', 'Betwist BV', 'active', 'legal', 'Piet', 'BE0111222376', 'betwist@example.com', 'nl', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0004', 'Leverancier NV', 'active', 'legal', 'Els', 'BE0222333403', NULL, 'nl', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0005', 'Oud BV', 'active', 'legal', 'Rik', NULL, NULL, 'nl', true, false, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
-- The opening balance from earlier software: Oud BV owes 500.00 since
-- 2025 (an opening item), against equity.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000e', '00000000-0000-0000-0000-0000000f2026', '2026-01-01', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit, customer_id) VALUES
 ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a400', 500, 0, '00000000-0000-0000-0000-0000000c0005'),
 ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a100', 0, 500, NULL);
UPDATE accounting_entries SET status = 'posted', number = 1, posted_at = now(),
    posted_by_id = '00000000-0000-0000-0000-000000000001', kind = 'opening_balance'
WHERE id = '00000000-0000-0000-0000-0000000e0001';
INSERT INTO opening_balances (id, fiscal_year_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ba001', '00000000-0000-0000-0000-0000000f2026', '00000000-0000-0000-0000-000000000001');
INSERT INTO opening_balance_lines (id, opening_balance_id, line_no, account_id, debit, customer_id, document_number) VALUES
 ('00000000-0000-0000-0000-0000000ba101', '00000000-0000-0000-0000-0000000ba001', 1, '00000000-0000-0000-0000-00000000a400', 500, '00000000-0000-0000-0000-0000000c0005', 'V-2025-9');
INSERT INTO opening_items (id, line_id, entry_id, account_id, customer_id, document_number, document_date,
    due_date, incoming, amount) VALUES
 ('00000000-0000-0000-0000-0000000d000a', '00000000-0000-0000-0000-0000000ba101', '00000000-0000-0000-0000-0000000e0001',
  '00000000-0000-0000-0000-00000000a400', '00000000-0000-0000-0000-0000000c0005', 'V-2025-9', '2025-11-30', '2025-12-31',
  true, 500.00);
"#;

fn sub() -> Uuid {
    Uuid::parse_str(USER).unwrap()
}

fn d(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn m(text: &str) -> BigDecimal {
    text.parse().unwrap()
}

async fn version(pool: &PgPool, table: &str, row: Uuid) -> DateTime<Utc> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT updated_at FROM {table} WHERE id = $1"
    )))
    .bind(row)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A final sales invoice (or credit note of `credited`) with one line at
/// 21% VAT.
async fn invoice(
    pool: &PgPool,
    customer: Uuid,
    credited: Option<Uuid>,
    date: &str,
    due: &str,
    net: &str,
) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language,
             credited_invoice_id, created_by_id)
         VALUES (CASE WHEN $3::uuid IS NULL THEN 'invoice' ELSE 'credit_note' END, $1,
             $4::date, $5::date, 'nl', $3, $2::uuid)
         RETURNING id",
    )
    .bind(customer)
    .bind(USER)
    .bind(credited)
    .bind(date)
    .bind(due)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id,
             net, vat_rate)
         VALUES ($1, 1, 'Line', 1, $2::numeric, '00000000-0000-0000-0000-000000000021',
             $2::numeric, 21)",
    )
    .bind(id)
    .bind(net)
    .execute(pool)
    .await
    .unwrap();
    let at = version(pool, "invoices", id).await;
    assert_eq!(
        InvoicesRepository::finalize(pool, id, at, sub())
            .await
            .unwrap(),
        FinalizeOutcome::Finalized
    );
    id
}

async fn purchase(pool: &PgPool, date: &str, net: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date,
             due_date, created_by_id)
         VALUES ('invoice', $1, 'F-77', $2::date, $2::date + 30, $3::uuid) RETURNING id",
    )
    .bind(LEVERANCIER)
    .bind(date)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity,
             unit_price, tax_id, vat_rate, expense_account_id, net)
         VALUES ($1, 1, 'Line', 1, $2::numeric, '00000000-0000-0000-0000-000000000021', 21,
             '00000000-0000-0000-0000-00000000a604', $2::numeric)",
    )
    .bind(id)
    .bind(net)
    .execute(pool)
    .await
    .unwrap();
    let at = version(pool, "purchase_invoices", id).await;
    assert_eq!(
        PurchaseInvoicesRepository::finalize(pool, id, at, sub())
            .await
            .unwrap(),
        FinalizeOutcome::Finalized
    );
    id
}

/// A bank statement on `date` with one incoming line of `amount`, matched
/// to the invoices, then posted.
async fn paid(pool: &PgPool, sequence: i32, date: &str, amount: &str, to: &[(Uuid, &str)]) {
    let statement: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ($1, $2, 2026, 0, $3::date, $4::numeric, $3::date, 'test.cod', $5::uuid)
         RETURNING id",
    )
    .bind(BANK)
    .bind(sequence)
    .bind(date)
    .bind(amount)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    let line: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount, counterparty_name)
         VALUES ($1, 1, $2::date, $3::numeric, 'Klant BV') RETURNING id",
    )
    .bind(statement)
    .bind(date)
    .bind(amount)
    .fetch_one(pool)
    .await
    .unwrap();
    let bank: &dyn BankStatementsRepository = pool;
    for (invoice, part) in to {
        let outcome = bank
            .allocate(
                AllocationRequest {
                    line_id: line,
                    target: AllocationTarget::Invoice(*invoice),
                    amount: m(part),
                },
                sub(),
            )
            .await
            .unwrap();
        assert!(
            matches!(outcome, AllocateOutcome::Allocated(_)),
            "{outcome:?}"
        );
    }
    let at = version(pool, "bank_statements", statement).await;
    assert_eq!(
        bank.post(statement, at, sub()).await.unwrap(),
        PostOutcome::Posted
    );
}

/// A manual entry: `amount` on the customer's receivable against revenue.
async fn manual(pool: &PgPool, date: &str, customer: Uuid, amount: &str) {
    let entry: Uuid = sqlx::query_scalar(
        "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000d', $1, $2::date, 'Correctie', $3::uuid)
         RETURNING id",
    )
    .bind(YEAR)
    .bind(date)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit, customer_id) VALUES
         ($1, 1, '00000000-0000-0000-0000-00000000a400', $2::numeric, 0, $3),
         ($1, 2, '00000000-0000-0000-0000-00000000a700', 0, $2::numeric, NULL)",
    )
    .bind(entry)
    .bind(amount)
    .bind(customer)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE accounting_entries SET status = 'posted', number = 1, posted_at = now(),
             posted_by_id = $2::uuid WHERE id = $1",
    )
    .bind(entry)
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
}

/// The balance of the receivable (400) or payable (440) accounts in the
/// trial balance up to `date`, in the sign of the report.
async fn trial_balance(pool: &PgPool, prefix: &str, date: &str) -> BigDecimal {
    let rows = AccountingReportsRepository::trial_balance(pool, YEAR, Some(d(date)))
        .await
        .unwrap();
    let total: BigDecimal = rows
        .iter()
        .filter(|r| r.account_code.starts_with(prefix))
        .map(|r| &r.debit - &r.credit)
        .sum();
    if prefix == "440" { -total } else { total }
}

async fn status_of(conn: &mut PgConnection, customer: Uuid, today: NaiveDate) -> Option<Status> {
    repo::overview(conn, today, Some("all"))
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.customer_id == customer)
        .map(|c| c.status)
}

fn rule_of<T: std::fmt::Debug>(result: Result<T, E>) -> String {
    match result {
        Err(E::Rule(m)) | Err(E::Conflict(m)) => m.to_string(),
        other => panic!("expected a refusal: {other:?}"),
    }
}

async fn send(
    conn: &mut PgConnection,
    customer: Uuid,
    today: &str,
    only_due: bool,
) -> Result<Option<repo::Prepared>, E> {
    repo::prepare(
        conn,
        customer,
        Channel::Email,
        Some("klant@example.com".to_string()),
        Actor::User(sub()),
        d(today),
        only_due,
    )
    .await
}

/// Overdue invoice -> level 1 sent -> partial payment -> level 2 for the
/// rest -> payment -> no more reminders; with a credit note, an excluded
/// customer, the automatic run (twice: once sent) and the aged balances
/// equal to the trial balance on several dates, the partner ledger.
#[tokio::test]
#[ignore]
async fn follow_up_from_overdue_to_paid_and_the_aged_balance() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();

    // In date order: invoice numbers follow the dates.
    let a = invoice(&pool, KLANT, None, "2026-09-01", "2026-10-01", "100.00").await;
    invoice(&pool, UIT, None, "2026-09-01", "2026-10-01", "50.00").await;
    let b = invoice(&pool, KLANT, None, "2026-09-10", "2026-10-01", "200.00").await;
    // A credit note of half of B: 121.00 of B stays open.
    invoice(&pool, KLANT, Some(b), "2026-09-15", "2026-09-15", "100.00").await;
    invoice(
        &pool,
        PARTICULIER,
        None,
        "2026-10-31",
        "2026-11-30",
        "80.00",
    )
    .await;
    purchase(&pool, "2026-09-05", "300.00").await;

    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;

    // 20 October: 19 days late, the first level (15 days) is due.
    let day1 = d("2026-10-20");
    assert_eq!(status_of(conn, KLANT, day1).await, Some(Status::Action));
    assert_eq!(status_of(conn, PARTICULIER, day1).await, Some(Status::None));
    // Klant BV, Betwist BV and Oud BV (the opening item of 2025).
    assert_eq!(repo::count_due(conn, day1).await.unwrap(), 3);
    // Excluded (disputed): no longer counted nor sent automatically.
    repo::exclude(conn, UIT, true, Some("Betwist".into()), sub())
        .await
        .unwrap();
    assert_eq!(status_of(conn, UIT, day1).await, Some(Status::Excluded));
    assert_eq!(repo::count_due(conn, day1).await.unwrap(), 2);

    let first = send(conn, KLANT, "2026-10-20", false)
        .await
        .unwrap()
        .unwrap();
    assert!(first.advanced);
    assert_eq!(first.letter.level_sequence, 1);
    assert_eq!(first.letter.language, "nl");
    let open: Vec<String> = first
        .letter
        .items
        .iter()
        .map(|i| i.open_amount.with_scale(2).to_string())
        .collect();
    assert_eq!(open, vec!["121.00", "121.00"]);
    assert_eq!(first.letter.total_open, m("242.00"));
    assert!(!first.letter.with_charges);
    // Nothing more is due today: the automatic way sends nothing, a manual
    // send repeats the level without reaching a new one.
    assert!(
        send(conn, KLANT, "2026-10-20", true)
            .await
            .unwrap()
            .is_none()
    );
    let again = send(conn, KLANT, "2026-10-20", false)
        .await
        .unwrap()
        .unwrap();
    assert!(!again.advanced);
    assert_eq!(again.letter.level_sequence, 1);
    assert_eq!(status_of(conn, KLANT, day1).await, Some(Status::Overdue));
    let detail = repo::customer(conn, KLANT, day1).await.unwrap();
    assert_eq!(detail.history.len(), 2);

    // Aged receivable on 22 October equals the trial balance: A 121, B
    // less its credit note 121, Betwist BV 60.50, the opening item 500.
    let aged = reports::aged(conn, Side::Receivable, d("2026-10-22"), None)
        .await
        .unwrap();
    assert_eq!(aged.total, m("802.50"));
    assert_eq!(aged.total, aged.ledger_total);
    assert_eq!(aged.total, trial_balance(&pool, "400", "2026-10-22").await);
    let oud = aged
        .partners
        .iter()
        .find(|p| p.customer_id == Some(OUD))
        .unwrap();
    assert_eq!(oud.buckets[5], m("500.00"));
    assert_eq!(oud.items[0].kind, "opening_item");

    // 25 October: 50.00 paid on A.
    paid(&pool, 1, "2026-10-25", "50.00", &[(a, "50.00")]).await;
    // 5 November: the second level (30 days, and 15 days after the first)
    // for the rest.
    let second = send(conn, KLANT, "2026-11-05", false)
        .await
        .unwrap()
        .unwrap();
    assert!(second.advanced);
    assert_eq!(second.letter.level_sequence, 2);
    assert_eq!(second.letter.total_open, m("192.00"));
    // The same level is never recorded twice for an invoice.
    let twice = send(conn, KLANT, "2026-11-05", true).await.unwrap();
    assert!(twice.is_none());

    // The aged balance before the payment does not see it.
    let before = reports::aged(conn, Side::Receivable, d("2026-10-24"), None)
        .await
        .unwrap();
    assert_eq!(before.total, m("802.50"));
    assert_eq!(
        before.total,
        trial_balance(&pool, "400", "2026-10-24").await
    );

    // 10 November: the rest paid; nothing more to remind.
    paid(
        &pool,
        2,
        "2026-11-10",
        "192.00",
        &[(a, "71.00"), (b, "121.00")],
    )
    .await;
    let day3 = d("2026-12-23");
    assert_eq!(status_of(conn, KLANT, day3).await, None);
    assert_eq!(
        rule_of(send(conn, KLANT, "2026-12-23", false).await),
        repo::NOTHING_OVERDUE
    );

    // The automatic follow-up: off by default, then on for the levels
    // marked automatic. Marie Dubois (23 days late) gets level 1, Betwist
    // BV only once it is included again; a second run sends nothing.
    let sent = Arc::new(AtomicUsize::new(0));
    let counter = sent.clone();
    let deliver = move |_to: String, _p: repo::Prepared| {
        let counter = counter.clone();
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok::<(), E>(())
        }
    };
    let run = jobs::run_company(&pool, day3, deliver.clone())
        .await
        .unwrap();
    assert_eq!(run.sent, 0);
    sqlx::query("UPDATE followup_settings SET automatic = true")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE followup_levels SET automatic = true")
        .execute(&pool)
        .await
        .unwrap();
    let run = jobs::run_company(&pool, day3, deliver.clone())
        .await
        .unwrap();
    assert_eq!(run.sent, 1);
    // Oud BV has no e-mail address: skipped, noted once a day.
    assert_eq!(run.skipped, 1);
    repo::exclude(conn, UIT, false, None, sub()).await.unwrap();
    let run = jobs::run_company(&pool, day3, deliver.clone())
        .await
        .unwrap();
    assert_eq!(run.sent, 1);
    let run = jobs::run_company(&pool, day3, deliver.clone())
        .await
        .unwrap();
    assert_eq!(run.sent, 0);
    assert_eq!(sent.load(Ordering::SeqCst), 2);
    let by_system: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM followup_communications WHERE actor_kind = 'system'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(by_system, 2);
    // A consumer's letter is in his language.
    let marie: String =
        sqlx::query_scalar("SELECT language FROM followup_communications WHERE customer_id = $1")
            .bind(PARTICULIER)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(marie, "fr");

    // A manual correction of 10.00 on Klant BV: an "other" item, so the
    // aged balance still equals the trial balance.
    manual(&pool, "2026-12-01", KLANT, "10.00").await;
    let aged = reports::aged(conn, Side::Receivable, day3, None)
        .await
        .unwrap();
    assert_eq!(aged.total, aged.ledger_total);
    assert_eq!(aged.total, trial_balance(&pool, "400", "2026-12-23").await);
    // Betwist BV 60.50, Marie Dubois 96.80, Oud BV 500, the correction 10.
    assert_eq!(aged.total, m("667.30"));
    let klant = aged
        .partners
        .iter()
        .find(|p| p.customer_id == Some(KLANT))
        .unwrap();
    assert_eq!(klant.items.len(), 1);
    assert_eq!(klant.items[0].kind, "other");
    assert_eq!(klant.items[0].days, 22);
    let uit = aged
        .partners
        .iter()
        .find(|p| p.customer_id == Some(UIT))
        .unwrap();
    assert_eq!(uit.buckets[3], m("60.50"));
    // One partner only.
    let one = reports::aged(conn, Side::Receivable, day3, Some(UIT))
        .await
        .unwrap();
    assert_eq!(one.partners.len(), 1);
    assert_eq!(one.total, m("60.50"));

    // Aged payable: the purchase invoice, equal to the trial balance.
    let payable = reports::aged(conn, Side::Payable, day3, None)
        .await
        .unwrap();
    assert_eq!(payable.total, m("363.00"));
    assert_eq!(
        payable.total,
        trial_balance(&pool, "440", "2026-12-23").await
    );

    // Partner ledger of Klant BV: invoices 121 + 242 + correction 10,
    // credit note 121 and payments 50 + 192.
    let ledger = reports::partner_ledger(
        conn,
        Side::Receivable,
        d("2026-01-01"),
        d("2026-12-31"),
        Some(KLANT),
    )
    .await
    .unwrap();
    assert_eq!(ledger.partners.len(), 1);
    let p = &ledger.partners[0];
    assert_eq!(p.opening, m("0"));
    assert_eq!(p.debit, m("373.00"));
    assert_eq!(p.credit, m("363.00"));
    assert_eq!(p.closing, m("10.00"));
    // A, B, the credit note, the correction, a line per matched invoice.
    assert_eq!(p.lines.len(), 7);
    assert_eq!(p.lines.last().unwrap().balance, m("10.00"));
    // From November on, the opening balance carries what came before.
    let november = reports::partner_ledger(
        conn,
        Side::Receivable,
        d("2026-11-01"),
        d("2026-12-31"),
        Some(KLANT),
    )
    .await
    .unwrap();
    assert_eq!(november.partners[0].opening, m("192.00"));
    assert_eq!(november.partners[0].closing, m("10.00"));
    // The whole ledger closes on the trial balance.
    let all = reports::partner_ledger(
        conn,
        Side::Receivable,
        d("2026-01-01"),
        d("2026-12-23"),
        None,
    )
    .await
    .unwrap();
    assert_eq!(all.closing, trial_balance(&pool, "400", "2026-12-23").await);
}

/// A disputed invoice (blocked) is left out of the letter while the
/// others of the customer are reminded; amounts below the tolerance are
/// not reminded (OCA `test_credit_control_run` tolerance).
#[tokio::test]
#[ignore]
async fn blocked_items_and_the_tolerance() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let a = invoice(&pool, KLANT, None, "2026-09-01", "2026-10-01", "100.00").await;
    let b = invoice(&pool, KLANT, None, "2026-09-02", "2026-10-01", "50.00").await;
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    repo::block(conn, "invoice", b, true, "Betwist".into(), sub())
        .await
        .unwrap();
    let letter = send(conn, KLANT, "2026-10-20", false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(letter.letter.items.len(), 1);
    assert_eq!(letter.letter.total_open, m("121.00"));
    // Paid but 0.05: below the tolerance of 0.10, nothing to remind.
    paid(&pool, 1, "2026-10-25", "120.95", &[(a, "120.95")]).await;
    repo::block(conn, "invoice", b, false, String::new(), sub())
        .await
        .unwrap();
    let detail = repo::customer(conn, KLANT, d("2026-11-05")).await.unwrap();
    assert_eq!(detail.summary.level_due, Some(1));
    let letter = send(conn, KLANT, "2026-11-05", false)
        .await
        .unwrap()
        .unwrap();
    let numbers: Vec<&BigDecimal> = letter.letter.items.iter().map(|i| &i.open_amount).collect();
    assert_eq!(numbers, vec![&m("60.50")]);
}
