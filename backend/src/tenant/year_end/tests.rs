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

//! The year-end closing and the opening balance on a real database: the
//! opening balance of the first year with its open items paid in the bank,
//! provisional opening balances in the reports, closing with a profit and
//! with a loss, and the opening entries. Needs a scratch database with all
//! tenant migrations and nothing else (never a real tenant):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_afsl \
//!     cargo test year_end_on_a_database -- --ignored
//!
//! It commits; recreate the scratch database before running it again.

use crate::common::error::RepositoryError;
use crate::tenant::accounting_reports::repository::AccountingReportsRepository;
use crate::tenant::bank_statements::repository::{
    AllocateOutcome, AllocationRequest, AllocationTarget, BankStatementsRepository,
    PostOutcome as BankPost,
};
use crate::tenant::journal_entries::repository::{
    JournalEntriesRepository, PostOutcome as EntryPost, REVERSE_YEAR_END_ENTRY,
};
use crate::tenant::opening_balances::dto::LineData;
use crate::tenant::opening_balances::model::{ALREADY_POSTED, NOT_FIRST_YEAR};
use crate::tenant::opening_balances::repository::{
    DeleteOutcome, OpeningBalancesRepository, PostOutcome, SaveOutcome,
};
use crate::tenant::year_end::ledger::Balance;
use crate::tenant::year_end::repository::{CloseOutcome, YearEndRepository};
use crate::tenant::year_end::rules::Allocation;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::str::FromStr;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";

const SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO accounting_accounts (code, name, created_by_id)
SELECT code, name, '00000000-0000-0000-0000-000000000001' FROM (VALUES
 ('100', 'Geplaatst kapitaal'), ('130', 'Wettelijke reserve'), ('14', 'Overgedragen resultaat'),
 ('400000', 'Klanten'), ('440000', 'Leveranciers'), ('471', 'Dividenden'), ('499', 'Wachtrekening'),
 ('550', 'Bank'), ('604', 'Handelsgoederen'), ('700', 'Verkopen'),
 ('690', 'Overgedragen verlies'), ('6920', 'Toevoeging wettelijke reserve'),
 ('693', 'Over te dragen winst'), ('694', 'Vergoeding van het kapitaal'),
 ('790', 'Overgedragen winst'), ('793', 'Over te dragen verlies')) AS a (code, name);
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2028', '2028', '2028-01-01', '2028-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000c', 'DIV', 'Diverse', 'miscellaneous', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000e', 'OPE', 'Opening', 'opening', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id)
SELECT '00000000-0000-0000-0000-00000000000b', 'BNK', 'Bank', 'financial', id, 'BE71096123456769',
       '00000000-0000-0000-0000-000000000001'
FROM accounting_accounts WHERE code = '550';
INSERT INTO customers (id, name, status, customer_type, vat_number, iban, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant', 'active', 'company', 'BE0987654321', NULL, true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0002', 'Leverancier', 'active', 'company', 'BE0111222333', 'BE68539007547034', false, true, '00000000-0000-0000-0000-000000000001');
"#;

const Y2026: Uuid = Uuid::from_u128(0xf2026);
const Y2027: Uuid = Uuid::from_u128(0xf2027);
const Y2028: Uuid = Uuid::from_u128(0xf2028);
const KLANT: Uuid = Uuid::from_u128(0xc0001);
const LEVERANCIER: Uuid = Uuid::from_u128(0xc0002);

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap()
}

fn date(text: &str) -> NaiveDate {
    NaiveDate::from_str(text).unwrap()
}

