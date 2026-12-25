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

//! Payments on a real database. Needs a scratch database with all tenant
//! migrations and nothing else (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test payments::db_tests -- --ignored
//!
//! Each test commits; recreate the scratch database before running again.
//! The amounts and numbers of the grouped batch are those of OCA's
//! `test_sct` (account_banking_sepa_credit_transfer, AGPL-3.0).

use crate::repository::{self as repo, *};
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use obvia::countries::be::Belgium;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::bank_statements::repository::{BankStatementsRepository, auto_match};
use pretty_assertions::assert_eq;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

const U1: Uuid = Uuid::from_u128(1);
const U2: Uuid = Uuid::from_u128(2);
const U3: Uuid = Uuid::from_u128(3);
const JOURNAL: Uuid = Uuid::from_u128(0xb);
const JOURNAL2: Uuid = Uuid::from_u128(0xd);
const AGROLAIT: Uuid = Uuid::from_u128(0xc00a);
const C2C: Uuid = Uuid::from_u128(0xc00b);
const IBAN_A: &str = "BE68539007547034";
const IBAN_B: &str = "BE62510007547061";

/// Two users, a bank journal with an IBAN, two vendors with IBAN (not yet
/// trusted) and final bills (guard off for the inserts: only their open
/// amounts matter): Agrolait F1341 42.00, F1342 12.00 with credit note
/// A1301 5.00, F1300 30.00 paid with a credit note R1300 10.00 still open;
/// C2C I1642 11.00 and I1643 41.00.
const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'one@example.com', 'Ann', 'Een'),
 ('00000000-0000-0000-0000-000000000002', 'two@example.com', 'Bob', 'Twee'),
 ('00000000-0000-0000-0000-000000000003', 'three@example.com', 'Cid', 'Drie');
UPDATE owner_profile SET name = 'Obvia Test BV';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000a0440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000a0550', '550', 'Bank', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000b', 'BNK', 'Bank', 'financial', '00000000-0000-0000-0000-0000000a0550',
  'BE71096123456769', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000d', 'BNK2', 'Bank 2', 'financial', '00000000-0000-0000-0000-0000000a0550',
  'BE84000000005959', '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, iban, is_customer, is_supplier, payment_method, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000c00a', 'Agrolait', 'active', 'company', 'BE68 5390 0754 7034', false, true, 'sepa_ct', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000c00b', 'Camptocamp', 'active', 'company', 'BE62510007547061', false, true, 'sepa_ct', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
SELECT ('00000000-0000-0000-0000-0000000e000' || n)::uuid, '00000000-0000-0000-0000-00000000000a',
       '00000000-0000-0000-0000-0000000f2026', '2026-01-20', '00000000-0000-0000-0000-000000000001'
FROM generate_series(1, 9) n;
ALTER TABLE purchase_invoices DISABLE TRIGGER purchase_invoices_guard;
INSERT INTO purchase_invoices (id, kind, status, supplier_id, supplier_number, invoice_date, due_date, number, year,
    journal_entry_id, finalized_at, supplier, total, total_net, total_vat, total_deductible_vat, created_by_id,
    credited_invoice_id) VALUES
 ('00000000-0000-0000-0000-0000000d0001', 'invoice', 'final', '00000000-0000-0000-0000-00000000c00a', 'F1341',
  '2026-01-20', '2026-02-20', 1, 2026, '00000000-0000-0000-0000-0000000e0001', now(), '{"name": "Agrolait"}',
  42, 42, 0, 0, '00000000-0000-0000-0000-000000000001', NULL),
 ('00000000-0000-0000-0000-0000000d0002', 'invoice', 'final', '00000000-0000-0000-0000-00000000c00a', 'F1342',
  '2026-01-20', '2026-02-21', 2, 2026, '00000000-0000-0000-0000-0000000e0002', now(), '{"name": "Agrolait"}',
  12, 12, 0, 0, '00000000-0000-0000-0000-000000000001', NULL),
 ('00000000-0000-0000-0000-0000000d0003', 'credit_note', 'final', '00000000-0000-0000-0000-00000000c00a', 'A1301',
  '2026-01-21', '2026-02-21', 3, 2026, '00000000-0000-0000-0000-0000000e0003', now(), '{"name": "Agrolait"}',
  5, 5, 0, 0, '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-0000000d0002'),
 ('00000000-0000-0000-0000-0000000d0004', 'invoice', 'final', '00000000-0000-0000-0000-00000000c00b', 'I1642',
  '2026-01-20', '2026-02-20', 4, 2026, '00000000-0000-0000-0000-0000000e0004', now(), '{"name": "Camptocamp"}',
  11, 11, 0, 0, '00000000-0000-0000-0000-000000000001', NULL),
 ('00000000-0000-0000-0000-0000000d0005', 'invoice', 'final', '00000000-0000-0000-0000-00000000c00b', 'I1643',
  '2026-01-20', '2026-02-22', 5, 2026, '00000000-0000-0000-0000-0000000e0005', now(), '{"name": "Camptocamp"}',
  41, 41, 0, 0, '00000000-0000-0000-0000-000000000001', NULL),
 ('00000000-0000-0000-0000-0000000d0006', 'invoice', 'final', '00000000-0000-0000-0000-00000000c00a', 'F1300',
  '2026-01-02', '2026-01-31', 6, 2026, '00000000-0000-0000-0000-0000000e0006', now(), '{"name": "Agrolait"}',
  30, 30, 0, 0, '00000000-0000-0000-0000-000000000001', NULL);
INSERT INTO purchase_invoices (id, kind, status, supplier_id, supplier_number, invoice_date, due_date, number, year,
    journal_entry_id, finalized_at, supplier, total, total_net, total_vat, total_deductible_vat, created_by_id,
    credited_invoice_id) VALUES
 ('00000000-0000-0000-0000-0000000d0007', 'credit_note', 'final', '00000000-0000-0000-0000-00000000c00a', 'R1300',
  '2026-01-25', '2026-02-25', 7, 2026, '00000000-0000-0000-0000-0000000e0007', now(), '{"name": "Agrolait"}',
  10, 10, 0, 0, '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-0000000d0006');
ALTER TABLE purchase_invoices ENABLE TRIGGER purchase_invoices_guard;
"#;

