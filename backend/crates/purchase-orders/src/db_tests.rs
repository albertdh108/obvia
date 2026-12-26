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

//! Purchase orders on a real database: receipts with backorders and
//! returns, bills under both control policies, over-billing, the price
//! tolerance, approval, and the price difference against the stock
//! valuation with part of the goods already sold. Needs a scratch
//! database with all tenant migrations and nothing else
//! (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test -p obvia-purchase-orders db_tests -- --ignored
//!
//! The flows follow Odoo 18 `purchase` `test_purchase_order` /
//! `test_purchase_invoice` and `purchase_stock` `test_stockvaluation`
//! (LGPL-3.0): the scenarios and the expected quantities and values are
//! taken over; the code is written for Obvia.

use crate::dto::*;
use crate::matching;
use crate::model::*;
use crate::repository::{self as repo};
use bigdecimal::BigDecimal;
use chrono::{Datelike, NaiveDate, Utc};
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::invoices::repository::FinalizeOutcome;
use obvia::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use pretty_assertions::assert_eq;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const USER: Uuid = Uuid::from_u128(1);
const BOUT: Uuid = Uuid::from_u128(0xa1);
const MOER: Uuid = Uuid::from_u128(0xa2);
const W1: Uuid = Uuid::from_u128(0xe1);
const VAT21: Uuid = Uuid::from_u128(0x21);
const SUPPLIER: Uuid = Uuid::from_u128(0xc1);
const STOCK: Uuid = Uuid::from_u128(0x340);
const PURCHASES: Uuid = Uuid::from_u128(0x604);
const COGS: Uuid = Uuid::from_u128(0x6094);
const DIV: Uuid = Uuid::from_u128(0xd);

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO units_of_measure (id, unit_of_measure, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000f1', 'st', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
INSERT INTO products (id, name, unit_of_measure_id, default_tax_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000a1', 'Bout', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000021', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000a2', 'Moer', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000021', '00000000-0000-0000-0000-000000000001');
INSERT INTO warehouses (id, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000e1', 'Gent', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000340', '340', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000604', '604', 'Aankopen handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000006094', '6094', 'Voorraadwijziging handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000440', '440', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000411', '411', 'Terug te vorderen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000451', '451', 'Te betalen btw', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
SELECT '00000000-0000-0000-0000-0000000f0001', extract(year FROM current_date)::text,
       date_trunc('year', current_date)::date,
       (date_trunc('year', current_date) + interval '1 year - 1 day')::date,
       '00000000-0000-0000-0000-000000000001';
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000b', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 purchase_journal_id = '00000000-0000-0000-0000-00000000000b',
 payable_account_id = '00000000-0000-0000-0000-000000000440',
 deductible_vat_account_id = '00000000-0000-0000-0000-000000000411',
 vat_account_id = '00000000-0000-0000-0000-000000000451';
INSERT INTO customers (id, name, status, customer_type, is_customer, is_supplier, expense_account_id, email, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000c1', 'Leverancier BV', 'active', 'company', false, true,
  '00000000-0000-0000-0000-000000000604', 'orders@example.com', '00000000-0000-0000-0000-000000000001');
"#;

fn m(text: &str) -> BigDecimal {
    text.parse().unwrap()
}

fn today() -> NaiveDate {
    Utc::now().date_naive()
}

async fn setup() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    crate::register_hooks();
    obvia_stock_valuation::register_hooks();
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    Some(pool)
}

/// The stock valuation started on 1 January, FIFO, automated: stock 340,
/// stock input 604 (the account of the bills), stock output 6094.
async fn start_valuation(pool: &PgPool) {
    use obvia_stock_valuation::dto::{CategoryInput, SettingsInput};
    use obvia_stock_valuation::repository as valuation;
    let mut conn = pool.acquire().await.unwrap();
    valuation::save_settings(
        &mut conn,
        &SettingsInput {
            start_date: NaiveDate::from_ymd_opt(today().year(), 1, 1),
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
            stock_account_id: Some(STOCK),
            input_account_id: Some(PURCHASES),
            output_account_id: Some(COGS),
            is_default: true,
        },
        USER,
    )
    .await
    .unwrap();
}

async fn settings(pool: &PgPool, policy: &str, block: bool, approval: Option<&str>) {
    let mut conn = pool.acquire().await.unwrap();
    repo::save_settings(
        &mut conn,
        &SettingsInput {
            bill_policy: policy.into(),
            lock_confirmed: false,
            approval_enabled: approval.is_some(),
            approval_amount: approval.unwrap_or("0").into(),
            price_tolerance_percent: "2".into(),
            price_tolerance_block: block,
            expense_account_id: None,
        },
    )
    .await
    .unwrap();
}

fn goods(product: Uuid, quantity: &str, price: &str) -> OrderLineInput {
    OrderLineInput {
        product_id: Some(product),
        quantity: quantity.into(),
        unit_price: price.into(),
        ..Default::default()
    }
}

/// A request for quotation of `lines` from the supplier.
async fn rfq(pool: &PgPool, lines: Vec<OrderLineInput>) -> Uuid {
    let mut tx = pool.begin().await.unwrap();
    let id = repo::save_order(
        &mut tx,
        &OrderInput {
            supplier_id: SUPPLIER,
            vendor_reference: "OFF-1".into(),
            lines,
            ..Default::default()
        },
        today(),
        USER,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    id
}

async fn order(pool: &PgPool, id: Uuid) -> OrderFull {
    let mut conn = pool.acquire().await.unwrap();
    repo::order_full(&mut conn, id, true).await.unwrap()
}

async fn confirm(pool: &PgPool, id: Uuid, may_approve: bool) -> Result<(), E> {
    let at = order(pool, id).await.order.updated_at;
    let mut tx = pool.begin().await.unwrap();
    let result = repo::confirm(
        &mut tx,
        &VersionInput { id, updated_at: at },
        may_approve,
        today(),
        USER,
    )
    .await;
    if result.is_ok() {
        tx.commit().await.unwrap();
    }
    result
}

async fn receipt(pool: &PgPool, id: Uuid) -> ReceiptFull {
    let mut conn = pool.acquire().await.unwrap();
    repo::receipt_full(&mut conn, id).await.unwrap()
}

/// The ready receipts (or returns) of an order.
async fn ready(pool: &PgPool, order_id: Uuid, kind: &str) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT id FROM purchase_receipts WHERE purchase_order_id = $1 AND kind = $2
           AND status = 'ready' ORDER BY created_at",
    )
    .bind(order_id)
    .bind(kind)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Sets the quantities of a ready receipt (in line order) and validates
/// it; the stock valuation and the matching run after it.
async fn validate(pool: &PgPool, id: Uuid, quantities: &[&str], backorder: bool) {
    let r = receipt(pool, id).await;
    let mut tx = pool.begin().await.unwrap();
    repo::update_receipt(
        &mut tx,
        &ReceiptInput {
            id,
            updated_at: r.receipt.updated_at,
            warehouse_id: Some(W1),
            planned_date: r.receipt.planned_date,
            notes: String::new(),
            lines: r
                .lines
                .iter()
                .zip(quantities)
                .map(|(l, q)| ReceiptLineInput {
                    id: l.id,
                    quantity: q.to_string(),
                })
                .collect(),
        },
    )
    .await
    .unwrap();
    let at = repo::receipt_full(&mut tx, id)
        .await
        .unwrap()
        .receipt
        .updated_at;
    repo::validate(
        &mut tx,
        &ValidateInput {
            id,
            updated_at: at,
            backorder,
        },
        today(),
        USER,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    run(pool).await;
}

async fn run(pool: &PgPool) -> MatchResult {
    let mut tx = pool.begin().await.unwrap();
    let result = matching::run(&mut tx, USER).await.unwrap();
    tx.commit().await.unwrap();
    result
}

/// The draft bill of what is to bill on the order (Odoo Create Bill).
async fn draft_bill(pool: &PgPool, order_id: Uuid) -> Result<Uuid, E> {
    let mut tx = pool.begin().await.unwrap();
    let draft = repo::bill_draft(&mut tx, order_id, today()).await?;
    tx.commit().await.unwrap();
    let bill = pool.insert_draft(draft, USER).await?;
    Ok(bill.invoice.id)
}

async fn finalize(pool: &PgPool, bill: Uuid) -> FinalizeOutcome {
    let at: chrono::DateTime<Utc> =
        sqlx::query_scalar("SELECT updated_at FROM purchase_invoices WHERE id = $1")
            .bind(bill)
            .fetch_one(pool)
            .await
            .unwrap();
    let outcome = PurchaseInvoicesRepository::finalize(pool, bill, at, USER)
        .await
        .unwrap();
    if outcome == FinalizeOutcome::Finalized {
        // What the handler does after the commit.
        run(pool).await;
    }
    outcome
}

/// Received, billed and to bill per order line, in line order.
async fn quantities(pool: &PgPool, order_id: Uuid) -> Vec<(String, String, String)> {
    order(pool, order_id)
        .await
        .lines
        .iter()
        .map(|l| {
            (
                l.received.normalized().to_string(),
                l.billed.normalized().to_string(),
                l.to_bill.normalized().to_string(),
            )
        })
        .collect()
}

async fn statuses(pool: &PgPool, order_id: Uuid) -> (String, Option<String>, String) {
    let o = order(pool, order_id).await.order;
    (o.status, o.receipt_status, o.billing_status)
}

fn s(a: &str, b: Option<&str>, c: &str) -> (String, Option<String>, String) {
    (a.into(), b.map(Into::into), c.into())
}

fn q(rows: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    rows.iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
        .collect()
}

async fn balance(conn: &mut PgConnection, account: Uuid) -> BigDecimal {
    sqlx::query_scalar(
        "SELECT coalesce(sum(l.debit - l.credit), 0) FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         WHERE l.account_id = $1 AND e.status = 'posted'",
    )
    .bind(account)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

/// Odoo `test_purchase_order_flow` on received quantities: 10 bolts and a
/// transport (a service: billed as ordered). Confirming makes the receipt;
/// 4 received, the rest goes to a backorder; the bill takes the 4 bolts
/// and the transport; the second receipt brings the 6; the second bill
/// the rest. The billing status goes Waiting Bills, Fully Billed, Waiting
/// Bills, Fully Billed.
#[tokio::test]
#[ignore]
async fn received_policy_partial_receipt_backorder_and_two_bills() {
    let Some(pool) = setup().await else {
        return;
    };
    let id = rfq(
        &pool,
        vec![
            goods(BOUT, "10", "8"),
            OrderLineInput {
                description: "Transport".into(),
                quantity: "1".into(),
                unit_price: "25".into(),
                tax_id: Some(VAT21),
                ..Default::default()
            },
        ],
    )
    .await;
    let o = order(&pool, id).await;
    assert_eq!(o.order.status, "draft");
    assert!(o.order.display_number.starts_with('P'));
    assert_eq!(o.order.total, m("127.05"));
    // Nothing to bill before the confirmation (Odoo: invoice_status no).
    assert_eq!(statuses(&pool, id).await, s("draft", None, "no"));
    assert!(draft_bill(&pool, id).await.is_err());

    confirm(&pool, id, false).await.unwrap();
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("pending"), "to_bill")
    );
    // The service is billed as ordered, the bolts as received.
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("0", "0", "0"), ("0", "0", "1")])
    );
    let first = ready(&pool, id, "receipt").await;
    assert_eq!(first.len(), 1);
    let r = receipt(&pool, first[0]).await;
    assert_eq!(r.lines.len(), 1, "only goods are received");
    assert_eq!(r.lines[0].quantity, m("10"));

    // 4 received, backorder for 6.
    validate(&pool, first[0], &["4"], true).await;
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("partial"), "to_bill")
    );
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("4", "0", "4"), ("0", "0", "1")])
    );
    let backorder = ready(&pool, id, "receipt").await;
    assert_eq!(backorder.len(), 1);
    assert_ne!(backorder[0], first[0]);
    assert_eq!(receipt(&pool, backorder[0]).await.lines[0].quantity, m("6"));

    // The first bill: 4 bolts and the transport.
    let bill = draft_bill(&pool, id).await.unwrap();
    let lines: Vec<(BigDecimal, BigDecimal)> = sqlx::query_as(
        "SELECT quantity, unit_price FROM purchase_invoice_lines
         WHERE purchase_invoice_id = $1 ORDER BY line_no",
    )
    .bind(bill)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(lines, vec![(m("4"), m("8")), (m("1"), m("25"))]);
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("4", "4", "0"), ("0", "1", "0")])
    );
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("partial"), "billed")
    );
    assert!(matches!(
        draft_bill(&pool, id).await,
        Err(E::Rule(repo::NOTHING_TO_BILL))
    ));

    // The second receipt and the bill of the rest.
    validate(&pool, backorder[0], &["6"], true).await;
    assert!(ready(&pool, id, "receipt").await.is_empty());
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("full"), "to_bill")
    );
    let bill = draft_bill(&pool, id).await.unwrap();
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("10", "10", "0"), ("0", "1", "0")])
    );
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("full"), "billed")
    );
    // The order lists its two receipts and two bills.
    let o = order(&pool, id).await;
    assert_eq!(o.receipts.len(), 2);
    assert_eq!(o.bills.len(), 2);
    // A confirmed order with bills or receipts cannot be cancelled.
    let mut tx = pool.begin().await.unwrap();
    assert!(repo::cancel(&mut tx, id).await.is_err());
}