async fn account(pool: &PgPool, code: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM accounting_accounts WHERE code = $1")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Books an ordinary entry in DIV: (account code, contact, debit, credit).
async fn book(pool: &PgPool, day: &str, lines: &[(&str, Option<Uuid>, &str, &str)]) {
    let sub = Uuid::parse_str(USER).unwrap();
    let (id, updated_at): (Uuid, DateTime<Utc>) = sqlx::query_as(
        "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
         SELECT '00000000-0000-0000-0000-00000000000c', y.id, $1::date, 'Test', $2::uuid
         FROM accounting_fiscal_years y WHERE $1::date BETWEEN y.start_date AND y.end_date
         RETURNING id, updated_at",
    )
    .bind(day)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    for (n, (code, contact, debit, credit)) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, description, debit, credit, customer_id)
             SELECT $1, $2, id, '', $4::numeric, $5::numeric, $6 FROM accounting_accounts WHERE code = $3",
        )
        .bind(id)
        .bind(n as i32 + 1)
        .bind(code)
        .bind(debit)
        .bind(credit)
        .bind(contact)
        .execute(pool)
        .await
        .unwrap();
    }
    let outcome = JournalEntriesRepository::post(pool, id, updated_at, sub)
        .await
        .unwrap();
    assert!(matches!(outcome, EntryPost::Posted(_)), "{outcome:?}");
}

/// (code, contact, amount) of balances, amounts with two decimals.
fn summary(balances: &[Balance]) -> Vec<(String, Option<Uuid>, String)> {
    balances
        .iter()
        .map(|b| {
            (
                b.account_code.clone(),
                b.customer_id,
                format!("{:.2}", b.amount),
            )
        })
        .collect()
}

fn row(code: &str, contact: Option<Uuid>, amount: &str) -> (String, Option<Uuid>, String) {
    (code.to_string(), contact, amount.to_string())
}

/// The lines of the entry of a kind in a fiscal year as (code, contact,
/// debit - credit).
async fn entry_of(pool: &PgPool, kind: &str, year: Uuid) -> Vec<(String, Option<Uuid>, String)> {
    let rows: Vec<(String, Option<Uuid>, BigDecimal)> = sqlx::query_as(
        "SELECT a.code, l.customer_id, l.debit - l.credit
         FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE e.kind = $1 AND e.fiscal_year_id = $2 AND e.status = 'posted'
         ORDER BY a.code, l.customer_id NULLS FIRST",
    )
    .bind(kind)
    .bind(year)
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(code, contact, amount)| (code, contact, format!("{amount:.2}")))
        .collect()
}