fn doc(n: u128) -> DocumentRef {
    DocumentRef {
        target: "purchase_invoice".into(),
        id: Uuid::from_u128(0xd0000 + n),
    }
}

fn money(text: &str) -> BigDecimal {
    text.parse().unwrap()
}

async fn setup() -> Option<PgPool> {
    crate::register_hooks();
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    Some(pool)
}

fn today() -> NaiveDate {
    obvia::countries::eu::today()
}

fn pay(documents: Vec<DocumentRef>, group: bool) -> RegisterInput {
    RegisterInput {
        documents,
        journal_id: JOURNAL,
        payment_date: today(),
        group,
        amount: None,
        communication: None,
        payment_method: None,
    }
}

fn rule_of(result: Result<impl std::fmt::Debug, E>) -> String {
    match result {
        Err(E::Rule(m)) | Err(E::Forbidden(m)) | Err(E::Conflict(m)) => m.to_string(),
        Err(E::Fields(v)) => v.to_string(),
        other => panic!("expected a refusal: {other:?}"),
    }
}

async fn open_amount(conn: &mut PgConnection, n: u128) -> BigDecimal {
    sqlx::query_scalar("SELECT open_amount FROM purchase_invoice_open_amounts WHERE id = $1")
        .bind(Uuid::from_u128(0xd0000 + n))
        .fetch_one(conn)
        .await
        .unwrap()
}

/// A draft statement of the bank journal with one outgoing line; its id
/// and the line's.
async fn bank_line(
    conn: &mut PgConnection,
    sequence: i32,
    amount: &str,
    end_to_end: Option<&str>,
    iban: Option<&str>,
) -> (Uuid, Uuid) {
    bank_line_in(conn, JOURNAL, sequence, amount, end_to_end, iban, "").await
}

/// The same in a given journal, with a communication.
async fn bank_line_in(
    conn: &mut PgConnection,
    journal: Uuid,
    sequence: i32,
    amount: &str,
    end_to_end: Option<&str>,
    iban: Option<&str>,
    communication: &str,
) -> (Uuid, Uuid) {
    let statement: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ($1, $2, 2026, 1000, '2026-12-01', 1000 + $3::numeric, '2026-12-23', 'test.cod', $4)
         RETURNING id",
    )
    .bind(journal)
    .bind(sequence)
    .bind(amount)
    .bind(U1)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    let line: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
             counterparty_name, counterparty_iban, end_to_end_id, communication)
         VALUES ($1, 1, '2026-12-23', $2::numeric, 'Agrolait', $3, $4, $5) RETURNING id",
    )
    .bind(statement)
    .bind(amount)
    .bind(iban)
    .bind(end_to_end)
    .bind(communication)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    (statement, line)
}

/// Pay -> batch -> refused self-approval -> approval by another user ->
/// a change resets it -> validate (pain.001) -> CODA line with the
/// end-to-end id matched automatically -> bill paid, batch reconciled;
/// undoing the match puts them back.
#[tokio::test]
#[ignore]
async fn pay_approve_validate_and_reconcile() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;

    // An untrusted bank account blocks a SEPA payment.
    let refused = repo::register(conn, pay(vec![doc(4)], false), today(), U1).await;
    assert_eq!(rule_of(refused), UNTRUSTED);
    // Trusted by a third user, who then takes no part in the batch.
    repo::trust_iban(conn, C2C, true, Some(IBAN_B), U3)
        .await
        .unwrap();
    assert!(repo::vendor(conn, C2C).await.unwrap().iban_trusted);

    // A partial payment, then the rest; a third one is refused.
    let mut partial = pay(vec![doc(4)], false);
    partial.amount = Some(money("4.00"));
    let p0 = repo::register(conn, partial, today(), U1).await.unwrap();
    let p1 = repo::register(conn, pay(vec![doc(4)], false), today(), U1)
        .await
        .unwrap();
    let full = repo::payment(conn, p1[0]).await.unwrap();
    assert_eq!(full.payment.amount, money("7.00"));
    assert_eq!(full.payment.communication, "I1642");
    assert_eq!(full.payment.creditor_iban.as_deref(), Some(IBAN_B));
    let twice = repo::register(conn, pay(vec![doc(4)], false), today(), U1).await;
    assert_eq!(rule_of(twice), NOT_OPEN);
    repo::cancel_payment(conn, p0[0], U1).await.unwrap();
    // The cancelled 4.00 is free again.
    let payables = repo::payables(conn, Some(C2C), None, false).await.unwrap();
    let i1642 = payables
        .iter()
        .find(|p| p.supplier_number == "I1642")
        .unwrap();
    assert_eq!(i1642.available, money("4.00"));

    // Execution date in the past is refused (OCA test_constrains).
    let past = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today().pred_opt().unwrap(),
            payment_ids: p1.clone(),
        },
        today(),
        U1,
    )
    .await;
    assert!(rule_of(past).contains(DATE_PAST));
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: p1.clone(),
        },
        today(),
        U1,
    )
    .await
    .unwrap();
    // Validating needs approval first (the default setting).
    assert_eq!(
        rule_of(repo::validate_batch(conn, &Belgium, batch, today(), U1).await),
        NEEDS_APPROVAL
    );
    repo::submit_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    // The preparer cannot approve (segregation of duties); the refusal is
    // in the history.
    assert_eq!(
        repo::approve_batch(conn, batch, U1).await.unwrap(),
        Approval::SameUser("same_user".into())
    );
    let refused: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payment_events WHERE batch_id = $1 AND event = 'batch_approval_refused'",
    )
    .bind(batch)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(refused, 1);
    // The database refuses it as well.
    let direct = sqlx::query(
        "UPDATE batch_payments SET status = 'approved', approved_by_id = created_by_id WHERE id = $1",
    )
    .bind(batch)
    .execute(&mut *conn)
    .await;
    assert!(direct.is_err());
    assert_eq!(
        repo::approve_batch(conn, batch, U2).await.unwrap(),
        Approval::Approved
    );
    // A change after approval resets it.
    let view = repo::payment(conn, p1[0]).await.unwrap().payment;
    repo::update_payment(
        conn,
        PaymentChange {
            id: p1[0],
            updated_at: view.updated_at,
            payment_date: today(),
            amount: None,
            communication: "RF18539007547034".into(),
        },
        today(),
        U1,
    )
    .await
    .unwrap();
    assert_eq!(
        repo::batch(conn, batch).await.unwrap().batch.status,
        "draft"
    );
    repo::submit_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    assert_eq!(
        repo::approve_batch(conn, batch, U2).await.unwrap(),
        Approval::Approved
    );
    repo::validate_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    let full = repo::batch(conn, batch).await.unwrap();
    assert_eq!(full.batch.status, "validated");
    assert_eq!(full.batch.total, money("7.00"));
    let file = repo::batch_file(conn, batch, U1).await.unwrap();
    let reference = full.payments[0].reference.clone();
    assert!(
        file.xml
            .contains(&format!("<EndToEndId>{reference}</EndToEndId>"))
    );
    assert!(file.xml.contains("<CtrlSum>7.00</CtrlSum>"));
    assert!(
        file.xml
            .contains("<Issr>ISO</Issr></Tp><Ref>RF18539007547034</Ref>")
    );
    assert!(
        file.xml
            .contains(&format!("<PmtInfId>{}</PmtInfId>", full.batch.reference))
    );
    // Validated: nothing changes any more.
    assert_eq!(
        rule_of(repo::cancel_payment(conn, p1[0], U1).await),
        PAYMENT_LOCKED
    );
    assert_eq!(
        rule_of(repo::cancel_batch(conn, batch, U1).await),
        BATCH_LOCKED
    );

    // The bill is in payment until the bank statement shows it.
    assert_eq!(open_amount(conn, 4).await, money("11.00"));
    let (statement, _) = bank_line(conn, 1, "-7.00", Some(&reference), Some(IBAN_B)).await;
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(auto_match(&mut tx, statement, U1).await.unwrap(), 1);
    crate::matching::sync(&mut tx, Some(U1)).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(open_amount(conn, 4).await, money("4.00"));
    assert_eq!(
        repo::payment(conn, p1[0]).await.unwrap().payment.status,
        "paid"
    );
    assert_eq!(
        repo::batch(conn, batch).await.unwrap().batch.status,
        "reconciled"
    );

    // Undoing the match on the draft statement puts both back.
    let bank: &dyn BankStatementsRepository = &pool;
    let statement_full = bank.get_full(statement).await.unwrap();
    let allocation = statement_full.lines[0].allocations[0].id;
    bank.unallocate(allocation, U1).await.unwrap();
    assert_eq!(
        repo::payment(conn, p1[0]).await.unwrap().payment.status,
        "in_process"
    );
    assert_eq!(
        repo::batch(conn, batch).await.unwrap().batch.status,
        "validated"
    );

    // A changed IBAN is no longer trusted.
    sqlx::query("UPDATE customers SET iban = 'BE71096123456769' WHERE id = $1")
        .bind(C2C)
        .execute(&mut *conn)
        .await
        .unwrap();
    assert!(!repo::vendor(conn, C2C).await.unwrap().iban_trusted);
    let untrusted: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payment_events WHERE customer_id = $1 AND event = 'iban_untrusted'",
    )
    .bind(C2C)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(untrusted, 1);
}