/// Odoo `test_purchase_order_flow` with the policy on ordered quantities:
/// the whole order can be billed at once, before anything is received.
/// No backorder: what is not received is not expected any more.
#[tokio::test]
#[ignore]
async fn ordered_policy_bills_before_the_receipt() {
    let Some(pool) = setup().await else {
        return;
    };
    settings(&pool, "ordered", false, None).await;
    let id = rfq(
        &pool,
        vec![goods(BOUT, "5", "10"), goods(MOER, "20", "0.25")],
    )
    .await;
    confirm(&pool, id, false).await.unwrap();
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("0", "0", "5"), ("0", "0", "20")])
    );
    let bill = draft_bill(&pool, id).await.unwrap();
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("pending"), "billed")
    );
    // 3 of 5 bolts and all nuts, no backorder: the receipt is complete.
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["3", "20"], false).await;
    assert!(ready(&pool, id, "receipt").await.is_empty());
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("full"), "billed")
    );
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("3", "5", "0"), ("20", "20", "0")])
    );
}

/// Over-billing: under the received policy a bill line may not hold more
/// than received less billed (refused when saved, and checked again when
/// made final); a price outside the tolerance is shown in the match, and
/// with the setting it refuses the bill.
#[tokio::test]
#[ignore]
async fn over_billing_is_refused_and_the_price_tolerance() {
    let Some(pool) = setup().await else {
        return;
    };
    let id = rfq(&pool, vec![goods(BOUT, "10", "5")]).await;
    confirm(&pool, id, false).await.unwrap();
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["4"], true).await;

    // A draft bill of 6 against 4 received.
    let mut tx = pool.begin().await.unwrap();
    let mut draft = repo::bill_draft(&mut tx, id, today()).await.unwrap();
    drop(tx);
    draft.lines[0].quantity = m("6");
    draft.lines[0].net = m("30.00");
    let refused = pool.insert_draft(draft.clone(), USER).await;
    assert!(
        format!("{refused:?}").contains("LINK_TOO_MUCH")
            || format!("{refused:?}")
                .contains(obvia::tenant::purchase_invoices::order_links::LINK_TOO_MUCH),
        "{refused:?}"
    );

    // 4 at 5.50: 10% above the order price, outside the 2% tolerance.
    draft.lines[0].quantity = m("4");
    draft.lines[0].unit_price = m("5.5");
    draft.lines[0].net = m("22.00");
    let bill = pool.insert_draft(draft, USER).await.unwrap().invoice.id;
    let mut conn = pool.acquire().await.unwrap();
    let matched = repo::bill_match(&mut conn, bill).await.unwrap();
    assert_eq!(matched.purchase_order_id, Some(id));
    assert_eq!(matched.lines.len(), 1);
    assert!(matched.lines[0].price_off);
    assert!(!matched.lines[0].over_received);
    assert_eq!(matched.lines[0].received, Some(m("4")));
    drop(conn);
    // Blocking: refused when made final.
    settings(&pool, "received", true, None).await;
    assert_eq!(
        finalize(&pool, bill).await,
        FinalizeOutcome::Rule(repo::PRICE_OFF)
    );
    // Warning only: final.
    settings(&pool, "received", false, None).await;
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    assert_eq!(quantities(&pool, id).await, q(&[("4", "4", "0")]));

    // A bill typed in by hand (or received over Peppol), linked
    // afterwards: nothing is open any more on the line.
    let mut tx = pool.begin().await.unwrap();
    let mut draft = repo::bill_draft(&mut tx, id, today()).await;
    assert!(matches!(draft, Err(E::Rule(repo::NOTHING_TO_BILL))));
    drop(tx);
    draft = Ok(obvia::tenant::purchase_invoices::dto::PurchaseDraft {
        id: None,
        supplier_id: SUPPLIER,
        supplier_number: "F-77".into(),
        invoice_date: today(),
        due_date: today(),
        reverse_charge: false,
        notes: String::new(),
        payment_reference: None,
        purchase_order_id: None,
        currency: Default::default(),
        lines: vec![obvia::tenant::purchase_invoices::dto::PurchaseDraftLine {
            description: "Bout".into(),
            quantity: m("1"),
            unit_price: m("5"),
            net: m("5.00"),
            tax_id: VAT21,
            deductible_percent: m("100"),
            expense_account_id: PURCHASES,
            purchase_order_line_id: None,
            keep_order_link: false,
        }],
    });
    let typed = pool.insert_draft(draft.unwrap(), USER).await.unwrap();
    let line_id = typed.lines[0].id;
    let order_line = order(&pool, id).await.lines[0].id;
    let mut tx = pool.begin().await.unwrap();
    let refused = repo::link_bill(
        &mut tx,
        &LinkBillInput {
            purchase_order_id: id,
            purchase_invoice_id: typed.invoice.id,
            lines: vec![LinkLineInput {
                line_id,
                purchase_order_line_id: Some(order_line),
            }],
        },
    )
    .await;
    assert!(refused.is_err(), "{refused:?}");
    drop(tx);
    // After the backorder of 6 comes in, the link is accepted.
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["6"], true).await;
    let mut tx = pool.begin().await.unwrap();
    repo::link_bill(
        &mut tx,
        &LinkBillInput {
            purchase_order_id: id,
            purchase_invoice_id: typed.invoice.id,
            lines: vec![LinkLineInput {
                line_id,
                purchase_order_line_id: Some(order_line),
            }],
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(quantities(&pool, id).await, q(&[("10", "5", "5")]));
}

/// Odoo `purchase_stock` `test_stockvaluation` (price difference with
/// part of the stock delivered): 10 bolts ordered and received at 5.00,
/// 6 sold, the bill at 6.00. The difference of 10.00 goes 4.00 to the
/// layer still in stock (account 340) and 6.00 to the cost of goods sold
/// (6094); the stock input account (604, the bill's account) is zero.
#[tokio::test]
#[ignore]
async fn price_difference_with_part_of_the_stock_sold() {
    let Some(pool) = setup().await else {
        return;
    };
    start_valuation(&pool).await;
    let id = rfq(&pool, vec![goods(BOUT, "10", "5")]).await;
    confirm(&pool, id, false).await.unwrap();
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["10"], true).await;
    let mut conn = pool.acquire().await.unwrap();
    // The receipt is valued at the order price.
    let (value, unit_cost): (BigDecimal, BigDecimal) = sqlx::query_as(
        "SELECT l.value, l.unit_cost FROM stock_valuation_layers l
         JOIN inventory_movements mv ON mv.id = l.movement_id
         WHERE mv.reference_type = 'purchase_receipts'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!((value, unit_cost.normalized()), (m("50.00"), m("5")));
    assert_eq!(balance(&mut conn, STOCK).await, m("50.00"));
    // 6 sold.
    sqlx::query(
        "INSERT INTO inventory_movements (inventory_id, movement_type, quantity, tax_id, created_by_id)
         SELECT id, 'out', -6, $2, $3 FROM inventory WHERE product_id = $1",
    )
    .bind(BOUT)
    .bind(VAT21)
    .bind(USER)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    run(&pool).await;
    // The bill at 6.00.
    let mut tx = pool.begin().await.unwrap();
    let mut draft = repo::bill_draft(&mut tx, id, today()).await.unwrap();
    drop(tx);
    draft.lines[0].unit_price = m("6");
    draft.lines[0].net = m("60.00");
    let bill = pool.insert_draft(draft, USER).await.unwrap().invoice.id;
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    let mut conn = pool.acquire().await.unwrap();
    let (quantity, in_stock, out): (BigDecimal, BigDecimal, BigDecimal) = sqlx::query_as(
        "SELECT sum(quantity), sum(value_in_stock), sum(value_out) FROM purchase_price_differences",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(
        (quantity.normalized(), in_stock, out),
        (m("10"), m("4.00"), m("6.00"))
    );
    assert_eq!(balance(&mut conn, STOCK).await, m("24.00"));
    assert_eq!(balance(&mut conn, COGS).await, m("36.00"));
    assert_eq!(balance(&mut conn, PURCHASES).await, m("0.00"));
    drop(conn);
    // Nothing twice.
    assert_eq!(run(&pool).await, MatchResult::default());
    // The manual price difference refuses a receipt of an order.
    let layer: Uuid = sqlx::query_scalar(
        "SELECT l.id FROM stock_valuation_layers l
         JOIN inventory_movements mv ON mv.id = l.movement_id
         WHERE mv.reference_type = 'purchase_receipts'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let manual = obvia_stock_valuation::repository::price_difference(
        &mut tx,
        &obvia_stock_valuation::dto::PriceDifferenceInput {
            layer_id: layer,
            unit_cost: "7".into(),
            date: today(),
            purchase_invoice_id: None,
        },
        USER,
    )
    .await;
    assert!(
        matches!(
            manual,
            Err(E::Rule(
                obvia_stock_valuation::repository::FROM_PURCHASE_ORDER
            ))
        ),
        "{manual:?}"
    );
}

/// Returns (Odoo `test_purchase_order_flow` with a return): a return before
/// the bill lowers what is billed; a return after the bill makes the
/// quantity to bill negative (a credit note is expected: Waiting Bills).
#[tokio::test]
#[ignore]
async fn returns_before_and_after_the_bill() {
    let Some(pool) = setup().await else {
        return;
    };
    start_valuation(&pool).await;
    let id = rfq(&pool, vec![goods(BOUT, "10", "5")]).await;
    confirm(&pool, id, false).await.unwrap();
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["10"], true).await;
    let mut tx = pool.begin().await.unwrap();
    let ret = repo::create_return(&mut tx, r[0], today(), USER)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let full = receipt(&pool, ret).await;
    assert_eq!(full.receipt.kind, "return");
    assert_eq!(full.lines[0].open, m("10"));
    validate(&pool, ret, &["3"], true).await;
    assert_eq!(quantities(&pool, id).await, q(&[("7", "0", "7")]));
    let mut conn = pool.acquire().await.unwrap();
    let stock: BigDecimal =
        sqlx::query_scalar("SELECT quantity_available FROM inventory WHERE product_id = $1")
            .bind(BOUT)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(stock.normalized(), m("7"));
    // The return goes out at the FIFO cost: 340 holds 7 x 5.
    assert_eq!(balance(&mut conn, STOCK).await, m("35.00"));
    drop(conn);
    let bill = draft_bill(&pool, id).await.unwrap();
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("full"), "billed")
    );
    // 2 more sent back after the bill.
    let mut tx = pool.begin().await.unwrap();
    let ret = repo::create_return(&mut tx, r[0], today(), USER)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(receipt(&pool, ret).await.lines[0].open, m("7"));
    validate(&pool, ret, &["2"], true).await;
    assert_eq!(quantities(&pool, id).await, q(&[("5", "7", "-2")]));
    assert_eq!(
        statuses(&pool, id).await,
        s("purchase", Some("full"), "to_bill")
    );
    // A bill is never made of a negative quantity.
    assert!(matches!(
        draft_bill(&pool, id).await,
        Err(E::Rule(repo::NOTHING_TO_BILL))
    ));
}

