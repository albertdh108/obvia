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

use crate::countries::be::Belgium;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::bank_statements::repository::{BankStatementsRepository, auto_match};
use crate::tenant::payments::repository::{self as repo, *};
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use pretty_assertions::assert_eq;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

const U1: Uuid = Uuid::from_u128(1);
const U2: Uuid = Uuid::from_u128(2);
const JOURNAL: Uuid = Uuid::from_u128(0xb);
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
 ('00000000-0000-0000-0000-000000000002', 'two@example.com', 'Bob', 'Twee');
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
  'BE71096123456769', '00000000-0000-0000-0000-000000000001');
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
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    Some(pool)
}

fn today() -> NaiveDate {
    crate::countries::eu::today()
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

/// A draft statement with one outgoing line; its id and the line's.
async fn bank_line(
    conn: &mut PgConnection,
    sequence: i32,
    amount: &str,
    end_to_end: Option<&str>,
    iban: Option<&str>,
) -> (Uuid, Uuid) {
    let statement: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ($1, $2, 2026, 1000, '2026-12-01', 1000 + $3::numeric, '2026-12-23', 'test.cod', $4)
         RETURNING id",
    )
    .bind(JOURNAL)
    .bind(sequence)
    .bind(amount)
    .bind(U1)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    let line: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
             counterparty_name, counterparty_iban, end_to_end_id)
         VALUES ($1, 1, '2026-12-23', $2::numeric, 'Agrolait', $3, $4) RETURNING id",
    )
    .bind(statement)
    .bind(amount)
    .bind(iban)
    .bind(end_to_end)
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
    repo::trust_iban(conn, C2C, true, U2).await.unwrap();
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
        Approval::SameUser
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
    crate::tenant::payments::matching::sync(&mut tx, Some(U1))
        .await
        .unwrap();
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
    repo::trust_iban(conn, AGROLAIT, true, U2).await.unwrap();
    repo::trust_iban(conn, C2C, true, U2).await.unwrap();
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

    // The bank executed only Agrolait's transfer: reconcile 49.00 with C2C
    // left out.
    let (_, line) = bank_line(conn, 2, "-49.00", None, None).await;
    let c2c = payments[1].payment.id;
    let wrong = repo::reconcile(conn, line, &[], Some((batch, vec![])), false, U1).await;
    assert_eq!(rule_of(wrong), LINE_MISMATCH);
    repo::reconcile(conn, line, &[], Some((batch, vec![c2c])), false, U1)
        .await
        .unwrap();
    assert_eq!(open_amount(conn, 1).await, money("0.00"));
    assert_eq!(open_amount(conn, 2).await, money("0.00"));
    let full = repo::batch(conn, batch).await.unwrap();
    assert_eq!(full.batch.status, "reconciled");
    assert_eq!(full.payments.len(), 1);
    let c2c_view = repo::payment(conn, c2c).await.unwrap().payment;
    assert_eq!(
        (c2c_view.status.as_str(), c2c_view.batch_id),
        ("in_process", None)
    );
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
    repo::trust_iban(conn, AGROLAIT, true, U2).await.unwrap();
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
        crate::tenant::bank_statements::repository::automatic_choice(&full.lines[0].suggestions)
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
}