/// Grouped per vendor as in OCA test_sct: Agrolait F1341 42 + F1342 (12
/// minus credit note A1301 5) = 49, C2C 11 + 41 = 52; a credit note with an
/// open amount of its own (R1300) deducted in the same transfer. Without
/// approval the batch is validated at once; the bank line of the whole
/// batch is reconciled with one payment left out (not executed).
#[tokio::test]
#[ignore]
async fn grouped_payments_credit_notes_and_batch_reconciliation() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    repo::trust_iban(conn, AGROLAIT, true, Some(IBAN_A), U2)
        .await
        .unwrap();
    repo::trust_iban(conn, C2C, true, Some(IBAN_B), U2)
        .await
        .unwrap();
    repo::save_settings(conn, false, U2).await.unwrap();

    let ids = repo::register(
        conn,
        pay(vec![doc(1), doc(2), doc(4), doc(5)], true),
        today(),
        U1,
    )
    .await
    .unwrap();
    assert_eq!(ids.len(), 2);
    let mut payments = Vec::new();
    for id in &ids {
        payments.push(repo::payment(conn, *id).await.unwrap());
    }
    payments.sort_by(|a, b| a.payment.creditor_name.cmp(&b.payment.creditor_name));
    assert_eq!(payments[0].payment.amount, money("49.00"));
    assert_eq!(payments[0].payment.communication, "F1341 - F1342 A1301");
    assert_eq!(payments[1].payment.amount, money("52.00"));
    assert_eq!(payments[1].payment.communication, "I1642 - I1643");

    // F1341 is in payment already: paying it again with a credit note is
    // refused.
    let again = repo::register(conn, pay(vec![doc(1), doc(7)], true), today(), U1).await;
    assert_eq!(rule_of(again), NOT_OPEN);

    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: ids.clone(),
        },
        today(),
        U1,
    )
    .await
    .unwrap();
    // Approval is off: no submit, validate at once.
    assert_eq!(
        rule_of(repo::submit_batch(conn, &Belgium, batch, today(), U1).await),
        APPROVAL_OFF
    );
    repo::validate_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    let file = repo::batch_file(conn, batch, U1).await.unwrap();
    assert!(file.xml.contains("<NbOfTxs>2</NbOfTxs>"));
    assert!(file.xml.contains("<CtrlSum>101.00</CtrlSum>"));
    assert!(file.xml.contains("<Ustrd>F1341 - F1342 A1301</Ustrd>"));

    let full = repo::batch(conn, batch).await.unwrap();
    let batch_reference = full.batch.reference.clone();
    let bank: &dyn BankStatementsRepository = &pool;

    // A line of the whole batch is proposed with the batch's total, counted
    // per batch: 49 (three bills) + 52 (two), not once per bill.
    let (whole, _) = bank_line_in(conn, JOURNAL, 2, "-101.00", None, None, &batch_reference).await;
    let lines = bank.get_full(whole).await.unwrap().lines;
    let proposal = lines[0]
        .suggestions
        .iter()
        .find(|s| s.target == "batch_payment")
        .unwrap();
    assert_eq!(
        (proposal.reason.as_str(), proposal.amount.clone()),
        ("batch_reference", money("101.00"))
    );
    // A line of another bank journal: not proposed, not offered, refused.
    let (other_statement, other) =
        bank_line_in(conn, JOURNAL2, 1, "-101.00", None, None, &batch_reference).await;
    let lines = bank.get_full(other_statement).await.unwrap().lines;
    assert!(
        lines[0]
            .suggestions
            .iter()
            .all(|s| s.target != "batch_payment")
    );
    let offered = repo::open_bank_lines(conn, JOURNAL).await.unwrap();
    assert!(offered.iter().all(|l| l.id != other));
    assert!(offered.iter().any(|l| l.statement_id == whole));
    assert_eq!(
        rule_of(repo::reconcile(conn, other, &[], Some((batch, vec![])), false, U1).await),
        JOURNAL_MISMATCH
    );

    // The bank executed only Agrolait's transfer: reconcile 49.00 with C2C
    // left out.
    let (statement, line) = bank_line(conn, 3, "-49.00", None, None).await;
    let c2c = payments[1].payment.id;
    let c2c_reference = payments[1].payment.reference.clone();
    let wrong = repo::reconcile(conn, line, &[], Some((batch, vec![])), false, U1).await;
    assert_eq!(rule_of(wrong), LINE_MISMATCH);
    repo::reconcile(conn, line, &[], Some((batch, vec![c2c])), false, U1)
        .await
        .unwrap();
    assert_eq!(open_amount(conn, 1).await, money("0.00"));
    assert_eq!(open_amount(conn, 2).await, money("0.00"));
    let full = repo::batch(conn, batch).await.unwrap();
    assert_eq!(full.batch.status, "reconciled");
    // C2C stays in its batch, in process, marked not executed.
    assert_eq!(full.payments.len(), 2);
    let c2c_view = repo::payment(conn, c2c).await.unwrap().payment;
    assert_eq!(
        (c2c_view.status.as_str(), c2c_view.batch_id),
        ("in_process", Some(batch))
    );
    assert!(not_executed(conn, c2c).await);
    // No double payment: its bills stay reserved and it joins no other
    // batch.
    assert_eq!(
        rule_of(repo::register(conn, pay(vec![doc(4)], false), today(), U1).await),
        NOT_OPEN
    );
    let rebatch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: vec![c2c],
        },
        today(),
        U1,
    )
    .await;
    assert_eq!(rule_of(rebatch), NOT_BATCHABLE);

    // Undoing the match brings C2C back as an ordinary member.
    let allocation = bank.get_full(statement).await.unwrap().lines[0].allocations[0].id;
    bank.unallocate(allocation, U1).await.unwrap();
    assert!(!not_executed(conn, c2c).await);
    assert_eq!(
        repo::batch(conn, batch).await.unwrap().batch.status,
        "validated"
    );
    repo::reconcile(conn, line, &[], Some((batch, vec![c2c])), false, U1)
        .await
        .unwrap();
    assert!(not_executed(conn, c2c).await);

    // The bank executes C2C later: its own line, proposed by its end-to-end
    // id although the batch is reconciled, and matched on its own.
    let (late_statement, late) =
        bank_line(conn, 4, "-52.00", Some(&c2c_reference), Some(IBAN_B)).await;
    let lines = bank.get_full(late_statement).await.unwrap().lines;
    let proposal = lines[0]
        .suggestions
        .iter()
        .find(|s| s.target == "supplier_payment")
        .unwrap();
    assert_eq!(
        (proposal.target_id, proposal.reason.as_str()),
        (c2c, "payment_reference")
    );
    repo::reconcile(conn, late, &[c2c], None, false, U1)
        .await
        .unwrap();
    assert_eq!(
        repo::payment(conn, c2c).await.unwrap().payment.status,
        "paid"
    );
    assert_eq!(open_amount(conn, 4).await, money("0.00"));
    assert_eq!(
        repo::batch(conn, batch).await.unwrap().batch.status,
        "reconciled"
    );
}