/// Odoo `test_purchase_order_approval` (two-step validation): above the
/// amount an order of a user without the right waits for approval; the
/// approval confirms it and makes the receipt; a user with the right
/// confirms at once. Lock: with the setting the order is locked on
/// confirmation and can be unlocked.
#[tokio::test]
#[ignore]
async fn approval_above_the_amount_and_the_lock() {
    let Some(pool) = setup().await else {
        return;
    };
    settings(&pool, "received", false, Some("100")).await;
    let small = rfq(&pool, vec![goods(BOUT, "10", "5")]).await;
    confirm(&pool, small, false).await.unwrap();
    assert_eq!(order(&pool, small).await.order.status, "purchase");
    // The amount counts with VAT (Odoo amount_total): 90 excl., 108.90
    // incl. VAT waits for approval at 100.
    let with_vat = rfq(&pool, vec![goods(BOUT, "18", "5")]).await;
    confirm(&pool, with_vat, false).await.unwrap();
    assert_eq!(order(&pool, with_vat).await.order.status, "to_approve");
    let big = rfq(&pool, vec![goods(BOUT, "100", "5")]).await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        repo::order_full(&mut conn, big, false)
            .await
            .unwrap()
            .approval_needed
    );
    assert!(
        !repo::order_full(&mut conn, big, true)
            .await
            .unwrap()
            .approval_needed
    );
    drop(conn);
    confirm(&pool, big, false).await.unwrap();
    assert_eq!(order(&pool, big).await.order.status, "to_approve");
    assert!(ready(&pool, big, "receipt").await.is_empty());
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(repo::counts(&mut conn).await.unwrap().to_approve, 2);
    drop(conn);
    let at = order(&pool, big).await.order.updated_at;
    let mut tx = pool.begin().await.unwrap();
    repo::approve(
        &mut tx,
        &VersionInput {
            id: big,
            updated_at: at,
        },
        today(),
        USER,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(order(&pool, big).await.order.status, "purchase");
    assert_eq!(ready(&pool, big, "receipt").await.len(), 1);
    let other = rfq(&pool, vec![goods(BOUT, "100", "5")]).await;
    confirm(&pool, other, true).await.unwrap();
    assert_eq!(order(&pool, other).await.order.status, "purchase");

    // Lock on confirmation.
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query("UPDATE purchase_settings SET lock_confirmed = true, approval_enabled = false")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let locked = rfq(&pool, vec![goods(MOER, "1", "1")]).await;
    confirm(&pool, locked, false).await.unwrap();
    assert_eq!(order(&pool, locked).await.order.status, "done");
    let mut tx = pool.begin().await.unwrap();
    assert!(repo::cancel(&mut tx, locked).await.is_err());
    drop(tx);
    let mut tx = pool.begin().await.unwrap();
    repo::set_locked(&mut tx, locked, false).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(order(&pool, locked).await.order.status, "purchase");
    // A confirmed order's lines cannot change.
    let mut tx = pool.begin().await.unwrap();
    let changed = repo::save_order(
        &mut tx,
        &OrderInput {
            id: Some(locked),
            supplier_id: SUPPLIER,
            lines: vec![goods(MOER, "2", "1")],
            ..Default::default()
        },
        today(),
        USER,
    )
    .await;
    assert!(
        matches!(changed, Err(E::Rule(repo::ONLY_RFQ))),
        "{changed:?}"
    );
}

