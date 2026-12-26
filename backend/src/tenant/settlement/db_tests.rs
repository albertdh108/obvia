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

//! Settlement of sales and purchase invoices by the bank on a real
//! database (issue #10 part 3): a partial settlement, the reversal of a
//! settlement on a posted statement, and a failure that rolls back the
//! posting and the settlement together. Needs a scratch database with all
//! tenant migrations and nothing else (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test settlement::db_tests -- --ignored
//!
//! Each test commits; recreate the scratch database before running again.

use super::{Settled, payments_on};
use crate::tenant::bank_statements::repository::{
    AllocateOutcome, AllocationRequest, AllocationTarget, BankStatementsRepository, PostOutcome,
    UnallocateOutcome,
};
use crate::tenant::invoices::repository::{FinalizeOutcome, InvoicesRepository};
use crate::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";
const BANK: Uuid = Uuid::from_u128(0xb);
const CUSTOMER: Uuid = Uuid::from_u128(0xc0001);
const SUPPLIER: Uuid = Uuid::from_u128(0xc0004);
const RECEIVABLE: Uuid = Uuid::from_u128(0xa400);
const PAYABLE: Uuid = Uuid::from_u128(0xa440);
const SUSPENSE: Uuid = Uuid::from_u128(0xa499);
const BANK_ACCOUNT: Uuid = Uuid::from_u128(0xa550);

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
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
 ('00000000-0000-0000-0000-00000000000c', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001');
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
 ('00000000-0000-0000-0000-0000000c0004', 'Leverancier NV', 'active', 'legal', 'Els', 'BE0222333403', NULL, 'nl', false, true, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
"#;

fn sub() -> Uuid {
    Uuid::parse_str(USER).unwrap()
}

fn m(text: &str) -> BigDecimal {
    text.parse().unwrap()
}

async fn seeded() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    Some(pool)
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

/// A final sales invoice of `net` plus 21% VAT, posted by its own code.
async fn invoice(pool: &PgPool, net: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id)
         VALUES ('invoice', $1, '2026-02-01', '2026-03-01', 'nl', $2::uuid) RETURNING id",
    )
    .bind(CUSTOMER)
    .bind(USER)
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

/// A final purchase invoice of `net` plus 21% VAT, posted by its own code.
async fn purchase(pool: &PgPool, net: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date,
             due_date, created_by_id)
         VALUES ('invoice', $1, 'F-77', '2026-02-01', '2026-03-01', $2::uuid) RETURNING id",
    )
    .bind(SUPPLIER)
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

/// A draft bank statement dated 10 February with one line per amount.
async fn statement(pool: &PgPool, sequence: i32, amounts: &[&str]) -> (Uuid, Vec<Uuid>) {
    let total: BigDecimal = amounts.iter().map(|a| m(a)).sum();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ($1, $2, 2026, 0, '2026-02-10', $3, '2026-02-10', 'test.cod', $4::uuid)
         RETURNING id",
    )
    .bind(BANK)
    .bind(sequence)
    .bind(total)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut lines = Vec::new();
    for (no, amount) in amounts.iter().enumerate() {
        let line: Uuid = sqlx::query_scalar(
            "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
                 counterparty_name)
             VALUES ($1, $2, '2026-02-10', $3::numeric, 'Tegenpartij') RETURNING id",
        )
        .bind(id)
        .bind(i32::try_from(no).unwrap() + 1)
        .bind(amount)
        .fetch_one(pool)
        .await
        .unwrap();
        lines.push(line);
    }
    (id, lines)
}

async fn allocate(
    pool: &PgPool,
    line: Uuid,
    target: AllocationTarget,
    amount: &str,
) -> AllocateOutcome {
    BankStatementsRepository::allocate(
        pool,
        AllocationRequest {
            line_id: line,
            target,
            amount: m(amount),
        },
        sub(),
    )
    .await
    .unwrap()
}

async fn post(pool: &PgPool, statement: Uuid) -> PostOutcome {
    let at = version(pool, "bank_statements", statement).await;
    BankStatementsRepository::post(pool, statement, at, sub())
        .await
        .unwrap()
}