async fn not_executed(conn: &mut PgConnection, payment: Uuid) -> bool {
    sqlx::query_scalar("SELECT not_executed FROM supplier_payments WHERE id = $1")
        .bind(payment)
        .fetch_one(conn)
        .await
        .unwrap()
}

/// Changes a vendor's IBAN as the contact screens do: with the user who
/// changes it.
async fn change_iban(pool: &PgPool, vendor: Uuid, iban: &str, actor: Uuid) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('obvia.actor_user_id', $1, true)")
        .bind(actor.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE customers SET iban = $2 WHERE id = $1")
        .bind(vendor)
        .bind(iban)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

async fn count(conn: &mut PgConnection, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(conn)
        .await
        .unwrap()
}

/// Segregation of duties beyond the preparer: the directeur (U1) changes
/// Agrolait's IBAN to his own, cannot trust it himself, registers the
/// payment; the boekhouder (U2) makes and submits the batch; the
/// directeur's approval is refused, and so is that of who trusted the IBAN
/// (U3). A stale IBAN is never trusted. The bill's structured
/// communication (Peppol PaymentID) goes in the file as BBA.
#[tokio::test]
#[ignore]
async fn segregation_of_duties_with_payments_and_ibans() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    const OWN: &str = "NL91ABNA0417164300";

    change_iban(&pool, AGROLAIT, OWN, U1).await;
    assert_eq!(
        repo::trust_iban(conn, AGROLAIT, true, Some(OWN), U1)
            .await
            .unwrap(),
        Trust::SameUser
    );
    assert_eq!(
        count(
            conn,
            "SELECT count(*) FROM payment_events WHERE event = 'iban_trust_refused'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            conn,
            "SELECT count(*) FROM access_audit WHERE event = 'sod_refused'"
        )
        .await,
        1
    );
    assert!(!repo::vendor(conn, AGROLAIT).await.unwrap().iban_trusted);
    // The database refuses it as well.
    let direct = sqlx::query(
        "UPDATE customers SET iban_trusted_at = now(), iban_trusted_by_id = $2, trusted_iban = $3
         WHERE id = $1",
    )
    .bind(AGROLAIT)
    .bind(U1)
    .bind(OWN)
    .execute(&mut *conn)
    .await;
    assert!(direct.is_err());
    // The IBAN the user saw must still be the vendor's.
    assert_eq!(
        rule_of(repo::trust_iban(conn, AGROLAIT, true, Some(IBAN_A), U3).await),
        IBAN_CHANGED
    );
    assert_eq!(
        repo::trust_iban(conn, AGROLAIT, true, Some("nl91 abna 0417 1643 00"), U3)
            .await
            .unwrap(),
        Trust::Done
    );
    let vendor = repo::vendor(conn, AGROLAIT).await.unwrap();
    assert_eq!(vendor.trusted_iban.as_deref(), Some(OWN));

    // The supplier's structured communication on F1341, a free text on
    // F1342 (falls back to its number).
    sqlx::raw_sql(
        "ALTER TABLE purchase_invoices DISABLE TRIGGER purchase_invoices_guard;
         UPDATE purchase_invoices SET payment_reference = '+++090/9337/55493+++'
             WHERE id = '00000000-0000-0000-0000-0000000d0001';
         UPDATE purchase_invoices SET payment_reference = 'please pay'
             WHERE id = '00000000-0000-0000-0000-0000000d0002';
         ALTER TABLE purchase_invoices ENABLE TRIGGER purchase_invoices_guard;",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    let payables = repo::payables(conn, Some(AGROLAIT), None, false)
        .await
        .unwrap();
    let f1342 = payables
        .iter()
        .find(|p| p.supplier_number == "F1342")
        .unwrap();
    assert_eq!(f1342.communication, "F1342 A1301");

    // The directeur registers, the boekhouder makes and submits the batch.
    let ids = repo::register(conn, pay(vec![doc(1)], false), today(), U1)
        .await
        .unwrap();
    assert_eq!(
        repo::payment(conn, ids[0])
            .await
            .unwrap()
            .payment
            .communication,
        "+++090/9337/55493+++"
    );
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: ids.clone(),
        },
        today(),
        U2,
    )
    .await
    .unwrap();
    repo::submit_batch(conn, &Belgium, batch, today(), U2)
        .await
        .unwrap();
    assert_eq!(
        repo::approve_batch(conn, batch, U1).await.unwrap(),
        Approval::SameUser("payment_registered".into())
    );
    assert_eq!(
        repo::approve_batch(conn, batch, U3).await.unwrap(),
        Approval::SameUser("vendor_iban".into())
    );
    assert_eq!(
        count(
            conn,
            "SELECT count(*) FROM access_audit WHERE event = 'sod_refused'"
        )
        .await,
        3
    );
    for user in [U1, U3] {
        let direct = sqlx::query(
            "UPDATE batch_payments SET status = 'approved', approved_by_id = $2, approved_at = now()
             WHERE id = $1",
        )
        .bind(batch)
        .bind(user)
        .execute(&mut *conn)
        .await;
        assert!(direct.is_err());
    }

    // C2C: trusted by U3, registered and batched by U2. U3 changing the
    // batch, or having trusted the IBAN, may not approve; U1 may.
    repo::trust_iban(conn, C2C, true, Some(IBAN_B), U3)
        .await
        .unwrap();
    let ids = repo::register(conn, pay(vec![doc(4)], false), today(), U2)
        .await
        .unwrap();
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: ids,
        },
        today(),
        U2,
    )
    .await
    .unwrap();
    repo::submit_batch(conn, &Belgium, batch, today(), U2)
        .await
        .unwrap();
    assert_eq!(
        repo::approve_batch(conn, batch, U3).await.unwrap(),
        Approval::SameUser("vendor_iban".into())
    );
    assert_eq!(
        repo::approve_batch(conn, batch, U1).await.unwrap(),
        Approval::Approved
    );
    repo::validate_batch(conn, &Belgium, batch, today(), U2)
        .await
        .unwrap();

    // The structured communication goes in the file as BBA.
    repo::save_settings(conn, false, U2).await.unwrap();
    let first = repo::batches(conn, Some("to_approve".into()))
        .await
        .unwrap()[0]
        .id;
    repo::cancel_batch(conn, first, U2).await.unwrap();
    let agrolait = repo::payments(conn, Some("in_process".into()), None, true, None)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.supplier_id == AGROLAIT)
        .unwrap();
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: vec![agrolait.id],
        },
        today(),
        U2,
    )
    .await
    .unwrap();
    repo::validate_batch(conn, &Belgium, batch, today(), U2)
        .await
        .unwrap();
    let file = repo::batch_file(conn, batch, U2).await.unwrap();
    assert!(
        file.xml
            .contains("<Issr>BBA</Issr></Tp><Ref>090933755493</Ref>")
    );
}