/// Vendor prices (Odoo `test_select_seller` on the database): the price
/// with the largest minimum quantity reached and valid on the date; the
/// product cost without one.
#[tokio::test]
#[ignore]
async fn vendor_prices_fill_the_line() {
    let Some(pool) = setup().await else {
        return;
    };
    let mut conn = pool.acquire().await.unwrap();
    for (min, price, end) in [
        ("1", "6", None),
        ("10", "5", None),
        ("50", "4", Some(today().pred_opt().unwrap())),
    ] {
        repo::save_supplier_price(
            &mut conn,
            &SupplierPriceInput {
                id: None,
                supplier_id: SUPPLIER,
                product_id: BOUT,
                vendor_code: "B-1".into(),
                vendor_name: String::new(),
                min_qty: min.into(),
                price: price.into(),
                discount_percent: String::new(),
                date_start: None,
                date_end: end,
                delay_days: Some(3),
                sequence: None,
                currency_code: String::new(),
            },
            USER,
        )
        .await
        .unwrap();
    }
    for (quantity, expected) in [("1", "6"), ("10", "5"), ("60", "5")] {
        let p = repo::propose_price(&mut conn, SUPPLIER, BOUT, &m(quantity), today(), None)
            .await
            .unwrap();
        assert_eq!(p.unit_price.normalized(), m(expected), "{quantity}");
        assert_eq!(p.planned_date, today() + chrono::Days::new(3));
    }
    drop(conn);
    // An empty price on the line takes the vendor price.
    let id = rfq(
        &pool,
        vec![OrderLineInput {
            product_id: Some(BOUT),
            quantity: "12".into(),
            ..Default::default()
        }],
    )
    .await;
    assert_eq!(
        order(&pool, id).await.lines[0].unit_price.normalized(),
        m("5")
    );
}