/// The outstanding balance and payment status of a document.
async fn open(pool: &PgPool, document: Settled, id: Uuid) -> (BigDecimal, String) {
    let view = match document {
        Settled::Sales => "invoice_open_amounts",
        Settled::Purchase => "purchase_invoice_open_amounts",
    };
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT open_amount, payment_status FROM {view} WHERE id = $1"
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The numbers of the posted entries of the bank journal, in order.
async fn bank_entry_numbers(pool: &PgPool) -> Vec<i32> {
    sqlx::query_scalar(
        "SELECT number FROM accounting_entries
         WHERE journal_id = $1 AND status = 'posted' ORDER BY number",
    )
    .bind(BANK)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Debit minus credit of an entry's lines on an account.
async fn balance(pool: &PgPool, entry: Uuid, account: Uuid) -> BigDecimal {
    sqlx::query_scalar(
        "SELECT coalesce(sum(debit - credit), 0)::NUMERIC(15, 2) FROM accounting_entry_lines
         WHERE entry_id = $1 AND account_id = $2",
    )
    .bind(entry)
    .bind(account)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn statement_entry(pool: &PgPool, statement: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT journal_entry_id FROM bank_statements WHERE id = $1")
        .bind(statement)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The only allocation of a line: its id and the entry made for it.
async fn allocation_of(pool: &PgPool, line: Uuid) -> (Uuid, Option<Uuid>) {
    sqlx::query_as("SELECT id, journal_entry_id FROM bank_allocations WHERE line_id = $1")
        .bind(line)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Makes every `event` on `table` fail (a `BEFORE` trigger), as a lost
/// connection or a refused write would, until [`stop_failing`].
async fn fail_on(pool: &PgPool, table: &str, event: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE OR REPLACE FUNCTION settlement_test_failure() RETURNS trigger
             LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test failure'; END $$;
         CREATE TRIGGER settlement_test_failure BEFORE {event} ON {table}
             FOR EACH ROW EXECUTE FUNCTION settlement_test_failure();"
    )))
    .execute(pool)
    .await
    .unwrap();
}

async fn stop_failing(pool: &PgPool, table: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP TRIGGER settlement_test_failure ON {table}"
    )))
    .execute(pool)
    .await
    .unwrap();
}

/// A sales invoice of 121.00 paid 50.00 and a purchase invoice of 121.00
/// paid 60.50: both stay partly open, the documents show the payment, the
/// statement posts the settlement in its own entry, and more than the
/// balance is refused.
#[tokio::test]
#[ignore]
async fn partial_settlement_of_sales_and_purchase_invoices() {
    let Some(pool) = seeded().await else {
        return;
    };
    let sale = invoice(&pool, "100.00").await;
    let bill = purchase(&pool, "100.00").await;
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("121.00"), "open".into())
    );
    let (first, lines) = statement(&pool, 1, &["50.00", "-60.50"]).await;
    assert!(matches!(
        allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "50.00").await,
        AllocateOutcome::Allocated(_)
    ));
    assert!(matches!(
        allocate(
            &pool,
            lines[1],
            AllocationTarget::PurchaseInvoice(bill),
            "60.50"
        )
        .await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("71.00"), "partial".into())
    );
    assert_eq!(
        open(&pool, Settled::Purchase, bill).await,
        (m("60.50"), "partial".into())
    );

    // The documents read their payments through the settlement interface.
    let shown = InvoicesRepository::get_full(&pool, sale).await.unwrap();
    assert_eq!(shown.payments.len(), 1);
    assert_eq!(
        (
            shown.payments[0].amount.clone(),
            shown.payments[0].statement_status.as_str()
        ),
        (m("50.00"), "draft")
    );
    assert_eq!(shown.invoice.open_amount, Some(m("71.00")));
    let shown = PurchaseInvoicesRepository::get_full(&pool, bill)
        .await
        .unwrap();
    assert_eq!(shown.payments.len(), 1);
    assert_eq!(shown.payments[0].amount, m("-60.50"));

    // Posting books the settlements in the statement's own entry.
    assert_eq!(post(&pool, first).await, PostOutcome::Posted);
    let entry = statement_entry(&pool, first).await.unwrap();
    assert_eq!(balance(&pool, entry, BANK_ACCOUNT).await, m("-10.50"));
    assert_eq!(balance(&pool, entry, RECEIVABLE).await, m("-50.00"));
    assert_eq!(balance(&pool, entry, PAYABLE).await, m("60.50"));
    assert_eq!(balance(&pool, entry, SUSPENSE).await, m("0.00"));
    let mut conn = pool.acquire().await.unwrap();
    let payments = payments_on(&mut conn, Settled::Sales, sale).await.unwrap();
    assert_eq!(payments[0].statement_status, "posted");
    assert_eq!(payments[0].statement_display_number, "BNK/2026/001");

    // More than the balance is refused; the rest is accepted.
    let (second, lines) = statement(&pool, 2, &["80.00"]).await;
    assert_eq!(
        allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "80.00").await,
        AllocateOutcome::ExceedsOpen
    );
    assert!(matches!(
        allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "71.00").await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("0.00"), "paid".into())
    );
    // The 9.00 left on the line goes to the suspense account.
    assert_eq!(post(&pool, second).await, PostOutcome::Posted);
    let entry = statement_entry(&pool, second).await.unwrap();
    assert_eq!(balance(&pool, entry, SUSPENSE).await, m("-9.00"));
    assert_eq!(bank_entry_numbers(&pool).await, vec![1, 2]);
}