#[tokio::test]
#[ignore]
async fn year_end_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();

    // --- Opening balance of the first year (9b) ---
    let line = |code: Uuid,
                contact: Option<Uuid>,
                debit: &str,
                credit: &str,
                document: Option<&str>,
                reference: Option<&str>| LineData {
        account_id: code,
        customer_id: contact,
        debit: d(debit),
        credit: d(credit),
        document_number: document.map(str::to_string),
        document_date: document.map(|_| date("2025-12-15")),
        due_date: None,
        payment_reference: reference.map(str::to_string),
        currency: None,
    };
    let (a100, a400, a440, a550) = (
        account(&pool, "100").await,
        account(&pool, "400000").await,
        account(&pool, "440000").await,
        account(&pool, "550").await,
    );
    let mut lines = vec![
        line(a550, None, "1000.00", "0", None, None),
        line(
            a400,
            Some(KLANT),
            "121.00",
            "0",
            Some("F-1"),
            Some("090933755493"),
        ),
        line(a440, Some(LEVERANCIER), "0", "60.50", Some("L-9"), None),
        line(a100, None, "0", "1000.00", None, None),
    ];
    let repo: &dyn OpeningBalancesRepository = &pool;
    assert_eq!(
        repo.save(Y2027, None, lines.clone(), sub).await.unwrap(),
        SaveOutcome::NotAllowed(NOT_FIRST_YEAR)
    );
    assert_eq!(
        repo.save(Y2026, None, lines.clone(), sub).await.unwrap(),
        SaveOutcome::Saved
    );
    assert_eq!(
        repo.save(Y2026, None, lines.clone(), sub).await.unwrap(),
        SaveOutcome::Changed
    );
    // A draft opening balance blocks the closing of its year.
    let counts = YearEndRepository::state(&pool, Y2026).await.unwrap().counts;
    assert_eq!(counts.opening_balance_draft, 1);
    let state = repo.state(Y2026).await.unwrap();
    let version = state.header.as_ref().unwrap().updated_at;
    assert_eq!(state.lines.len(), 4);
    assert_eq!(state.refusal(), None);
    assert_eq!(
        repo.post(Y2026, version, sub).await.unwrap(),
        PostOutcome::Unbalanced
    );
    lines[3].credit = d("1060.50");
    assert_eq!(
        repo.save(Y2026, Some(version), lines.clone(), sub)
            .await
            .unwrap(),
        SaveOutcome::Saved
    );
    let version = repo.state(Y2026).await.unwrap().header.unwrap().updated_at;
    assert_eq!(
        repo.post(Y2026, version, sub).await.unwrap(),
        PostOutcome::Posted
    );
    let state = repo.state(Y2026).await.unwrap();
    assert_eq!(state.refusal(), Some(ALREADY_POSTED));
    assert_eq!(
        state.header.unwrap().entry_display_number.as_deref(),
        Some("OPE/2026/00001")
    );
    assert_eq!(
        repo.delete(Y2026).await.unwrap(),
        DeleteOutcome::NotAllowed(ALREADY_POSTED)
    );
    assert_eq!(
        entry_of(&pool, "opening_balance", Y2026).await,
        vec![
            row("100", None, "-1060.50"),
            row("400000", Some(KLANT), "121.00"),
            row("440000", Some(LEVERANCIER), "-60.50"),
            row("550", None, "1000.00"),
        ]
    );
    let items = repo.open_items(None, true).await.unwrap();
    assert_eq!(items.len(), 2);
    assert!(
        items
            .iter()
            .any(|i| i.document_number == "F-1" && i.incoming)
    );
    assert!(
        items
            .iter()
            .any(|i| i.document_number == "L-9" && !i.incoming)
    );

    // --- The open items paid in the bank ---
    let statement: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000b', 1, 2026, 1000, '2026-01-01', 1060.50,
                 '2026-02-10', 'test.cod', $1::uuid) RETURNING id",
    )
    .bind(USER)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
             counterparty_name, counterparty_iban, structured_reference) VALUES
         ($1, 1, '2026-02-05', 121.00, 'Klant', NULL, '090933755493'),
         ($1, 2, '2026-02-10', -60.50, 'Leverancier', 'BE68539007547034', NULL)",
    )
    .bind(statement)
    .execute(&pool)
    .await
    .unwrap();
    let bank: &dyn BankStatementsRepository = &pool;
    let full = bank.get_full(statement).await.unwrap();
    let first = &full.lines[0];
    let second = &full.lines[1];
    let f1 = first.suggestions[0].target_id;
    assert_eq!(
        (
            first.suggestions[0].target.as_str(),
            first.suggestions[0].reason.as_str(),
            first.suggestions[0].label.as_str()
        ),
        ("opening_item", "structured_reference", "F-1")
    );
    let l9 = second.suggestions[0].target_id;
    assert_eq!(
        (
            second.suggestions[0].target.as_str(),
            second.suggestions[0].reason.as_str()
        ),
        ("opening_item", "contact_iban")
    );
    let allocate = |line_id: Uuid, item: Uuid, amount: &str| AllocationRequest {
        line_id,
        target: AllocationTarget::OpeningItem(item),
        amount: d(amount),
    };
    assert_eq!(
        bank.allocate(allocate(second.line.id, f1, "60.50"), sub)
            .await
            .unwrap(),
        AllocateOutcome::WrongDirection
    );
    assert_eq!(
        bank.allocate(allocate(first.line.id, f1, "121.00"), sub)
            .await
            .unwrap(),
        AllocateOutcome::Allocated(statement)
    );
    assert_eq!(
        bank.allocate(allocate(second.line.id, l9, "60.50"), sub)
            .await
            .unwrap(),
        AllocateOutcome::Allocated(statement)
    );
    let full = bank.get_full(statement).await.unwrap();
    assert_eq!(
        full.lines[0].allocations[0]
            .document_display_number
            .as_deref(),
        Some("F-1")
    );
    assert_eq!(full.lines[0].allocations[0].opening_item_id, Some(f1));
    assert_eq!(
        bank.post(statement, full.statement.updated_at, sub)
            .await
            .unwrap(),
        BankPost::Posted
    );
    assert_eq!(repo.open_items(None, true).await.unwrap(), vec![]);
    let paid = repo.open_items(Some(KLANT), false).await.unwrap();
    assert_eq!(paid[0].payment_status, "paid");

    // --- A year of business: profit 200, a customer and a supplier open ---
    book(
        &pool,
        "2026-03-01",
        &[
            ("400000", Some(KLANT), "300", "0"),
            ("700", None, "0", "300"),
        ],
    )
    .await;
    book(
        &pool,
        "2026-04-01",
        &[
            ("604", None, "100", "0"),
            ("440000", Some(LEVERANCIER), "0", "100"),
        ],
    )
    .await;

    // Provisional opening of 2027: the result of 2026 on 14.
    let reports: &dyn AccountingReportsRepository = &pool;
    assert_eq!(reports.provisional_opening(Y2026).await.unwrap(), None);
    let provisional = reports.provisional_opening(Y2027).await.unwrap().unwrap();
    assert_eq!(
        summary(&provisional),
        vec![
            row("100", None, "-1060.50"),
            row("14", None, "-200.00"),
            row("400000", Some(KLANT), "300.00"),
            row("440000", Some(LEVERANCIER), "-100.00"),
            row("550", None, "1060.50"),
        ]
    );

    // --- Closing 2026 with a profit: reserve 10, dividend 50, 140 on ---
    let year_end: &dyn YearEndRepository = &pool;
    let state = year_end.state(Y2026).await.unwrap();
    assert_eq!(format!("{:.2}", state.result_of_year), "200.00");
    assert_eq!(format!("{:.2}", state.carried_forward), "0.00");
    assert_eq!(state.counts.opening_balance_draft, 0);
    // 2027 waits for 2026.
    let later = year_end.state(Y2027).await.unwrap();
    assert_eq!(later.counts.previous_open, 1);
    assert_eq!(
        year_end
            .close(
                Y2027,
                later.fiscal_year.updated_at,
                d("0"),
                Allocation::default(),
                sub
            )
            .await
            .unwrap(),
        CloseOutcome::Blocked(vec!["previous_open".into()])
    );
    let allocation = Allocation {
        legal_reserve: d("10"),
        dividend: d("50"),
        ..Default::default()
    };
    assert_eq!(
        year_end
            .close(Y2026, Utc::now(), d("200"), allocation.clone(), sub)
            .await
            .unwrap(),
        CloseOutcome::Changed
    );
    assert_eq!(
        year_end
            .close(
                Y2026,
                state.fiscal_year.updated_at,
                d("199.99"),
                allocation.clone(),
                sub
            )
            .await
            .unwrap(),
        CloseOutcome::ResultChanged
    );
    let outcome = year_end
        .close(
            Y2026,
            state.fiscal_year.updated_at,
            d("200"),
            allocation.clone(),
            sub,
        )
        .await
        .unwrap();
    let CloseOutcome::Closed {
        allocation_entry_id: Some(allocation_entry),
        opening_entry_id: Some(opening_entry),
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        entry_of(&pool, "allocation", Y2026).await,
        vec![
            row("130", None, "-10.00"),
            row("14", None, "-140.00"),
            row("471", None, "-50.00"),
            row("6920", None, "10.00"),
            row("693", None, "140.00"),
            row("694", None, "50.00"),
        ]
    );
    assert_eq!(
        entry_of(&pool, "opening", Y2027).await,
        vec![
            row("100", None, "-1060.50"),
            row("130", None, "-10.00"),
            row("14", None, "-140.00"),
            row("400000", Some(KLANT), "300.00"),
            row("440000", Some(LEVERANCIER), "-100.00"),
            row("471", None, "-50.00"),
            row("550", None, "1060.50"),
        ]
    );
    // Closed once; the year-end entries are not reversed; 2027 has its
    // opening entry now.
    let state = year_end.state(Y2026).await.unwrap();
    assert_eq!(state.fiscal_year.status, "closed");
    // The preview of the closed year still shows the year before its
    // allocation.
    assert_eq!(format!("{:.2}", state.result_of_year), "200.00");
    assert_eq!(format!("{:.2}", state.carried_forward), "0.00");
    assert_eq!(state.counts.allocation_accounts_used, 0);
    // The closing page links both entries after a reload.
    assert_eq!(state.allocation_entry_id, Some(allocation_entry));
    assert_eq!(state.opening_entry_id, Some(opening_entry));
    assert_eq!(
        year_end
            .close(
                Y2026,
                state.fiscal_year.updated_at,
                d("200"),
                allocation,
                sub
            )
            .await
            .unwrap(),
        CloseOutcome::Blocked(vec!["already_closed".into()])
    );
    let reversal = JournalEntriesRepository::reverse(
        &pool,
        allocation_entry,
        date("2027-01-01"),
        Y2027,
        "Test".into(),
        sub,
    )
    .await;
    assert!(
        matches!(reversal, Err(RepositoryError::VatRule(m)) if m == REVERSE_YEAR_END_ENTRY),
        "{reversal:?}"
    );
    assert_eq!(reports.provisional_opening(Y2027).await.unwrap(), None);
    let trial = reports.trial_balance(Y2027, None).await.unwrap();
    assert!(
        trial
            .iter()
            .any(|r| r.account_code == "14" && r.credit == d("140"))
    );

    // --- 2027: a loss of 230 against the 140 brought forward ---
    book(
        &pool,
        "2027-05-01",
        &[("604", None, "230", "0"), ("550", None, "0", "230")],
    )
    .await;
    let provisional = reports.provisional_opening(Y2028).await.unwrap().unwrap();
    assert!(
        provisional
            .iter()
            .any(|b| b.account_code == "14" && b.amount == d("90"))
    );
    let state = year_end.state(Y2027).await.unwrap();
    assert_eq!(format!("{:.2}", state.result_of_year), "-230.00");
    assert_eq!(format!("{:.2}", state.carried_forward), "140.00");
    let outcome = year_end
        .close(
            Y2027,
            state.fiscal_year.updated_at,
            d("-90"),
            Allocation::default(),
            sub,
        )
        .await
        .unwrap();
    assert!(
        matches!(outcome, CloseOutcome::Closed { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        entry_of(&pool, "allocation", Y2027).await,
        vec![
            row("14", None, "230.00"),
            row("790", None, "-140.00"),
            row("793", None, "-90.00"),
        ]
    );
    let opening = entry_of(&pool, "opening", Y2028).await;
    assert!(opening.contains(&row("14", None, "90.00")), "{opening:?}");
    assert!(opening.contains(&row("550", None, "830.50")), "{opening:?}");
    // 2028 is the last year: no next year to open.
    let state = year_end.state(Y2028).await.unwrap();
    assert!(state.next_fiscal_year.is_none());
}

/// Integrity point 3: the year-end closing and a closing VAT return on the
/// shared miscellaneous journal at the same time. The year-end closing
/// reads the VAT lock date first, as every posting does, so it waits for
/// the VAT closing (which holds the settings row and then locks the
/// journal for its settlement entry) instead of deadlocking, and closes
/// after it.
#[tokio::test]
#[ignore]
async fn year_end_waits_for_a_closing_vat_return() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    book(
        &pool,
        "2026-03-01",
        &[("550", None, "100", "0"), ("700", None, "0", "100")],
    )
    .await;
    let state = YearEndRepository::state(&pool, Y2026).await.unwrap();

    let mut vat_closing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM invoicing_settings FOR UPDATE")
        .execute(&mut *vat_closing)
        .await
        .unwrap();
    let other = pool.clone();
    let updated_at = state.fiscal_year.updated_at;
    let year_end = tokio::spawn(async move {
        YearEndRepository::close(
            &other,
            Y2026,
            updated_at,
            d("100"),
            Allocation::default(),
            sub,
        )
        .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!year_end.is_finished(), "the year-end closing did not wait");
    sqlx::query("SELECT id FROM accounting_journals WHERE id = $1 FOR UPDATE")
        .bind(Uuid::from_u128(0xc))
        .execute(&mut *vat_closing)
        .await
        .unwrap();
    vat_closing.commit().await.unwrap();
    let outcome = year_end.await.unwrap().unwrap();
    assert!(
        matches!(outcome, CloseOutcome::Closed { .. }),
        "{outcome:?}"
    );
}