/// ADR 0017: with the module switched off, the job leaves the company
/// alone (the routes answer 404: `enforce.rs`).
#[tokio::test]
#[ignore]
async fn an_inactive_module_is_skipped_by_the_job() {
    let Some(pool) = setup().await else {
        return;
    };
    assert!(obvia::modules::repository::is_active(&pool, "purchase_orders").await);
    sqlx::query("UPDATE company_modules SET active = false WHERE module = 'purchase_orders'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!obvia::modules::repository::is_active(&pool, "purchase_orders").await);
}

/// Saving a bill made from an order again keeps its order lines, through
/// the body the client sends (parsed as the handler parses it): an older
/// client that leaves the field out keeps the links, the screen sends
/// them back; billed and the billing status do not move. An explicit
/// null unlinks the line.
#[tokio::test]
#[ignore]
async fn saving_a_bill_of_an_order_again_keeps_its_links() {
    use obvia::tenant::purchase_invoices::dto::{
        PurchaseDraft, PurchaseDraftLine, PurchaseInvoiceInput, PurchaseInvoiceInputHelper,
    };
    let Some(pool) = setup().await else {
        return;
    };
    settings(&pool, "ordered", false, None).await;
    let id = rfq(&pool, vec![goods(BOUT, "10", "8"), goods(MOER, "4", "2")]).await;
    confirm(&pool, id, false).await.unwrap();
    let bill = draft_bill(&pool, id).await.unwrap();
    let before = (quantities(&pool, id).await, statuses(&pool, id).await.2);
    assert_eq!(before.1, "billed");

    // The body of a save, as a client sends it.
    let save = |links: Option<Vec<serde_json::Value>>| {
        let pool = pool.clone();
        async move {
            let stored = pool.get_full(bill).await.unwrap();
            let lines: Vec<serde_json::Value> = stored
                .lines
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let mut line = serde_json::json!({
                        "description": l.description,
                        "quantity": l.quantity.to_string(),
                        "unit_price": l.unit_price.to_string(),
                        "tax_id": l.tax_id.to_string(),
                        "deductible_percent": "100",
                        "expense_account_id": l.expense_account_id.to_string(),
                    });
                    if let Some(links) = &links {
                        line["purchase_order_line_id"] = links[i].clone();
                    }
                    line
                })
                .collect();
            let body = serde_json::json!({
                "id": bill.to_string(),
                "supplier_id": SUPPLIER.to_string(),
                "supplier_number": stored.invoice.supplier_number,
                "invoice_date": stored.invoice.invoice_date.to_string(),
                "due_date": stored.invoice.due_date.to_string(),
                "reverse_charge": "false",
                "lines": lines,
            });
            let helper: PurchaseInvoiceInputHelper = serde_json::from_value(body).unwrap();
            let input = PurchaseInvoiceInput::try_from(helper).unwrap();
            // What the service makes of it (accounts given, nothing to fill).
            let draft = PurchaseDraft {
                id: input.id,
                supplier_id: input.supplier_id,
                supplier_number: input.supplier_number.clone(),
                invoice_date: input.invoice_date,
                due_date: input.due_date.unwrap(),
                reverse_charge: false,
                notes: input.notes.clone(),
                payment_reference: input.payment_reference.clone(),
                purchase_order_id: None,
                currency: input.currency.clone(),
                lines: input
                    .lines
                    .iter()
                    .map(|l| PurchaseDraftLine {
                        description: l.description.clone(),
                        quantity: l.quantity.clone(),
                        unit_price: l.unit_price.clone(),
                        tax_id: l.tax_id,
                        deductible_percent: l.deductible_percent.clone(),
                        expense_account_id: l.expense_account_id.unwrap(),
                        net: l.net.clone(),
                        purchase_order_line_id: l.purchase_order_line_id,
                        keep_order_link: l.keep_order_link,
                    })
                    .collect(),
            };
            pool.update_draft(draft).await.unwrap();
        }
    };
    // An older client: no field.
    save(None).await;
    assert_eq!(
        (quantities(&pool, id).await, statuses(&pool, id).await.2),
        before
    );
    // The screen: the links sent back.
    let links: Vec<serde_json::Value> = order(&pool, id)
        .await
        .lines
        .iter()
        .map(|l| serde_json::Value::String(l.id.to_string()))
        .collect();
    save(Some(links.clone())).await;
    assert_eq!(
        (quantities(&pool, id).await, statuses(&pool, id).await.2),
        before
    );
    // An explicit null unlinks the second line: its 4 nuts are to bill.
    save(Some(vec![links[0].clone(), serde_json::Value::Null])).await;
    assert_eq!(
        quantities(&pool, id).await,
        q(&[("0", "10", "0"), ("0", "0", "4")])
    );
    assert_eq!(statuses(&pool, id).await.2, "to_bill");
}