/// A line posted to the suspense account is settled later, then the
/// settlement is reversed: a reversal entry, the balance open again. An
/// allocation made at posting is part of the statement's entry and cannot
/// be taken back alone.
#[tokio::test]
#[ignore]
async fn reversal_of_a_settlement() {
    let Some(pool) = seeded().await else {
        return;
    };
    let sale = invoice(&pool, "100.00").await;
    let (first, lines) = statement(&pool, 1, &["121.00"]).await;
    assert_eq!(post(&pool, first).await, PostOutcome::Posted);
    assert!(matches!(
        allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "121.00").await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("0.00"), "paid".into())
    );
    let (allocation, settled_by) = allocation_of(&pool, lines[0]).await;
    let settled_by = settled_by.expect("a settlement on a posted statement has its entry");
    assert_eq!(balance(&pool, settled_by, SUSPENSE).await, m("121.00"));
    assert_eq!(balance(&pool, settled_by, RECEIVABLE).await, m("-121.00"));

    assert_eq!(
        BankStatementsRepository::unallocate(&pool, allocation, sub())
            .await
            .unwrap(),
        UnallocateOutcome::Removed(first)
    );
    let reversal: Uuid = sqlx::query_scalar(
        "SELECT id FROM accounting_entries WHERE reversal_of_id = $1 AND status = 'posted'",
    )
    .bind(settled_by)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(balance(&pool, reversal, SUSPENSE).await, m("-121.00"));
    assert_eq!(balance(&pool, reversal, RECEIVABLE).await, m("121.00"));
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("121.00"), "open".into())
    );
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        payments_on(&mut conn, Settled::Sales, sale)
            .await
            .unwrap()
            .is_empty()
    );
    drop(conn);
    // Statement, settlement and reversal: three numbers, no gap.
    assert_eq!(bank_entry_numbers(&pool).await, vec![1, 2, 3]);

    // Matched before posting: part of the statement's entry.
    let (second, lines) = statement(&pool, 2, &["21.00"]).await;
    assert!(matches!(
        allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "21.00").await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(post(&pool, second).await, PostOutcome::Posted);
    let (allocation, entry) = allocation_of(&pool, lines[0]).await;
    assert_eq!(entry, None);
    assert_eq!(
        BankStatementsRepository::unallocate(&pool, allocation, sub())
            .await
            .unwrap(),
        UnallocateOutcome::PartOfPosting
    );
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("100.00"), "partial".into())
    );
}

/// Posting and settlement are one transaction: a failure after the entry
/// is posted leaves neither the entry, its number nor the change of the
/// statement or the allocation behind. Done for posting a statement, for a
/// settlement on a posted statement and for its reversal.
#[tokio::test]
#[ignore]
async fn a_failure_rolls_back_posting_and_settlement() {
    let Some(pool) = seeded().await else {
        return;
    };
    let sale = invoice(&pool, "100.00").await;
    let (first, lines) = statement(&pool, 1, &["50.00", "71.00"]).await;
    assert!(matches!(
        allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "50.00").await,
        AllocateOutcome::Allocated(_)
    ));

    // Posting: the entry is posted, then marking the statement fails.
    fail_on(&pool, "bank_statements", "UPDATE OF status").await;
    let at = version(&pool, "bank_statements", first).await;
    assert!(
        BankStatementsRepository::post(&pool, first, at, sub())
            .await
            .is_err()
    );
    stop_failing(&pool, "bank_statements").await;
    assert_eq!(bank_entry_numbers(&pool).await, Vec::<i32>::new());
    assert_eq!(statement_entry(&pool, first).await, None);
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("71.00"), "partial".into())
    );
    assert_eq!(post(&pool, first).await, PostOutcome::Posted);
    assert_eq!(bank_entry_numbers(&pool).await, vec![1]);

    // Settlement on the posted statement: the entry is posted, then the
    // allocation fails.
    fail_on(&pool, "bank_allocations", "INSERT").await;
    assert!(
        BankStatementsRepository::allocate(
            &pool,
            AllocationRequest {
                line_id: lines[1],
                target: AllocationTarget::Invoice(sale),
                amount: m("71.00"),
            },
            sub(),
        )
        .await
        .is_err()
    );
    stop_failing(&pool, "bank_allocations").await;
    assert_eq!(bank_entry_numbers(&pool).await, vec![1]);
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("71.00"), "partial".into())
    );
    assert!(matches!(
        allocate(&pool, lines[1], AllocationTarget::Invoice(sale), "71.00").await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(bank_entry_numbers(&pool).await, vec![1, 2]);

    // Reversal: the reversal entry is posted, then removing the
    // allocation fails.
    let (allocation, _) = allocation_of(&pool, lines[1]).await;
    fail_on(&pool, "bank_allocations", "DELETE").await;
    assert!(
        BankStatementsRepository::unallocate(&pool, allocation, sub())
            .await
            .is_err()
    );
    stop_failing(&pool, "bank_allocations").await;
    let reversals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM accounting_entries WHERE reversal_of_id IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reversals, 0);
    assert_eq!(bank_entry_numbers(&pool).await, vec![1, 2]);
    assert_eq!(
        open(&pool, Settled::Sales, sale).await,
        (m("0.00"), "paid".into())
    );
}

