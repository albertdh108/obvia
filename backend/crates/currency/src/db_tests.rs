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

//! Foreign currencies on a real database (backlog 13): an invoice in US
//! dollars paid at another rate books the exchange difference on 654 or
//! 754; a partial payment settles its share of the booked value. Needs a
//! scratch database with all tenant migrations (`backend/testing/db_tests.sh`).
//! The rates are fictional.

use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use obvia::tenant::bank_statements::repository::{
    AllocateOutcome, AllocationRequest, AllocationTarget, BankStatementsRepository, PostOutcome,
};
use obvia::tenant::invoices::repository::{FinalizeOutcome, InvoicesRepository};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";
const BANK: Uuid = Uuid::from_u128(0xb);
const CUSTOMER: Uuid = Uuid::from_u128(0xc0001);
const RECEIVABLE: Uuid = Uuid::from_u128(0xa400);
const BANK_ACCOUNT: Uuid = Uuid::from_u128(0xa550);
const LOSS: Uuid = Uuid::from_u128(0xa654);
const GAIN: Uuid = Uuid::from_u128(0xa754);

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
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a654', '654', 'Wisselresultaten (kosten)', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a754', '754', 'Wisselresultaten (opbrengsten)', '00000000-0000-0000-0000-000000000001');
UPDATE currency_settings SET gain_account_id = '00000000-0000-0000-0000-00000000a754',
 loss_account_id = '00000000-0000-0000-0000-00000000a654';
INSERT INTO company_currencies (currency_code) VALUES ('USD');
INSERT INTO currency_rates (currency_code, rate_date, rate, source) VALUES
 ('USD', '2026-02-01', 1.10, 'manual'),
 ('USD', '2026-02-10', 1.20, 'manual'),
 ('USD', '2026-02-20', 1.00, 'manual');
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
    crate::register_hooks();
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

/// A final invoice in US dollars of `net` plus 21% VAT, dated 1 February
/// (rate 1.10 of the table).
async fn usd_invoice(pool: &PgPool, net: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id,
             currency_code)
         VALUES ('invoice', $1, '2026-02-01', '2026-03-01', 'nl', $2::uuid, 'USD') RETURNING id",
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

/// A draft statement with one line per (date, amount in EUR).
async fn statement(pool: &PgPool, sequence: i32, lines: &[(&str, &str)]) -> (Uuid, Vec<Uuid>) {
    let total: BigDecimal = lines.iter().map(|(_, a)| m(a)).sum();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ($1, $2, 2026, 0, $4::date, $3, $4::date, 'test.cod', $5::uuid) RETURNING id",
    )
    .bind(BANK)
    .bind(sequence)
    .bind(total)
    .bind(lines[0].0)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (no, (date, amount)) in lines.iter().enumerate() {
        let line: Uuid = sqlx::query_scalar(
            "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
                 counterparty_name)
             VALUES ($1, $2, $3::date, $4::numeric, 'Klant') RETURNING id",
        )
        .bind(id)
        .bind(i32::try_from(no).unwrap() + 1)
        .bind(date)
        .bind(amount)
        .fetch_one(pool)
        .await
        .unwrap();
        ids.push(line);
    }
    (id, ids)
}

async fn allocate(pool: &PgPool, line: Uuid, invoice: Uuid, amount: &str) -> AllocateOutcome {
    BankStatementsRepository::allocate(
        pool,
        AllocationRequest {
            line_id: line,
            target: AllocationTarget::Invoice(invoice),
            amount: m(amount),
        },
        sub(),
    )
    .await
    .unwrap()
}