/// The value of the receipt layer of the order (its own value plus its
/// price differences).
async fn layer_value(pool: &PgPool) -> BigDecimal {
    sqlx::query_scalar(
        "SELECT l.value + coalesce((SELECT sum(p.value) FROM stock_valuation_layers p
                                    WHERE p.parent_id = l.id AND p.kind = 'price_difference'), 0)
         FROM stock_valuation_layers l
         JOIN inventory_movements mv ON mv.id = l.movement_id
         WHERE mv.reference_type = 'purchase_receipts'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The bill made at 12 (the order said 10) is credited in full and billed
/// again at 11: the credit note releases what the bill matched and
/// reverses its price difference, the corrected bill matches the layer
/// again, and the layer ends at 11 a piece; stock input (604) nets to
/// zero.
#[tokio::test]
#[ignore]
async fn a_credit_note_then_a_corrected_bill() {
    use obvia::tenant::invoices::repository::CreditOutcome;
    let Some(pool) = setup().await else {
        return;
    };
    start_valuation(&pool).await;
    let id = rfq(&pool, vec![goods(BOUT, "10", "10")]).await;
    confirm(&pool, id, false).await.unwrap();
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["10"], true).await;
    assert_eq!(layer_value(&pool).await, m("100.00"));
    let bill_at = |price: &'static str| {
        let pool = pool.clone();
        async move {
            let mut tx = pool.begin().await.unwrap();
            let mut draft = repo::bill_draft(&mut tx, id, today()).await.unwrap();
            drop(tx);
            draft.lines[0].unit_price = m(price);
            draft.lines[0].net = &draft.lines[0].quantity * m(price);
            let bill = pool.insert_draft(draft, USER).await.unwrap().invoice.id;
            assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
            bill
        }
    };
    let bill = bill_at("12").await;
    assert_eq!(layer_value(&pool).await, m("120.00"));
    // The full credit note.
    let CreditOutcome::Created(credit) = pool
        .credit(bill, "CN-1".into(), today(), USER)
        .await
        .unwrap()
    else {
        panic!("not creditable");
    };
    assert_eq!(finalize(&pool, credit).await, FinalizeOutcome::Finalized);
    assert_eq!(layer_value(&pool).await, m("100.00"));
    assert_eq!(quantities(&pool, id).await, q(&[("10", "0", "10")]));
    // Nothing twice.
    assert_eq!(run(&pool).await, MatchResult::default());
    // The corrected bill at 11.
    bill_at("11").await;
    assert_eq!(layer_value(&pool).await, m("110.00"));
    assert_eq!(quantities(&pool, id).await, q(&[("10", "10", "0")]));
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(balance(&mut conn, STOCK).await, m("110.00"));
    assert_eq!(balance(&mut conn, PURCHASES).await, m("0.00"));
}

