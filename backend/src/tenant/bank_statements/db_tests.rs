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

//! Automatic matching of a new statement on a real database (issue #8):
//! when the structured reference points to one document and the IBAN and
//! amount to another, the line is left for the user. Needs a scratch
//! database with all tenant migrations and nothing else:
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_bank \
//!     cargo test conflicting_evidence -- --ignored
//!
//! It commits; recreate the scratch database before running it again.

use crate::tenant::bank_statements::repository::{BankStatementsRepository, auto_match};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";
const REFERENCE: &str = "090933755493";
const IBAN_B: &str = "BE68539007547034";

/// Supplier A with an opening payable of 100.00 carrying REFERENCE;
/// supplier B (IBAN_B) with a final purchase invoice of 100.00.
const SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000a0440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000a0550', '550', 'Bank', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000e', 'OPE', 'Opening', 'opening', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000b', 'BNK', 'Bank', 'financial', '00000000-0000-0000-0000-0000000a0550',
  'BE71096123456769', '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, iban, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c000a', 'Leverancier A', 'active', 'company', NULL, false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c000b', 'Leverancier B', 'active', 'company', 'BE68539007547034', false, true, '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000e', '00000000-0000-0000-0000-0000000f2026', '2026-01-01', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2026', '2026-01-20', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (id, entry_id, line_no, account_id, credit, customer_id) VALUES
 ('00000000-0000-0000-0000-0000000e1001', '00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-0000000a0440', 100, '00000000-0000-0000-0000-0000000c000a');
INSERT INTO opening_balances (id, fiscal_year_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ba001', '00000000-0000-0000-0000-0000000f2026', '00000000-0000-0000-0000-000000000001');
INSERT INTO opening_balance_lines (id, opening_balance_id, line_no, account_id, credit, customer_id, document_number) VALUES
 ('00000000-0000-0000-0000-0000000ba101', '00000000-0000-0000-0000-0000000ba001', 1, '00000000-0000-0000-0000-0000000a0440', 100, '00000000-0000-0000-0000-0000000c000a', 'A-1');
INSERT INTO opening_items (id, line_id, entry_id, account_id, customer_id, document_number, document_date,
    due_date, incoming, amount, payment_reference) VALUES
 ('00000000-0000-0000-0000-0000000d000a', '00000000-0000-0000-0000-0000000ba101', '00000000-0000-0000-0000-0000000e0001',
  '00000000-0000-0000-0000-0000000a0440', '00000000-0000-0000-0000-0000000c000a', 'A-1', '2025-12-15', '2026-01-31',
  false, 100.00, '090933755493');
-- A final purchase invoice without lines or posted entry: only its open
-- amount matters here, so the guard is off for this one insert.
ALTER TABLE purchase_invoices DISABLE TRIGGER purchase_invoices_guard;
INSERT INTO purchase_invoices (id, kind, status, supplier_id, supplier_number, invoice_date, due_date, number, year,
    journal_entry_id, finalized_at, supplier, total, total_net, total_vat, total_deductible_vat, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000d000b', 'invoice', 'final', '00000000-0000-0000-0000-0000000c000b', 'B-7',
  '2026-01-20', '2026-02-20', 1, 2026, '00000000-0000-0000-0000-0000000e0002', now(),
  '{"name": "Leverancier B"}', 100.00, 100.00, 0, 0, '00000000-0000-0000-0000-000000000001');
ALTER TABLE purchase_invoices ENABLE TRIGGER purchase_invoices_guard;
"#;

#[tokio::test]
#[ignore]
async fn conflicting_evidence_is_left_for_the_user() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let statement: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000b', 1, 2026, 1000, '2026-01-31', 700,
                 '2026-02-10', 'test.cod', $1::uuid) RETURNING id",
    )
    .bind(USER)
    .fetch_one(&pool)
    .await
    .unwrap();
    // 1: reference of A, IBAN and amount of B: both survive.
    // 2: IBAN and amount of B only. 3: reference of A only.
    sqlx::query(
        "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
             counterparty_name, counterparty_iban, structured_reference) VALUES
         ($1, 1, '2026-02-05', -100.00, 'Leverancier B', $2, $3),
         ($1, 2, '2026-02-06', -100.00, 'Leverancier B', $2, NULL),
         ($1, 3, '2026-02-07', -100.00, 'Leverancier A', NULL, $3)",
    )
    .bind(statement)
    .bind(IBAN_B)
    .bind(REFERENCE)
    .execute(&pool)
    .await
    .unwrap();

    // Before matching, line 1 has both proposals.
    let bank: &dyn BankStatementsRepository = &pool;
    let full = bank.get_full(statement).await.unwrap();
    let reasons: Vec<(&str, &str)> = full.lines[0]
        .suggestions
        .iter()
        .map(|s| (s.target.as_str(), s.reason.as_str()))
        .collect();
    assert!(
        reasons.contains(&("opening_item", "structured_reference"))
            && reasons.contains(&("purchase_invoice", "supplier_iban")),
        "{reasons:?}"
    );

    let mut conn = pool.acquire().await.unwrap();
    let matched = auto_match(&mut conn, statement, sub).await.unwrap();
    assert_eq!(matched, 2);
    let full = bank.get_full(statement).await.unwrap();
    let allocated: Vec<(i32, Option<Uuid>, Option<Uuid>)> = full
        .lines
        .iter()
        .flat_map(|l| {
            l.allocations
                .iter()
                .map(|a| (l.line.line_no, a.purchase_invoice_id, a.opening_item_id))
        })
        .collect();
    assert_eq!(
        allocated,
        vec![
            (2, Some(Uuid::from_u128(0xd000b)), None),
            (3, None, Some(Uuid::from_u128(0xd000a))),
        ]
    );
    // Line 1 is still open and proposes nothing automatic any more.
    assert!(full.lines[0].allocations.is_empty());
}