async fn post(pool: &PgPool, statement: Uuid) -> Uuid {
    let at = version(pool, "bank_statements", statement).await;
    assert_eq!(
        BankStatementsRepository::post(pool, statement, at, sub())
            .await
            .unwrap(),
        PostOutcome::Posted
    );
    sqlx::query_scalar("SELECT journal_entry_id FROM bank_statements WHERE id = $1")
        .bind(statement)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Debit minus credit of an entry on an account.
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

/// Open in dollars, open in euro, status.
async fn open(pool: &PgPool, invoice: Uuid) -> (BigDecimal, BigDecimal, String) {
    sqlx::query_as(
        "SELECT open_amount, open_amount_company, payment_status FROM invoice_open_amounts
         WHERE id = $1",
    )
    .bind(invoice)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// 1000 USD + 210 VAT at 1.10: 1100.00 EUR booked (VAT 190.91 EUR).
/// Paid on 10 February with 1008.33 EUR (1210 USD at 1.20): the
/// receivable goes off at 1100.00, the loss of 91.67 goes to 654.
#[tokio::test]
#[ignore]
async fn a_dollar_invoice_paid_at_another_rate_books_the_difference() {
    let Some(pool) = seeded().await else {
        return;
    };
    let invoice = usd_invoice(&pool, "1000").await;
    let (total, company, vat_company, rate): (
        BigDecimal,
        Option<BigDecimal>,
        Option<BigDecimal>,
        BigDecimal,
    ) = sqlx::query_as(
        "SELECT total, total_company, total_vat_company, currency_rate FROM invoices WHERE id = $1",
    )
    .bind(invoice)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(total, m("1210.00"));
    assert_eq!(rate, m("1.10"));
    assert_eq!(company, Some(m("1100.00")));
    assert_eq!(vat_company, Some(m("190.91")));
    // The posting is in euro, with the dollars beside the receivable.
    let (debit, usd): (BigDecimal, Option<BigDecimal>) = sqlx::query_as(
        "SELECT l.debit, l.amount_currency FROM accounting_entry_lines l
         JOIN invoices i ON i.journal_entry_id = l.entry_id
         WHERE i.id = $1 AND l.account_id = $2",
    )
    .bind(invoice)
    .bind(RECEIVABLE)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((debit, usd), (m("1100.00"), Some(m("1210.00"))));
    assert_eq!(
        open(&pool, invoice).await,
        (m("1210.00"), m("1100.00"), "open".into())
    );

    let (statement, lines) = statement(&pool, 1, &[("2026-02-10", "1008.33")]).await;
    assert!(matches!(
        allocate(&pool, lines[0], invoice, "1008.33").await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(
        open(&pool, invoice).await,
        (m("0.00"), m("0.00"), "paid".into())
    );
    let entry = post(&pool, statement).await;
    assert_eq!(balance(&pool, entry, BANK_ACCOUNT).await, m("1008.33"));
    assert_eq!(balance(&pool, entry, RECEIVABLE).await, m("-1100.00"));
    assert_eq!(balance(&pool, entry, LOSS).await, m("91.67"));
    assert_eq!(balance(&pool, entry, GAIN).await, m("0.00"));
}

/// The same invoice paid in two parts: 500 EUR at 1.20 settles 600 USD
/// and 545.45 EUR of the booked value (loss 45.45); the rest, 610 USD
/// paid with 610 EUR at 1.00, settles the remaining 554.55 EUR (gain
/// 55.45). Together the receivable is off at exactly 1100.00.
#[tokio::test]
#[ignore]
async fn partial_payments_settle_their_share_of_the_booked_value() {
    let Some(pool) = seeded().await else {
        return;
    };
    let invoice = usd_invoice(&pool, "1000").await;
    let (first, lines) = statement(&pool, 1, &[("2026-02-10", "500.00")]).await;
    assert!(matches!(
        allocate(&pool, lines[0], invoice, "500.00").await,
        AllocateOutcome::Allocated(_)
    ));
    assert_eq!(
        open(&pool, invoice).await,
        (m("610.00"), m("554.55"), "partial".into())
    );
    let entry = post(&pool, first).await;
    assert_eq!(balance(&pool, entry, RECEIVABLE).await, m("-545.45"));
    assert_eq!(balance(&pool, entry, LOSS).await, m("45.45"));

    let (second, lines) = statement(&pool, 2, &[("2026-02-20", "610.00")]).await;
    assert_eq!(
        allocate(&pool, lines[0], invoice, "610.00").await,
        AllocateOutcome::Allocated(second)
    );
    assert_eq!(
        open(&pool, invoice).await,
        (m("0.00"), m("0.00"), "paid".into())
    );
    let entry = post(&pool, second).await;
    assert_eq!(balance(&pool, entry, RECEIVABLE).await, m("-554.55"));
    assert_eq!(balance(&pool, entry, GAIN).await, m("-55.45"));
    let off: BigDecimal = sqlx::query_scalar(
        "SELECT sum(credit - debit)::NUMERIC(15, 2) FROM accounting_entry_lines
         WHERE account_id = $1 AND entry_id <> (SELECT journal_entry_id FROM invoices WHERE id = $2)",
    )
    .bind(RECEIVABLE)
    .bind(invoice)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(off, m("1100.00"));
}

/// Without the module (switched off) a dollar invoice cannot be finalized.
#[tokio::test]
#[ignore]
async fn a_foreign_invoice_needs_the_module() {
    let Some(pool) = seeded().await else {
        return;
    };
    sqlx::query("UPDATE company_modules SET active = false WHERE module = 'currency'")
        .execute(&pool)
        .await
        .unwrap();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id,
             currency_code)
         VALUES ('invoice', $1, '2026-02-01', '2026-03-01', 'nl', $2::uuid, 'USD') RETURNING id",
    )
    .bind(CUSTOMER)
    .bind(USER)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id,
             net, vat_rate)
         VALUES ($1, 1, 'Line', 1, 100, '00000000-0000-0000-0000-000000000021', 100, 21)",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    let at = version(&pool, "invoices", id).await;
    assert_eq!(
        InvoicesRepository::finalize(&pool, id, at, sub())
            .await
            .unwrap(),
        FinalizeOutcome::Rule(obvia::tenant::document_currency::CURRENCY_INACTIVE)
    );
}