/// A price difference that cannot be booked (no journal for the stock
/// entries) is kept with its reason, shown on the bill match and counted
/// for Te doen, and booked by a later run once the cause is gone.
#[tokio::test]
#[ignore]
async fn a_price_difference_that_cannot_be_booked_is_shown_and_retried() {
    let Some(pool) = setup().await else {
        return;
    };
    start_valuation(&pool).await;
    let id = rfq(&pool, vec![goods(BOUT, "10", "10")]).await;
    confirm(&pool, id, false).await.unwrap();
    let r = ready(&pool, id, "receipt").await;
    validate(&pool, r[0], &["10"], true).await;
    sqlx::query("UPDATE stock_valuation_settings SET journal_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let mut draft = repo::bill_draft(&mut tx, id, today()).await.unwrap();
    drop(tx);
    draft.lines[0].unit_price = m("12");
    draft.lines[0].net = m("120.00");
    let bill = pool.insert_draft(draft, USER).await.unwrap().invoice.id;
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    assert_eq!(layer_value(&pool).await, m("100.00"));
    let mut conn = pool.acquire().await.unwrap();
    let matched = repo::bill_match(&mut conn, bill).await.unwrap();
    assert!(matched.lines[0].difference_error.is_some());
    assert_eq!(repo::counts(&mut conn).await.unwrap().price_differences, 1);
    drop(conn);
    // Again: still failing, still one row.
    run(&pool).await;
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM purchase_price_difference_failures")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    sqlx::query("UPDATE stock_valuation_settings SET journal_id = $1")
        .bind(DIV)
        .execute(&pool)
        .await
        .unwrap();
    run(&pool).await;
    assert_eq!(layer_value(&pool).await, m("120.00"));
    let mut conn = pool.acquire().await.unwrap();
    let matched = repo::bill_match(&mut conn, bill).await.unwrap();
    assert_eq!(matched.lines[0].difference_error, None);
    assert_eq!(repo::counts(&mut conn).await.unwrap().price_differences, 0);
}

/// Bills from an order: under perpetual valuation the goods go to the
/// stock input account of their category (Odoo), a service keeps the
/// supplier's account; without the valuation all lines keep it.
#[tokio::test]
#[ignore]
async fn goods_on_a_bill_go_to_the_stock_input_account() {
    let Some(pool) = setup().await else {
        return;
    };
    let input = Uuid::from_u128(0x6090);
    sqlx::query(
        "INSERT INTO accounting_accounts (id, code, name, created_by_id)
         VALUES ($1, '6090', 'Inkomende voorraad', $2)",
    )
    .bind(input)
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    settings(&pool, "ordered", false, None).await;
    let lines = || {
        vec![
            goods(BOUT, "2", "8"),
            OrderLineInput {
                description: "Transport".into(),
                quantity: "1".into(),
                unit_price: "25".into(),
                tax_id: Some(VAT21),
                ..Default::default()
            },
        ]
    };
    let accounts = |id: Uuid| {
        let pool = pool.clone();
        async move {
            let mut tx = pool.begin().await.unwrap();
            let draft = repo::bill_draft(&mut tx, id, today()).await.unwrap();
            draft
                .lines
                .iter()
                .map(|l| l.expense_account_id)
                .collect::<Vec<_>>()
        }
    };
    // No valuation: the supplier's account on both.
    let id = rfq(&pool, lines()).await;
    confirm(&pool, id, false).await.unwrap();
    assert_eq!(accounts(id).await, vec![PURCHASES, PURCHASES]);
    // Perpetual valuation with stock input 6090.
    start_valuation(&pool).await;
    sqlx::query("UPDATE stock_valuation_categories SET input_account_id = $1")
        .bind(input)
        .execute(&pool)
        .await
        .unwrap();
    let id = rfq(&pool, lines()).await;
    confirm(&pool, id, false).await.unwrap();
    assert_eq!(accounts(id).await, vec![input, PURCHASES]);
}

/// Odoo `button_cancel`: only a posted bill keeps an order from being
/// cancelled; a draft bill stays linked, and cannot be made final against
/// the cancelled order until it is unlinked (linked to the wrong order).
#[tokio::test]
#[ignore]
async fn cancel_with_a_draft_bill_and_unlink_it() {
    let Some(pool) = setup().await else {
        return;
    };
    settings(&pool, "ordered", false, None).await;
    let id = rfq(&pool, vec![goods(BOUT, "10", "8")]).await;
    confirm(&pool, id, false).await.unwrap();
    let bill = draft_bill(&pool, id).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    repo::cancel(&mut tx, id).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(order(&pool, id).await.order.status, "cancel");
    assert!(matches!(
        finalize(&pool, bill).await,
        FinalizeOutcome::Rule(_)
    ));
    let mut tx = pool.begin().await.unwrap();
    repo::unlink_bill(&mut tx, bill).await.unwrap();
    tx.commit().await.unwrap();
    let links: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT purchase_order_line_id FROM purchase_invoice_lines WHERE purchase_invoice_id = $1",
    )
    .bind(bill)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(links, vec![None]);
    let order_of: Option<Uuid> =
        sqlx::query_scalar("SELECT purchase_order_id FROM purchase_invoices WHERE id = $1")
            .bind(bill)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(order_of, None);
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    // A posted bill keeps an order from being cancelled.
    let other = rfq(&pool, vec![goods(BOUT, "1", "8")]).await;
    confirm(&pool, other, false).await.unwrap();
    let posted = draft_bill(&pool, other).await.unwrap();
    assert_eq!(finalize(&pool, posted).await, FinalizeOutcome::Finalized);
    let mut tx = pool.begin().await.unwrap();
    assert!(matches!(
        repo::cancel(&mut tx, other).await,
        Err(E::Rule(repo::CANCEL_BILLED))
    ));
}