/// A draft sales invoice of `net` plus 21% VAT.
async fn draft_invoice(pool: &PgPool, net: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id)
         VALUES ('invoice', $1, '2026-02-01', '2026-03-01', 'nl', $2::uuid) RETURNING id",
    )
    .bind(CUSTOMER)
    .bind(USER)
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
    id
}

/// Whether the numbers are 1, 2, ... n.
fn gap_free(mut numbers: Vec<i32>) -> bool {
    numbers.sort();
    numbers
        .iter()
        .enumerate()
        .all(|(i, n)| usize::try_from(*n).ok() == Some(i + 1))
}

/// Integrity point 3: the same invoice finalized twice at once, and
/// twelve invoices finalized at once. One final invoice per draft, one
/// posted entry each, and the invoice and entry numbers stay unique and
/// without gaps.
#[tokio::test]
#[ignore]
async fn concurrent_finalizing_numbers_without_gaps() {
    let Some(pool) = seeded().await else {
        return;
    };
    let id = draft_invoice(&pool, "100.00").await;
    let at = version(&pool, "invoices", id).await;
    let (a, b) = tokio::join!(
        InvoicesRepository::finalize(&pool, id, at, sub()),
        InvoicesRepository::finalize(&pool, id, at, sub()),
    );
    let mut outcomes = [a.unwrap(), b.unwrap()];
    outcomes.sort_by_key(|o| format!("{o:?}"));
    assert_eq!(
        outcomes,
        [FinalizeOutcome::AlreadyFinal, FinalizeOutcome::Finalized]
    );
    let entries: i64 =
        sqlx::query_scalar("SELECT count(*) FROM accounting_entries WHERE journal_id = $1")
            .bind(Uuid::from_u128(0xa))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(entries, 1, "one posted entry for the finalized invoice");

    let mut drafts = Vec::new();
    for _ in 0..12 {
        let id = draft_invoice(&pool, "10.00").await;
        drafts.push((id, version(&pool, "invoices", id).await));
    }
    let results = futures_util::future::join_all(
        drafts
            .iter()
            .map(|(id, at)| InvoicesRepository::finalize(&pool, *id, *at, sub())),
    )
    .await;
    for r in results {
        assert_eq!(r.unwrap(), FinalizeOutcome::Finalized);
    }
    let numbers: Vec<i32> =
        sqlx::query_scalar("SELECT number FROM invoices WHERE status = 'final'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(numbers.len(), 13);
    assert!(gap_free(numbers.clone()), "{numbers:?}");
    let entry_numbers: Vec<i32> = sqlx::query_scalar(
        "SELECT number FROM accounting_entries WHERE journal_id = $1 AND status = 'posted'",
    )
    .bind(Uuid::from_u128(0xa))
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(gap_free(entry_numbers.clone()), "{entry_numbers:?}");
}

/// Integrity point 3: manual drafts posted at once in one journal get
/// the numbers 1 to n, each once.
#[tokio::test]
#[ignore]
async fn concurrent_postings_number_without_gaps() {
    use crate::tenant::journal_entries::repository::{JournalEntriesRepository, PostOutcome};
    let Some(pool) = seeded().await else {
        return;
    };
    let mut drafts = Vec::new();
    for n in 0..16u128 {
        let entry = Uuid::from_u128(0xe1000 + n);
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
             VALUES ('{entry}', '00000000-0000-0000-0000-00000000000c',
                     '00000000-0000-0000-0000-0000000f2026', '2026-02-10', '{USER}');
             INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit) VALUES
              ('{entry}', 1, '00000000-0000-0000-0000-00000000a604', 10, 0),
              ('{entry}', 2, '00000000-0000-0000-0000-00000000a440', 0, 10);"
        )))
        .execute(&pool)
        .await
        .unwrap();
        drafts.push((entry, version(&pool, "accounting_entries", entry).await));
    }
    let results = futures_util::future::join_all(
        drafts
            .iter()
            .map(|(id, at)| JournalEntriesRepository::post(&pool, *id, *at, sub())),
    )
    .await;
    for r in results {
        assert!(matches!(r.unwrap(), PostOutcome::Posted(_)));
    }
    let numbers: Vec<i32> = sqlx::query_scalar(
        "SELECT number FROM accounting_entries WHERE journal_id = $1 AND status = 'posted'",
    )
    .bind(Uuid::from_u128(0xc))
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(numbers.len(), 16);
    assert!(gap_free(numbers.clone()), "{numbers:?}");
}