/// A payment the bank did not execute is cancelled, and paying the bill
/// again makes a new payment (a new end-to-end identification). A
/// validated batch and its payments keep what the file says.
#[tokio::test]
#[ignore]
async fn not_executed_payment_cancelled_and_validated_batch_frozen() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    repo::trust_iban(conn, AGROLAIT, true, Some(IBAN_A), U2)
        .await
        .unwrap();
    repo::trust_iban(conn, C2C, true, Some(IBAN_B), U2)
        .await
        .unwrap();
    repo::save_settings(conn, false, U2).await.unwrap();
    let ids = repo::register(
        conn,
        pay(vec![doc(1), doc(2), doc(4), doc(5)], true),
        today(),
        U1,
    )
    .await
    .unwrap();
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: ids.clone(),
        },
        today(),
        U1,
    )
    .await
    .unwrap();
    repo::validate_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    let full = repo::batch(conn, batch).await.unwrap();
    let agrolait = full
        .payments
        .iter()
        .find(|p| p.supplier_id == AGROLAIT)
        .unwrap()
        .id;
    let c2c = full.payments.iter().find(|p| p.supplier_id == C2C).unwrap();
    let (c2c, c2c_reference) = (c2c.id, c2c.reference.clone());

    // What the file says cannot change, not even in the database.
    for sql in [
        "UPDATE supplier_payments SET amount = 1 WHERE id = $1",
        "UPDATE supplier_payments SET communication = 'x' WHERE id = $1",
        "UPDATE supplier_payments SET batch_id = NULL WHERE id = $1",
        "UPDATE supplier_payment_items SET amount = 1 WHERE payment_id = $1",
        "DELETE FROM supplier_payment_items WHERE payment_id = $1",
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(agrolait)
            .execute(&mut *conn)
            .await;
        assert!(refused.is_err(), "{sql}");
    }
    for sql in [
        "UPDATE batch_payments SET message_id = 'X' WHERE id = $1",
        "UPDATE batch_payments SET approved_by_id = '00000000-0000-0000-0000-000000000003' WHERE id = $1",
        "UPDATE batch_payments SET validated_by_id = '00000000-0000-0000-0000-000000000002' WHERE id = $1",
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(batch)
            .execute(&mut *conn)
            .await;
        assert!(refused.is_err(), "{sql}");
    }

    let (_, line) = bank_line(conn, 2, "-49.00", None, None).await;
    repo::reconcile(conn, line, &[], Some((batch, vec![c2c])), false, U1)
        .await
        .unwrap();
    repo::cancel_payment(conn, c2c, U1).await.unwrap();
    let view = repo::payment(conn, c2c).await.unwrap().payment;
    assert_eq!(
        (view.status.as_str(), view.batch_id),
        ("cancelled", Some(batch))
    );
    assert_eq!(
        repo::batch(conn, batch).await.unwrap().batch.status,
        "reconciled"
    );
    let again = repo::register(conn, pay(vec![doc(4), doc(5)], true), today(), U1)
        .await
        .unwrap();
    let renewed = repo::payment(conn, again[0]).await.unwrap().payment;
    assert_eq!(renewed.amount, money("52.00"));
    assert_ne!(renewed.reference, c2c_reference);
    assert_eq!(renewed.batch_id, None);
}