/// Integrity point 3: two receipts of the same two products, one in the
/// order bolt, nut and the other nut, bolt, validated at the same time:
/// the stock rows are locked in id order, so they wait for each other
/// instead of deadlocking, and both quantities arrive.
#[tokio::test]
#[ignore]
async fn receipts_of_the_same_products_in_another_order_do_not_deadlock() {
    let Some(pool) = setup().await else {
        return;
    };
    sqlx::query(
        "INSERT INTO inventory (product_id, warehouse_id, currency_code, created_by_id)
         SELECT p, $1, 'EUR', $2 FROM unnest($3::uuid[]) p",
    )
    .bind(W1)
    .bind(USER)
    .bind(vec![BOUT, MOER])
    .execute(&pool)
    .await
    .unwrap();
    for _ in 0..5 {
        let first = rfq(&pool, vec![goods(BOUT, "1", "8"), goods(MOER, "1", "2")]).await;
        let second = rfq(&pool, vec![goods(MOER, "1", "2"), goods(BOUT, "1", "8")]).await;
        confirm(&pool, first, false).await.unwrap();
        confirm(&pool, second, false).await.unwrap();
        let a = ready(&pool, first, "receipt").await[0];
        let b = ready(&pool, second, "receipt").await[0];
        tokio::join!(
            validate(&pool, a, &["1", "1"], false),
            validate(&pool, b, &["1", "1"], false),
        );
    }
    let on_hand: Vec<BigDecimal> = sqlx::query_scalar(
        "SELECT quantity_on_hand FROM inventory WHERE warehouse_id = $1 ORDER BY product_id",
    )
    .bind(W1)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(on_hand, vec![m("10"), m("10")]);
}

/// Backlog 13: an order in pounds at the rate of its day (1 EUR = 0.80
/// GBP): the receipt layer is valued in euro, 10 x 8 GBP = 100 EUR, and
/// the bill in pounds at the same rate leaves no price difference.
#[tokio::test]
#[ignore]
async fn a_pound_order_is_received_into_stock_in_euro() {
    let Some(pool) = setup().await else {
        return;
    };
    obvia_currency::register_hooks();
    sqlx::query("INSERT INTO company_currencies (currency_code) VALUES ('GBP')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO currency_rates (currency_code, rate_date, rate, source)
         VALUES ('GBP', $1 - 3, 0.80, 'manual')",
    )
    .bind(today())
    .execute(&pool)
    .await
    .unwrap();
    start_valuation(&pool).await;
    settings(&pool, "received", false, None).await;
    let mut tx = pool.begin().await.unwrap();
    let id = repo::save_order(
        &mut tx,
        &OrderInput {
            supplier_id: SUPPLIER,
            vendor_reference: "OFF-GBP".into(),
            currency_code: "GBP".into(),
            lines: vec![goods(BOUT, "10", "8")],
            ..Default::default()
        },
        today(),
        USER,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    confirm(&pool, id, false).await.unwrap();
    let o = order(&pool, id).await;
    assert_eq!(o.order.currency_code, "GBP");
    assert_eq!(o.order.currency_rate, m("0.80"));
    let first = ready(&pool, id, "receipt").await;
    validate(&pool, first[0], &["10"], false).await;
    assert_eq!(layer_value(&pool).await, m("100.00"));

    let bill = draft_bill(&pool, id).await.unwrap();
    let (code, rate): (String, BigDecimal) = sqlx::query_as(
        "SELECT currency_code::TEXT, currency_rate FROM purchase_invoices WHERE id = $1",
    )
    .bind(bill)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((code.as_str(), rate), ("GBP", m("0.80")));
    assert_eq!(finalize(&pool, bill).await, FinalizeOutcome::Finalized);
    let (total, company): (BigDecimal, Option<BigDecimal>) =
        sqlx::query_as("SELECT total_net, total_net_company FROM purchase_invoices WHERE id = $1")
            .bind(bill)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(total, m("80.00"));
    assert_eq!(company, Some(m("100.00")));
    run(&pool).await;
    assert_eq!(layer_value(&pool).await, m("100.00"));
}