/// Integrity point 3: two bank lines matched to the same invoice at once,
/// each for more than half of it: one is allocated, the other is refused,
/// and the allocations never exceed the invoice.
#[tokio::test]
#[ignore]
async fn concurrent_allocations_never_exceed_the_open_amount() {
    let Some(pool) = seeded().await else {
        return;
    };
    for round in 0..5 {
        let sale = invoice(&pool, "100.00").await;
        let (_, lines) = statement(&pool, 10 + round, &["80.00", "80.00"]).await;
        let (a, b) = tokio::join!(
            allocate(&pool, lines[0], AllocationTarget::Invoice(sale), "80.00"),
            allocate(&pool, lines[1], AllocationTarget::Invoice(sale), "80.00"),
        );
        let allocated = [&a, &b]
            .iter()
            .filter(|o| matches!(o, AllocateOutcome::Allocated(_)))
            .count();
        assert_eq!(allocated, 1, "round {round}: {a:?} {b:?}");
        assert!(
            [&a, &b].contains(&&AllocateOutcome::ExceedsOpen),
            "round {round}: {a:?} {b:?}"
        );
        let (open_amount, _) = open(&pool, Settled::Sales, sale).await;
        assert_eq!(open_amount, m("41.00"), "round {round}");
    }
}

/// Integrity point 2, on the database: random matches of bank lines to
/// three invoices (amounts up to more than an invoice, sometimes undone)
/// never leave an invoice with more allocated than its total, and the
/// open amount is always the total minus what is allocated. Steps:
/// PROPTEST_CASES, else 60.
#[tokio::test]
#[ignore]
async fn random_allocations_never_exceed_an_invoice() {
    let Some(pool) = seeded().await else {
        return;
    };
    let steps: u64 = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let invoices = [
        invoice(&pool, "100.00").await,
        invoice(&pool, "33.33").await,
        invoice(&pool, "0.83").await,
    ];
    // A fixed linear congruential sequence: the run can be repeated.
    let mut state: u64 = 0x5eed;
    let mut next = |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % below
    };
    let mut made: Vec<Uuid> = Vec::new();
    for step in 0..steps {
        let target = invoices[usize::try_from(next(3)).unwrap()];
        if !made.is_empty() && next(4) == 0 {
            let line = made.remove(usize::try_from(next(made.len() as u64)).unwrap());
            let (allocation, _) = allocation_of(&pool, line).await;
            BankStatementsRepository::unallocate(&pool, allocation, sub())
                .await
                .unwrap();
        } else {
            let cents = 1 + next(13_000);
            let amount = format!("{}.{:02}", cents / 100, cents % 100);
            let (_, lines) = statement(
                &pool,
                1000 + i32::try_from(step).unwrap(),
                &[amount.as_str()],
            )
            .await;
            if let AllocateOutcome::Allocated(_) =
                allocate(&pool, lines[0], AllocationTarget::Invoice(target), &amount).await
            {
                made.push(lines[0]);
            }
        }
        for id in invoices {
            let (total, allocated): (BigDecimal, BigDecimal) = sqlx::query_as(
                "SELECT i.total, coalesce((SELECT sum(a.amount) FROM bank_allocations a
                                           WHERE a.invoice_id = i.id), 0)
                 FROM invoices i WHERE i.id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
            let (open_amount, _) = open(&pool, Settled::Sales, id).await;
            assert!(allocated <= total, "step {step}: {allocated} > {total}");
            assert_eq!(open_amount, &total - &allocated, "step {step}");
        }
    }
}