/// The file needs a creditor name in Latin letters, and an address (town
/// and country) for an account outside the EEA (EPC).
#[tokio::test]
#[ignore]
async fn creditor_name_and_address_in_the_file() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    repo::save_settings(conn, false, U2).await.unwrap();
    const SWISS: &str = "CH9300762011623852957";
    change_iban(&pool, C2C, SWISS, U1).await;
    repo::trust_iban(conn, C2C, true, Some(SWISS), U2)
        .await
        .unwrap();
    let ids = repo::register(conn, pay(vec![doc(4)], false), today(), U1)
        .await
        .unwrap();
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: ids.clone(),
        },
        today(),
        U1,
    )
    .await
    .unwrap();
    assert_eq!(
        rule_of(repo::validate_batch(conn, &Belgium, batch, today(), U1).await),
        CREDITOR_ADDRESS
    );
    let address: Uuid = sqlx::query_scalar(
        "INSERT INTO address (country_code, postal_code, settlement, created_by_id)
         VALUES ('CH', '8001', 'Zürich', $1) RETURNING id",
    )
    .bind(U1)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    sqlx::query("UPDATE customers SET billing_address = $2 WHERE id = $1")
        .bind(C2C)
        .bind(address)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("UPDATE supplier_payments SET creditor_name = 'Москва' WHERE id = $1")
        .bind(ids[0])
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(
        rule_of(repo::validate_batch(conn, &Belgium, batch, today(), U1).await),
        CREDITOR_NAME
    );
    sqlx::query("UPDATE supplier_payments SET creditor_name = 'Camptocamp' WHERE id = $1")
        .bind(ids[0])
        .execute(&mut *conn)
        .await
        .unwrap();
    repo::validate_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    let file = repo::batch_file(conn, batch, U1).await.unwrap();
    assert!(file.xml.contains("<TwnNm>Zurich</TwnNm><Ctry>CH</Ctry>"));
}

/// Without a payment, every bank allocation keeps the sign of its line
/// (the rule of issue #8's matching is unchanged); a payment may deduct a
/// purchase credit note in the same transfer.
#[tokio::test]
#[ignore]
async fn allocation_signs_and_credit_note_deduction() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    // F1300 30.00 paid by the bank, so credit note R1300 10.00 is owed back.
    let (_, paid_line) = bank_line(conn, 3, "-30.00", None, None).await;
    sqlx::query(
        "INSERT INTO bank_allocations (line_id, target, purchase_invoice_id, amount, created_by_id)
         VALUES ($1, 'purchase_invoice', $2, -30.00, $3)",
    )
    .bind(paid_line)
    .bind(Uuid::from_u128(0xd0006))
    .bind(U1)
    .execute(&mut *conn)
    .await
    .unwrap();
    // A refund the supplier owes. F1300's group: 30 - 10 - 30 = -10.
    assert_eq!(open_amount(conn, 7).await, money("10.00"));

    // Without payment: the credit note cannot be allocated on an outgoing line.
    let (_, line) = bank_line(conn, 4, "-32.00", None, None).await;
    let wrong_sign = sqlx::query(
        "INSERT INTO bank_allocations (line_id, target, purchase_invoice_id, amount, created_by_id)
         VALUES ($1, 'purchase_invoice', $2, 10.00, $3)",
    )
    .bind(line)
    .bind(Uuid::from_u128(0xd0007))
    .bind(U1)
    .execute(&mut *conn)
    .await;
    assert!(wrong_sign.is_err());

    // A credit note alone cannot be paid out.
    assert_eq!(
        rule_of(repo::register(conn, pay(vec![doc(7)], false), today(), U1).await),
        CREDIT_NOTE_ALONE
    );
    // A grouped payment F1341 42 - R1300 10 = 32, manual method.
    repo::trust_iban(conn, AGROLAIT, true, Some(IBAN_A), U2)
        .await
        .unwrap();
    let mut input = pay(vec![doc(1), doc(7)], true);
    input.payment_method = Some("manual".into());
    let ids = repo::register(conn, input, today(), U1).await.unwrap();
    let payment = repo::payment(conn, ids[0]).await.unwrap();
    assert_eq!(payment.payment.amount, money("32.00"));
    assert_eq!(payment.items.len(), 2);
    // Manual payments go in no batch.
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: ids.clone(),
        },
        today(),
        U1,
    )
    .await;
    assert_eq!(rule_of(batch), NOT_BATCHABLE);
    // Its bank line: proposed by IBAN and amount (not automatic), accepted.
    let (statement, line) = bank_line(conn, 5, "-32.00", None, Some(IBAN_A)).await;
    let bank: &dyn BankStatementsRepository = &pool;
    let full = bank.get_full(statement).await.unwrap();
    let proposal = full.lines[0]
        .suggestions
        .iter()
        .find(|s| s.target == "supplier_payment")
        .unwrap();
    assert_eq!(proposal.reason, "payment_iban");
    assert!(
        obvia::tenant::bank_statements::repository::automatic_choice(&full.lines[0].suggestions)
            .is_none()
    );
    repo::reconcile(conn, line, &ids, None, false, U1)
        .await
        .unwrap();
    assert_eq!(open_amount(conn, 1).await, money("0.00"));
    assert_eq!(open_amount(conn, 7).await, money("0.00"));
    assert_eq!(
        repo::payment(conn, ids[0]).await.unwrap().payment.status,
        "paid"
    );
    // The statement posts: bank 32 credit, payable 42 debit, 10 credit.
    let lines: Vec<(BigDecimal,)> =
        sqlx::query_as("SELECT amount FROM bank_allocations WHERE line_id = $1 ORDER BY amount")
            .bind(line)
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(lines, vec![(money("-42.00"),), (money("10.00"),)]);

    // Once the statement is posted, one allocation of the payment cannot be
    // undone without the others.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "SET session_replication_role = replica;
         INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, status, number,
             posted_at, posted_by_id, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000e0099', '{JOURNAL}', '00000000-0000-0000-0000-0000000f2026',
                 '2026-12-23', 'posted', 1, now(), '{U1}', '{U1}');
         UPDATE bank_statements SET status = 'posted', posted_at = now(), posted_by_id = '{U1}',
             journal_entry_id = '00000000-0000-0000-0000-0000000e0099' WHERE id = '{statement}';
         SET session_replication_role = origin;"
    )))
    .execute(&mut *conn)
    .await
    .unwrap();
    let allocation = bank.get_full(statement).await.unwrap().lines[0].allocations[0].id;
    assert!(matches!(
        bank.unallocate(allocation, U1).await.unwrap(),
        obvia::tenant::bank_statements::repository::UnallocateOutcome::PaymentAsWhole
    ));
    assert_eq!(
        count(
            conn,
            &format!("SELECT count(*) FROM bank_allocations WHERE line_id = '{line}'")
        )
        .await,
        2
    );
}

