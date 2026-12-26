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

//! The stock valuation on a real database: movements, layers, entries,
//! the report against the stock account. Needs a scratch database with all
//! tenant migrations and nothing else (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test stock_valuation::db_tests -- --ignored
//!
//! The FIFO cases follow Odoo's `stock_account` tests (LGPL-3.0); the
//! landed cost case the split of `stock_landed_costs`.

use crate::dto::*;
use crate::repository::{self as repo};
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use pretty_assertions::assert_eq;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const USER: Uuid = Uuid::from_u128(1);
const A: Uuid = Uuid::from_u128(0xa1);
const B: Uuid = Uuid::from_u128(0xa2);
const C: Uuid = Uuid::from_u128(0xa3);
const W1: Uuid = Uuid::from_u128(0xe1);
const W2: Uuid = Uuid::from_u128(0xe2);
const STOCK: Uuid = Uuid::from_u128(0x340);
const VARIATION: Uuid = Uuid::from_u128(0x6094);
const DIV: Uuid = Uuid::from_u128(0xd);

pub(crate) const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO units_of_measure (id, unit_of_measure, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000f1', 'st', '00000000-0000-0000-0000-000000000001');
INSERT INTO products (id, name, unit_of_measure_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000a1', 'Bout', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000a2', 'Moer', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000a3', 'Oven', '00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-000000000001');
INSERT INTO warehouses (id, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000e1', 'Gent', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000e2', 'Brugge', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
INSERT INTO inventory (id, product_id, warehouse_id, currency_code, created_by_id)
SELECT ('00000000-0000-0000-0000-00000000' || p || w)::uuid,
       ('00000000-0000-0000-0000-0000000000' || p)::uuid,
       ('00000000-0000-0000-0000-0000000000' || w)::uuid, 'EUR',
       '00000000-0000-0000-0000-000000000001'
FROM (VALUES ('a1'), ('a2'), ('a3')) AS pr(p), (VALUES ('e1'), ('e2')) AS wh(w);
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000340', '340', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000006094', '6094', 'Voorraadwijziging handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000604', '604', 'Aankopen handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000613', '613', 'Transport', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
"#;

pub fn d(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub fn m(text: &str) -> BigDecimal {
    text.parse().unwrap()
}

async fn setup(perpetual: bool) -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    repo::save_settings(
        &mut conn,
        &SettingsInput {
            start_date: Some(d("2026-01-01")),
            journal_id: Some(DIV),
        },
        USER,
    )
    .await
    .unwrap();
    let default = repo::categories(&mut conn).await.unwrap()[0].clone();
    repo::save_category(
        &mut conn,
        &CategoryInput {
            id: Some(default.id),
            name: "Alles".into(),
            cost_method: "fifo".into(),
            valuation: if perpetual { "perpetual" } else { "periodic" }.into(),
            stock_account_id: Some(STOCK),
            input_account_id: Some(VARIATION),
            output_account_id: Some(VARIATION),
            is_default: true,
        },
        USER,
    )
    .await
    .unwrap();
    Some(pool)
}

fn inventory(product: Uuid, warehouse: Uuid) -> Uuid {
    let p = format!("{:02x}", product.as_u128());
    let w = format!("{:02x}", warehouse.as_u128());
    format!("00000000-0000-0000-0000-00000000{p}{w}")
        .parse()
        .unwrap()
}

/// A stock movement on `date` (in: positive quantity).
#[allow(clippy::too_many_arguments)]
async fn movement(
    pool: &PgPool,
    product: Uuid,
    warehouse: Uuid,
    kind: &str,
    quantity: &str,
    price: Option<&str>,
    reference: Option<Uuid>,
    date: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO inventory_movements (inventory_id, movement_type, quantity, unit_price,
             reference_type, reference_id, tax_id, movement_date, created_by_id)
         VALUES ($1, $2, $3::numeric, $4::numeric, CASE WHEN $5::uuid IS NULL THEN NULL ELSE 'delivery_notes' END,
             $5, '00000000-0000-0000-0000-000000000021', ($6::date + time '12:00') AT TIME ZONE 'UTC', $7)
         RETURNING id",
    )
    .bind(inventory(product, warehouse))
    .bind(kind)
    .bind(quantity)
    .bind(price)
    .bind(reference)
    .bind(date)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn run(pool: &PgPool) {
    let mut tx = pool.begin().await.unwrap();
    repo::run(&mut tx, USER).await.unwrap();
    tx.commit().await.unwrap();
}

pub async fn balance(conn: &mut PgConnection, account: Uuid, until: &str) -> BigDecimal {
    sqlx::query_scalar(
        "SELECT coalesce(sum(l.debit - l.credit), 0) FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         WHERE l.account_id = $1 AND e.status = 'posted' AND e.entry_date <= $2::date",
    )
    .bind(account)
    .bind(until)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

async fn layer_of(conn: &mut PgConnection, movement: Uuid) -> (Uuid, BigDecimal, BigDecimal) {
    sqlx::query_as(
        "SELECT id, value, remaining_qty FROM stock_valuation_layers WHERE movement_id = $1",
    )
    .bind(movement)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

/// The report equals the stock account on `date`.
async fn reconciles(conn: &mut PgConnection, date: &str, value: &str) {
    let report = repo::report(conn, d(date)).await.unwrap();
    assert_eq!(report.total, m(value), "report on {date}");
    assert_eq!(report.accounts.len(), 1);
    assert_eq!(report.accounts[0].book_balance, m(value), "340 on {date}");
    assert_eq!(report.accounts[0].difference, m("0"));
    assert!(
        !report.warnings.contains(&"accounts_differ".to_string()),
        "{date}: {:?}",
        report.warnings
    );
}

/// FIFO: 10 at 5 and 10 at 7 in, 15 out cost 85; the bill of the second
/// receipt at 6 (price difference: 5.00 on the 5 left, 5.00 on the cost of
/// goods sold); a delivery and its return at the same cost; a product
/// whose stock from before the start goes out before a receipt (negative
/// layer, corrected by the receipt). The report equals account 340 on
/// every date.
#[tokio::test]
#[ignore]
async fn fifo_price_difference_return_negative_stock_and_the_report() {
    let Some(pool) = setup(true).await else {
        return;
    };
    let r1 = movement(&pool, A, W1, "in", "10", Some("5"), None, "2026-01-10").await;
    let r2 = movement(&pool, A, W1, "in", "10", Some("7"), None, "2026-01-20").await;
    let out = movement(&pool, A, W1, "out", "-15", None, None, "2026-02-01").await;
    run(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(layer_of(&mut conn, r1).await.1, m("50.00"));
    assert_eq!(layer_of(&mut conn, out).await.1, m("-85.00"));
    assert_eq!(balance(&mut conn, STOCK, "2026-02-01").await, m("35.00"));
    assert_eq!(
        balance(&mut conn, VARIATION, "2026-02-01").await,
        m("-35.00")
    );
    reconciles(&mut conn, "2026-01-15", "50.00").await;
    reconciles(&mut conn, "2026-01-31", "120.00").await;
    reconciles(&mut conn, "2026-02-01", "35.00").await;

    // The vendor bill of the second receipt says 6 instead of 7.
    let (layer2, _, remaining) = layer_of(&mut conn, r2).await;
    assert_eq!(remaining, m("5.00"));
    let mut tx = pool.begin().await.unwrap();
    repo::price_difference(
        &mut tx,
        &PriceDifferenceInput {
            layer_id: layer2,
            unit_cost: "6".into(),
            purchase_invoice_id: None,
            date: d("2026-02-03"),
        },
        USER,
    )
    .await
    .unwrap();
    // A second correction of the same receipt is refused.
    let again = repo::price_difference(
        &mut tx,
        &PriceDifferenceInput {
            layer_id: layer2,
            unit_cost: "6".into(),
            purchase_invoice_id: None,
            date: d("2026-02-03"),
        },
        USER,
    )
    .await;
    assert!(again.is_err());
    tx.rollback().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    repo::price_difference(
        &mut tx,
        &PriceDifferenceInput {
            layer_id: layer2,
            unit_cost: "6".into(),
            purchase_invoice_id: None,
            date: d("2026-02-03"),
        },
        USER,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    reconciles(&mut conn, "2026-02-05", "30.00").await;

    // A delivery note of 2 and its cancellation (the goods come back).
    let note = Uuid::from_u128(0xde1);
    let delivered = movement(&pool, A, W1, "out", "-2", None, Some(note), "2026-02-10").await;
    let returned = movement(&pool, A, W1, "in", "2", None, Some(note), "2026-02-12").await;
    run(&pool).await;
    assert_eq!(layer_of(&mut conn, delivered).await.1, m("-12.00"));
    let kind: String =
        sqlx::query_scalar("SELECT kind FROM stock_valuation_layers WHERE movement_id = $1")
            .bind(returned)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(kind, "return");
    assert_eq!(layer_of(&mut conn, returned).await.1, m("12.00"));
    reconciles(&mut conn, "2026-02-11", "18.00").await;
    reconciles(&mut conn, "2026-02-28", "30.00").await;

    // Moer: 5 on hand before the start, never opened; 3 go out (no layer
    // covers them: a negative layer at cost 0), then 10 come in at 6 and
    // correct it by -18.
    movement(&pool, B, W2, "in", "5", Some("4"), None, "2025-12-15").await;
    let short = movement(&pool, B, W2, "out", "-3", None, None, "2026-03-01").await;
    let receipt = movement(&pool, B, W2, "in", "10", Some("6"), None, "2026-03-02").await;
    run(&pool).await;
    let (_, value, remaining) = layer_of(&mut conn, short).await;
    assert_eq!((value, remaining), (m("0.00"), m("0.00")));
    let correction: BigDecimal = sqlx::query_scalar(
        "SELECT value FROM stock_valuation_layers WHERE kind = 'negative_correction'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(correction, m("-18.00"));
    assert_eq!(layer_of(&mut conn, receipt).await.2, m("7.00"));
    let report = repo::report(&mut conn, d("2026-03-31")).await.unwrap();
    assert!(report.warnings.contains(&"quantity_differs".to_string()));
    reconciles(&mut conn, "2026-03-31", "72.00").await;

    // The opening stock of the 5 from before the start, booked.
    let proposal = repo::opening_proposal(&mut conn).await.unwrap();
    assert_eq!(proposal.len(), 1);
    assert_eq!(proposal[0].quantity, m("5.00"));
    let mut tx = pool.begin().await.unwrap();
    repo::opening(
        &mut tx,
        &OpeningInput {
            lines: vec![OpeningLineInput {
                product_id: B,
                quantity: "5".into(),
                unit_cost: "4".into(),
            }],
            book: true,
        },
        USER,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    // Once per product.
    let mut tx = pool.begin().await.unwrap();
    let again = repo::opening(
        &mut tx,
        &OpeningInput {
            lines: vec![OpeningLineInput {
                product_id: B,
                quantity: "5".into(),
                unit_cost: "4".into(),
            }],
            book: true,
        },
        USER,
    )
    .await;
    assert!(again.is_err());
    drop(tx);
    let report = repo::report(&mut conn, d("2026-03-31")).await.unwrap();
    assert!(
        !report.warnings.contains(&"quantity_differs".to_string()),
        "{:?}",
        report.warnings
    );
    reconciles(&mut conn, "2026-03-31", "92.00").await;

    // Two warehouses of one product: each at the product's unit value.
    let row = report.rows.iter().find(|r| r.product_id == B).unwrap();
    assert_eq!(row.quantity, m("12.00"));
    assert_eq!(row.locations.len(), 1);

    // A valued movement is not deleted.
    let deleted = sqlx::query("DELETE FROM inventory_movements WHERE id = $1")
        .bind(r1)
        .execute(&pool)
        .await;
    assert!(deleted.is_err());
    // A second run values nothing.
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(repo::run(&mut tx, USER).await.unwrap().valued, 0);
    tx.commit().await.unwrap();

    // The CSV of the report.
    let csv = obvia::common::i18n::scope(obvia::common::i18n::Lang::En, async {
        crate::export::table(&report, true).csv()
    })
    .await;
    assert!(csv.contains("Moer;Alles;FIFO;12.00"), "{csv}");
}

/// Landed costs by weight over two receipts: the oven's share all to its
/// layer, the bolt's share in proportion to what is still in stock, the
/// rest to the cost of goods sold.
#[tokio::test]
#[ignore]
async fn landed_costs_by_weight() {
    let Some(pool) = setup(true).await else {
        return;
    };
    let mut conn = pool.acquire().await.unwrap();
    for (product, weight) in [(A, "10"), (C, "20")] {
        repo::load_state(&mut conn, product).await.unwrap();
        repo::save_product(
            &mut conn,
            &ProductInput {
                product_id: product,
                category_id: None,
                cost: "0".into(),
                weight: weight.into(),
                volume: "0".into(),
            },
        )
        .await
        .unwrap();
    }
    let bolts = movement(&pool, A, W1, "in", "5", Some("15"), None, "2026-03-01").await;
    let ovens = movement(&pool, C, W1, "in", "10", Some("10"), None, "2026-03-01").await;
    movement(&pool, A, W1, "out", "-2", None, None, "2026-03-05").await;
    run(&pool).await;
    reconciles(&mut conn, "2026-03-05", "145.00").await;
    let mut tx = pool.begin().await.unwrap();
    let draft = repo::save_landed_cost(
        &mut tx,
        &LandedCostInput {
            id: None,
            cost_date: d("2026-03-10"),
            description: "Transport".into(),
            purchase_invoice_id: None,
            lines: vec![LandedCostLineInput {
                description: "Transport".into(),
                amount: "250".into(),
                split_method: "by_weight".into(),
                account_id: None,
            }],
            receipts: vec![bolts, ovens],
        },
        USER,
    )
    .await
    .unwrap();
    let shares: Vec<BigDecimal> = draft
        .adjustments
        .iter()
        .map(|a| a.additional_cost.clone())
        .collect();
    assert_eq!(shares, [m("50.00"), m("200.00")]);
    let done = repo::validate_landed_cost(&mut tx, draft.head.id, USER)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(done.head.status, "done");
    assert_eq!(done.head.number.as_deref(), Some("LC/2026/0001"));
    // The bolts: 3 of 5 in stock, 30.00 to the layer; 20.00 sold.
    let added: Vec<(Uuid, BigDecimal)> = sqlx::query_as(
        "SELECT product_id, value FROM stock_valuation_layers WHERE kind = 'landed_cost' ORDER BY product_id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(added, [(A, m("30.00")), (C, m("200.00"))]);
    reconciles(&mut conn, "2026-03-10", "375.00").await;
    // Validated: no second time.
    let mut tx = pool.begin().await.unwrap();
    assert!(
        repo::validate_landed_cost(&mut tx, draft.head.id, USER)
            .await
            .is_err()
    );
    // The bolts left go out at the new cost (45 + 30) / 3 = 25.
    drop(tx);
    let rest = movement(&pool, A, W1, "out", "-3", None, None, "2026-03-11").await;
    run(&pool).await;
    assert_eq!(layer_of(&mut conn, rest).await.1, m("-75.00"));
}

/// A manual (periodic) valuation books nothing until its closing entry,
/// which may be dated in a closed VAT period; its category cannot turn
/// automated while it holds stock; an automated layer in a closed VAT
/// period keeps its date (no VAT on it).
#[tokio::test]
#[ignore]
async fn periodic_closing_and_a_locked_period() {
    let Some(pool) = setup(false).await else {
        return;
    };
    movement(&pool, A, W1, "in", "10", Some("5"), None, "2026-01-10").await;
    movement(&pool, A, W2, "in", "4", Some("8"), None, "2026-02-10").await;
    movement(&pool, A, W1, "out", "-6", None, None, "2026-03-10").await;
    run(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(balance(&mut conn, STOCK, "2026-12-31").await, m("0"));
    let report = repo::report(&mut conn, d("2026-12-31")).await.unwrap();
    assert_eq!(report.total, m("52.00"));
    assert!(report.accounts[0].periodic);
    assert!(!report.warnings.contains(&"accounts_differ".to_string()));
    sqlx::query("UPDATE invoicing_settings SET vat_locked_until = '2026-12-31'")
        .execute(&mut *conn)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let closing = repo::closing(&mut tx, d("2026-12-31"), USER).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(closing.stock_value, m("52.00"));
    assert_eq!(balance(&mut conn, STOCK, "2026-12-31").await, m("52.00"));
    assert_eq!(
        balance(&mut conn, VARIATION, "2026-12-31").await,
        m("-52.00")
    );
    let mut tx = pool.begin().await.unwrap();
    assert!(repo::closing(&mut tx, d("2026-12-31"), USER).await.is_err());
    drop(tx);

    // The category holds stock: it cannot become automated (the books
    // hold its value as a manual one).
    sqlx::query("UPDATE invoicing_settings SET vat_locked_until = '2026-06-30'")
        .execute(&mut *conn)
        .await
        .unwrap();
    let default = repo::categories(&mut conn).await.unwrap()[0].clone();
    let automated = |id: Option<Uuid>, name: &str| CategoryInput {
        id,
        name: name.into(),
        cost_method: "fifo".into(),
        valuation: "perpetual".into(),
        stock_account_id: Some(STOCK),
        input_account_id: Some(VARIATION),
        output_account_id: Some(VARIATION),
        is_default: id.is_some(),
    };
    assert!(
        repo::save_category(&mut conn, &automated(Some(default.id), "Alles"), USER)
            .await
            .is_err()
    );
    // A product with stock cannot move to it either; the oven (no stock)
    // can, and the answer is its row.
    let category = repo::save_category(&mut conn, &automated(None, "Ovens"), USER)
        .await
        .unwrap();
    let product = |id: Uuid| ProductInput {
        product_id: id,
        category_id: Some(category.id),
        cost: "0".into(),
        weight: "0".into(),
        volume: "0".into(),
    };
    assert!(repo::save_product(&mut conn, &product(A)).await.is_err());
    let oven = repo::save_product(&mut conn, &product(C)).await.unwrap();
    assert_eq!(oven.category_id, Some(category.id));

    // The VAT period up to June is closed: a receipt of 15 June keeps its
    // date.
    let late = movement(&pool, C, W1, "in", "1", Some("100"), None, "2026-06-15").await;
    run(&pool).await;
    let date: NaiveDate = sqlx::query_scalar(
        "SELECT e.entry_date FROM stock_valuation_layers l JOIN accounting_entries e ON e.id = l.entry_id
         WHERE l.movement_id = $1",
    )
    .bind(late)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(date, d("2026-06-15"));
}

/// AVCO with negative stock (Odoo `_run_fifo_vacuum` for average cost):
/// 5 on hand from before the start (not valued, no opening), 5 in at 10,
/// 10 out (5 of them negative in the valuation, at 10), 5 in at 12: the 5
/// negative are corrected by -10 to stock output, and the product ends at
/// quantity 0, value 0, as account 340. A receipt priced in dollars is not
/// valued: the reason is on the report, the product's later movements
/// wait, the others go on; with the currency fixed it is valued.
#[tokio::test]
#[ignore]
async fn average_negative_stock_and_a_receipt_in_another_currency() {
    let Some(pool) = setup(true).await else {
        return;
    };
    let mut conn = pool.acquire().await.unwrap();
    let average = repo::save_category(
        &mut conn,
        &CategoryInput {
            id: None,
            name: "Gemiddeld".into(),
            cost_method: "average".into(),
            valuation: "perpetual".into(),
            stock_account_id: Some(STOCK),
            input_account_id: Some(VARIATION),
            output_account_id: Some(VARIATION),
            is_default: false,
        },
        USER,
    )
    .await
    .unwrap();
    repo::save_product(
        &mut conn,
        &ProductInput {
            product_id: B,
            category_id: Some(average.id),
            cost: "0".into(),
            weight: "0".into(),
            volume: "0".into(),
        },
    )
    .await
    .unwrap();
    movement(&pool, B, W1, "in", "5", Some("9"), None, "2025-12-20").await;
    movement(&pool, B, W1, "in", "5", Some("10"), None, "2026-04-01").await;
    let out = movement(&pool, B, W1, "out", "-10", None, None, "2026-04-02").await;
    run(&pool).await;
    let (_, value, remaining) = layer_of(&mut conn, out).await;
    assert_eq!((value, remaining), (m("-100.00"), m("-5.00")));
    movement(&pool, B, W1, "in", "5", Some("12"), None, "2026-04-03").await;
    run(&pool).await;
    let correction: BigDecimal = sqlx::query_scalar(
        "SELECT value FROM stock_valuation_layers WHERE kind = 'negative_correction'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(correction, m("-10.00"));
    let row = repo::products(&mut conn)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.product_id == B)
        .unwrap();
    assert_eq!((row.quantity, row.value), (m("0.00"), m("0.00")));
    reconciles(&mut conn, "2026-04-30", "0.00").await;
    // 6094 (input and output): +50 receipt, -100 out, +60 receipt, -10
    // correction: 0, the other side of 340.
    assert_eq!(balance(&mut conn, VARIATION, "2026-04-30").await, m("0.00"));

    // A receipt of bolts in dollars (the inventory of Brugge counts in
    // USD): not valued; the next bolt movement waits; the oven goes on.
    sqlx::query("UPDATE inventory SET currency_code = 'USD' WHERE id = $1")
        .bind(inventory(A, W2))
        .execute(&mut *conn)
        .await
        .unwrap();
    let dollars = movement(&pool, A, W2, "in", "2", Some("3"), None, "2026-05-01").await;
    let after = movement(&pool, A, W1, "in", "1", Some("4"), None, "2026-05-02").await;
    let oven = movement(&pool, C, W1, "in", "1", Some("50"), None, "2026-05-03").await;
    run(&pool).await;
    let valued = |id: Uuid| {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM stock_valuation_movements WHERE movement_id = $1)",
        )
        .bind(id)
    };
    assert!(!valued(dollars).fetch_one(&mut *conn).await.unwrap());
    assert!(!valued(after).fetch_one(&mut *conn).await.unwrap());
    assert!(valued(oven).fetch_one(&mut *conn).await.unwrap());
    let report = repo::report(&mut conn, d("2026-05-31")).await.unwrap();
    assert!(report.warnings.contains(&"failures".to_string()));
    assert_eq!(report.failures.len(), 1);
    assert_eq!(
        (
            report.failures[0].kind.as_str(),
            report.failures[0].product_name.as_str()
        ),
        ("movement", "Bout")
    );
    assert_eq!(repo::todo(&mut conn).await.unwrap().2, 1);
    // Fixed: valued in order, the failure is gone.
    sqlx::query("UPDATE inventory SET currency_code = 'EUR' WHERE id = $1")
        .bind(inventory(A, W2))
        .execute(&mut *conn)
        .await
        .unwrap();
    run(&pool).await;
    assert!(valued(dollars).fetch_one(&mut *conn).await.unwrap());
    assert!(valued(after).fetch_one(&mut *conn).await.unwrap());
    assert_eq!(repo::todo(&mut conn).await.unwrap().2, 0);
    reconciles(&mut conn, "2026-05-31", "60.00").await;
}

/// A negative landed cost corrects a validated one (Odoo allows it): the
/// layer and account 340 go down by the same amount; one larger than what
/// is in stock is refused.
#[tokio::test]
#[ignore]
async fn a_negative_landed_cost() {
    let Some(pool) = setup(true).await else {
        return;
    };
    let mut conn = pool.acquire().await.unwrap();
    let receipt = movement(&pool, C, W1, "in", "3", Some("100"), None, "2026-03-01").await;
    run(&pool).await;
    let landed = |amount: &str| LandedCostInput {
        id: None,
        cost_date: d("2026-03-10"),
        description: "Transport".into(),
        purchase_invoice_id: None,
        lines: vec![LandedCostLineInput {
            description: "Transport".into(),
            amount: amount.into(),
            split_method: "equal".into(),
            account_id: None,
        }],
        receipts: vec![receipt],
    };
    let mut tx = pool.begin().await.unwrap();
    for amount in ["30", "-10"] {
        let draft = repo::save_landed_cost(&mut tx, &landed(amount), USER)
            .await
            .unwrap();
        repo::validate_landed_cost(&mut tx, draft.head.id, USER)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    reconciles(&mut conn, "2026-03-31", "320.00").await;
    let mut tx = pool.begin().await.unwrap();
    let draft = repo::save_landed_cost(&mut tx, &landed("-400"), USER)
        .await
        .unwrap();
    assert!(
        repo::validate_landed_cost(&mut tx, draft.head.id, USER)
            .await
            .is_err()
    );
    assert!(
        repo::save_landed_cost(&mut tx, &landed("0"), USER)
            .await
            .is_err()
    );
}

/// A posted entry numbered 99999 in the stock journal, so the next one is
/// 100000.
async fn entry_99999(conn: &mut PgConnection) {
    sqlx::raw_sql(
        "SET session_replication_role = replica;
         INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, status, number,
             posted_at, posted_by_id, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000d', '00000000-0000-0000-0000-0000000f2026',
                 '2026-01-02', 'posted', 99999, now(),
                 '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000001');
         SET session_replication_role = origin;",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
}

/// Issue #9: entry numbers of six digits are shown whole on the layers
/// (`DIV/2026/100000`, not cut to five digits).
#[tokio::test]
#[ignore]
async fn six_digit_entry_numbers_on_the_layers() {
    let Some(pool) = setup(true).await else {
        return;
    };
    let mut conn = pool.acquire().await.unwrap();
    entry_99999(&mut conn).await;
    movement(&pool, A, W1, "in", "1", Some("5"), None, "2026-02-01").await;
    run(&pool).await;
    let numbers: Vec<String> = repo::layers(&mut conn, Some(A))
        .await
        .unwrap()
        .into_iter()
        .filter_map(|l| l.entry_number)
        .collect();
    assert_eq!(numbers, ["DIV/2026/100000"]);
}

/// Issue #9: negative stock cleared by two receipts valued in separate
/// runs ends at value 0: the estimate still open is kept on the outgoing
/// layer, so the second receipt corrects what is left of it (not 0.01 at
/// quantity 0).
#[tokio::test]
#[ignore]
async fn negative_stock_cleared_by_two_receipts_in_two_runs() {
    let Some(pool) = setup(true).await else {
        return;
    };
    let mut conn = pool.acquire().await.unwrap();
    // Bout: 1 on hand from before the start (not valued); 1 in at 1.01
    // and out, then 1 more out with no layer left: a negative layer at the
    // cost 1.01.
    movement(&pool, A, W1, "in", "1", Some("1.01"), None, "2025-12-20").await;
    movement(&pool, A, W1, "in", "1", Some("1.01"), None, "2026-02-01").await;
    movement(&pool, A, W1, "out", "-1", None, None, "2026-02-02").await;
    let short = movement(&pool, A, W1, "out", "-1", None, None, "2026-02-03").await;
    run(&pool).await;
    let (_, value, remaining) = layer_of(&mut conn, short).await;
    assert_eq!((value, remaining), (m("-1.01"), m("-1")));
    let open: BigDecimal = sqlx::query_scalar(
        "SELECT remaining_value FROM stock_valuation_layers WHERE movement_id = $1",
    )
    .bind(short)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(open, m("-1.01"));
    // Two receipts of 0.5 at 1.00, each valued in its own run.
    movement(&pool, A, W1, "in", "0.5", Some("1.00"), None, "2026-02-04").await;
    run(&pool).await;
    movement(&pool, A, W1, "in", "0.5", Some("1.00"), None, "2026-02-05").await;
    run(&pool).await;
    let corrections: Vec<BigDecimal> = sqlx::query_scalar(
        "SELECT value FROM stock_valuation_layers WHERE kind = 'negative_correction' ORDER BY layer_date",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(corrections, [m("0.01")]);
    let (quantity, value): (BigDecimal, BigDecimal) = sqlx::query_as(
        "SELECT sum(quantity), sum(value) FROM stock_valuation_layers WHERE product_id = $1",
    )
    .bind(A)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!((quantity, value), (m("0"), m("0")));
    assert_eq!(balance(&mut conn, STOCK, "2026-12-31").await, m("0"));
}

/// Integrity point 3: four deliveries of 5 written at once, then two
/// valuation runs at once (two server processes): every delivery gets one
/// layer, FIFO takes the first receipt before the second (two at 25.00,
/// two at 35.00), nothing is left, and the stock account is back to zero.
#[tokio::test]
#[ignore]
async fn concurrent_deliveries_and_runs_keep_fifo() {
    let Some(pool) = setup(true).await else {
        return;
    };
    movement(&pool, A, W1, "in", "10", Some("5"), None, "2026-01-10").await;
    movement(&pool, A, W1, "in", "10", Some("7"), None, "2026-01-20").await;
    let outs = futures_util::future::join_all(
        (0..4).map(|_| movement(&pool, A, W1, "out", "-5", None, None, "2026-02-01")),
    )
    .await;
    tokio::join!(run(&pool), run(&pool));
    let mut conn = pool.acquire().await.unwrap();
    let mut values = Vec::new();
    for out in &outs {
        let layers: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM stock_valuation_layers WHERE movement_id = $1",
        )
        .bind(out)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(layers, 1, "one layer per delivery");
        values.push(layer_of(&mut conn, *out).await.1);
    }
    values.sort();
    assert_eq!(
        values,
        vec![m("-35.00"), m("-35.00"), m("-25.00"), m("-25.00")]
    );
    let left: BigDecimal = sqlx::query_scalar(
        "SELECT coalesce(sum(remaining_qty), 0) FROM stock_valuation_layers WHERE remaining_qty > 0",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(left, m("0"));
    assert_eq!(balance(&mut conn, STOCK, "2026-12-31").await, m("0"));
}