/// ADR 0017: with payments not active for the company the bank matching
/// proposes, matches and syncs nothing, and refuses a chosen proposal;
/// active again, it proposes as before.
#[tokio::test]
#[ignore]
async fn bank_matching_does_nothing_while_payments_is_inactive() {
    let Some(pool) = setup().await else { return };
    let mut conn = pool.acquire().await.unwrap();
    let hook = obvia::modules::hooks::bank_matching().expect("registered");
    let (_, line_id) = bank_line(&mut conn, 900, "-10.00", None, None).await;
    let line = obvia::tenant::bank_statements::repository::line_on(&mut conn, line_id)
        .await
        .unwrap();
    let suggestion = obvia::tenant::bank_statements::model::Suggestion {
        index: 0,
        target: "supplier_payment".into(),
        target_id: Uuid::now_v7(),
        label: "x".into(),
        customer_id: None,
        customer_name: None,
        amount: money("10"),
        reason: "payment_reference".into(),
        covers: Vec::new(),
    };
    obvia::modules::repository::deactivate(&mut conn, crate::MODULE, None)
        .await
        .unwrap()
        .unwrap();
    assert!(hook.suggestions(&mut conn, &line).await.unwrap().is_empty());
    assert!(
        !hook
            .auto_reconcile(&mut conn, line_id, &suggestion, U1)
            .await
            .unwrap()
    );
    assert_eq!(
        rule_of(
            hook.accept(&mut conn, line_id, &suggestion, false, U1)
                .await
        ),
        obvia::modules::MODULE_INACTIVE
    );
    hook.sync(&mut conn, Some(U1)).await.unwrap();
    let allocations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM bank_allocations WHERE line_id = $1")
            .bind(line_id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(allocations, 0);
    obvia::modules::repository::activate(&mut conn, crate::MODULE, None)
        .await
        .unwrap()
        .unwrap();
    // Active again: the accept is no longer refused for the module (it
    // fails on the made-up target instead).
    let again = hook
        .accept(&mut conn, line_id, &suggestion, false, U1)
        .await;
    assert!(
        !matches!(again, Err(E::Rule(m)) if m == obvia::modules::MODULE_INACTIVE),
        "{again:?}"
    );
}

/// The proposals of the payments module for a bank line: (label, reason).
async fn proposals(conn: &mut PgConnection, line: Uuid) -> Vec<(String, String)> {
    let line = obvia::tenant::bank_statements::repository::line_on(conn, line)
        .await
        .unwrap();
    crate::matching::suggestions(conn, &line)
        .await
        .unwrap()
        .into_iter()
        .map(|s| (s.label, s.reason))
        .collect()
}

/// What the automatic matching of a new statement books, rolled back.
async fn auto_matched(pool: &PgPool, statement: Uuid) -> i64 {
    let mut tx = pool.begin().await.unwrap();
    let matched = auto_match(&mut tx, statement, U1).await.unwrap();
    tx.rollback().await.unwrap();
    matched
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Issue #9: a payment without IBAN and a line without IBAN import fine
/// and two missing IBANs are no match; a reference matches only whole (the
/// end-to-end id exactly, or a whole word of the communication), so
/// PAY/2026/10000 is not found in PAY/2026/100000, nor a batch reference in
/// a longer one; two payments named on one line are left for the user.
#[tokio::test]
#[ignore]
async fn bank_lines_match_whole_references_and_never_two_missing_ibans() {
    let Some(pool) = setup().await else { return };
    let mut c = pool.acquire().await.unwrap();
    let conn = &mut *c;
    let raw = |sql: String| sqlx::raw_sql(sqlx::AssertSqlSafe(sql));

    // A manual payment of F1341 (42.00), PAY/2026/10000, without IBAN.
    let mut input = pay(vec![doc(1)], false);
    input.payment_method = Some("manual".into());
    let manual = repo::register(conn, input, today(), U1).await.unwrap()[0];
    raw(format!(
        "SET session_replication_role = replica;
         UPDATE supplier_payments SET reference = 'PAY/2026/10000', creditor_iban = NULL
         WHERE id = '{manual}';
         SET session_replication_role = origin;"
    ))
    .execute(&mut *conn)
    .await
    .unwrap();
    let exact = pairs(&[("PAY/2026/10000", "payment_reference")]);

    // The exact end-to-end id, no IBAN on either side: proposed and booked.
    let (statement, line) = bank_line(conn, 10, "-42.00", Some("PAY/2026/10000"), None).await;
    assert_eq!(proposals(conn, line).await, exact);
    assert_eq!(auto_matched(&pool, statement).await, 1);
    // Nothing but the amount, no IBAN on either side: no proposal.
    let (statement, line) = bank_line(conn, 11, "-42.00", None, None).await;
    assert_eq!(proposals(conn, line).await, Vec::new());
    assert_eq!(auto_matched(&pool, statement).await, 0);
    // One digit more, with another IBAN: no proposal, nothing booked.
    let (statement, line) =
        bank_line(conn, 12, "-42.00", Some("PAY/2026/100000"), Some(IBAN_B)).await;
    assert_eq!(proposals(conn, line).await, Vec::new());
    assert_eq!(auto_matched(&pool, statement).await, 0);
    // In the communication: a whole word only.
    let (statement, line) = bank_line_in(
        conn,
        JOURNAL,
        13,
        "-42.00",
        None,
        None,
        "Betaling PAY/2026/10000, dank u",
    )
    .await;
    assert_eq!(proposals(conn, line).await, exact);
    assert_eq!(auto_matched(&pool, statement).await, 1);
    let (statement, line) = bank_line_in(
        conn,
        JOURNAL,
        14,
        "-42.00",
        None,
        None,
        "PAY/2026/100000 XPAY/2026/10000 PAY/2026/1000",
    )
    .await;
    assert_eq!(proposals(conn, line).await, Vec::new());
    assert_eq!(auto_matched(&pool, statement).await, 0);

    // Separators may touch it: an /EREF/ field, a suffix after `/` or `-`.
    for (sequence, text) in [
        (20, "/EREF/PAY/2026/10000/"),
        (21, "PAY/2026/10000/F1341"),
        (22, "REF-PAY/2026/10000-2"),
    ] {
        let (statement, line) =
            bank_line_in(conn, JOURNAL, sequence, "-42.00", None, None, text).await;
        assert_eq!(proposals(conn, line).await, exact, "{text}");
        assert_eq!(auto_matched(&pool, statement).await, 1, "{text}");
    }

    // Two manual payments of 5.00 (PAY/2026/00002 and 00003).
    let mut ids = Vec::new();
    for _ in 0..2 {
        let mut input = pay(vec![doc(5)], false);
        input.payment_method = Some("manual".into());
        input.amount = Some(money("5.00"));
        ids.push(repo::register(conn, input, today(), U1).await.unwrap()[0]);
    }
    let two = pairs(&[
        ("PAY/2026/00002", "payment_reference"),
        ("PAY/2026/00003", "payment_reference"),
    ]);
    // Both named: two candidates, left for the user.
    let (statement, line) = bank_line_in(
        conn,
        JOURNAL,
        15,
        "-5.00",
        None,
        None,
        "PAY/2026/00002 PAY/2026/00003",
    )
    .await;
    assert_eq!(proposals(conn, line).await, two);
    assert_eq!(auto_matched(&pool, statement).await, 0);
    // The end-to-end id of one, the other in the communication: left too.
    let (statement, line) = bank_line_in(
        conn,
        JOURNAL,
        16,
        "-5.00",
        Some("PAY/2026/00002"),
        None,
        "PAY/2026/00003",
    )
    .await;
    assert_eq!(proposals(conn, line).await, two);
    assert_eq!(auto_matched(&pool, statement).await, 0);
    // Only one named: booked.
    let (statement, _) = bank_line(conn, 17, "-5.00", Some("PAY/2026/00003"), None).await;
    assert_eq!(auto_matched(&pool, statement).await, 1);

    // A validated batch of I1642 (11.00), BATCH/OUT/2026/1000.
    repo::trust_iban(conn, C2C, true, Some(IBAN_B), U3)
        .await
        .unwrap();
    let payment = repo::register(conn, pay(vec![doc(4)], false), today(), U1)
        .await
        .unwrap();
    let batch = repo::create_batch(
        conn,
        BatchInput {
            journal_id: JOURNAL,
            execution_date: today(),
            payment_ids: payment,
        },
        today(),
        U1,
    )
    .await
    .unwrap();
    repo::submit_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    assert_eq!(
        repo::approve_batch(conn, batch, U2).await.unwrap(),
        Approval::Approved
    );
    repo::validate_batch(conn, &Belgium, batch, today(), U1)
        .await
        .unwrap();
    raw(format!(
        "SET session_replication_role = replica;
         UPDATE batch_payments SET reference = 'BATCH/OUT/2026/1000' WHERE id = '{batch}';
         SET session_replication_role = origin;"
    ))
    .execute(&mut *conn)
    .await
    .unwrap();
    // A longer reference: only the amount, not booked.
    let (statement, line) = bank_line_in(
        conn,
        JOURNAL,
        18,
        "-11.00",
        None,
        None,
        "BATCH/OUT/2026/10000",
    )
    .await;
    assert_eq!(
        proposals(conn, line).await,
        pairs(&[("BATCH/OUT/2026/1000", "batch_amount")])
    );
    assert_eq!(auto_matched(&pool, statement).await, 0);
    // The whole reference: booked.
    let (statement, line) = bank_line_in(
        conn,
        JOURNAL,
        19,
        "-11.00",
        None,
        None,
        "Batch BATCH/OUT/2026/1000.",
    )
    .await;
    assert_eq!(
        proposals(conn, line).await,
        pairs(&[("BATCH/OUT/2026/1000", "batch_reference")])
    );
    assert_eq!(auto_matched(&pool, statement).await, 1);
    // The batch's message id echoed by the bank as end-to-end id.
    let (statement, line) = bank_line(
        conn,
        23,
        "-11.00",
        Some("BATCH/OUT/2026/1000-20261225120000"),
        None,
    )
    .await;
    assert_eq!(
        proposals(conn, line).await,
        pairs(&[("BATCH/OUT/2026/1000", "batch_reference")])
    );
    assert_eq!(auto_matched(&pool, statement).await, 1);
}
