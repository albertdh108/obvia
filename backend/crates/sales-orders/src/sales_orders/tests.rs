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

//! Sales orders on a real database: a quote confirmed into an order, two
//! partial deliveries with the stock they take, invoices on the delivered
//! quantity (services on the ordered one), a delivery cancelled after
//! invoicing, a credit note that gives the quantity back, and the list
//! statuses next to those of the detail. Needs a scratch database with all
//! tenant migrations and nothing else (never a real tenant):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_orders \
//!     cargo test sales_orders_on_a_database -- --ignored
//!
//! It commits; recreate the scratch database before running it again.

use crate::delivery_notes::dto::DeliveryNoteInput;
use crate::delivery_notes::repository::{
    CancelOutcome as NoteCancel, DeliveryNotesRepository, NO_STOCK_RECORD, UpdateOutcome,
    ValidateOutcome,
};
use crate::sales_orders::model::SalesOrderFull;
use crate::sales_orders::repository::{
    CancelOutcome, ConfirmOutcome, ConfirmQuoteOutcome, SalesOrdersRepository, ToDeliveryOutcome,
    ToInvoiceOutcome,
};
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use obvia::common::error::RepositoryError;
use obvia::common::query_parser::ResourceQuery;
use obvia::tenant::inventory_movements::repository::{
    DOCUMENT_MOVEMENT, InventoryMovementsRepository,
};
use obvia::tenant::invoices::model::InvoiceFull;
use obvia::tenant::invoices::order_links;
use obvia::tenant::invoices::repository::{CreditOutcome, FinalizeOutcome, InvoicesRepository};
use obvia::tenant::quotes::repository::{
    IssueOutcome, QuotesRepository, ToInvoiceOutcome as QuoteInvoice,
};
use obvia::tenant::sales::calc::Discount;
use obvia::tenant::sales::document::DocumentDraft;
use obvia::tenant::sales::lines::SalesLineInput;
use obvia::tenant::sales::query::{
    DeliveryNoteFilterBy, DeliveryNoteOrderBy, SalesOrderFilterBy, SalesOrderOrderBy,
};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::str::FromStr;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";

const SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a400', '400000', 'Klanten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'VER', 'Verkopen', 'sale', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 sales_journal_id = '00000000-0000-0000-0000-00000000000a',
 receivable_account_id = '00000000-0000-0000-0000-00000000a400',
 revenue_account_id = '00000000-0000-0000-0000-00000000a700',
 vat_account_id = '00000000-0000-0000-0000-00000000a451';
INSERT INTO customers (id, name, status, customer_type, vat_number, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant BE', 'active', 'company', 'BE0987654394', true, false, '00000000-0000-0000-0000-000000000001');
UPDATE customers SET billing_address = '00000000-0000-0000-0000-0000000ad001';
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
INSERT INTO units_of_measure (id, unit_of_measure, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000e1', 'stuk', '00000000-0000-0000-0000-000000000001');
INSERT INTO products (id, name, unit_of_measure_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000b0001', 'Oliefilter', '00000000-0000-0000-0000-0000000000e1', '00000000-0000-0000-0000-000000000001');
INSERT INTO services (id, name, unit_of_measure_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000b0002', 'Montage', '00000000-0000-0000-0000-0000000000e1', '00000000-0000-0000-0000-000000000001');
INSERT INTO warehouses (id, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000a0001', 'Magazijn', '00000000-0000-0000-0000-000000000001');
INSERT INTO inventory (id, product_id, warehouse_id, currency_code, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000a1001', '00000000-0000-0000-0000-0000000b0001',
  '00000000-0000-0000-0000-0000000a0001', 'EUR', '00000000-0000-0000-0000-000000000001');
INSERT INTO inventory_movements (inventory_id, movement_type, quantity, tax_id, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000a1001', 'in', 10, '00000000-0000-0000-0000-000000000021',
  '00000000-0000-0000-0000-000000000001');
INSERT INTO quotes (id, customer_id, quote_date, valid_until, language, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000d0001', '00000000-0000-0000-0000-0000000c0001', '2027-03-01',
  '2027-03-31', 'nl', '00000000-0000-0000-0000-000000000001');
INSERT INTO quote_lines (quote_id, line_no, product_id, service_id, description, quantity, unit_price,
    discount_type, discount_value, tax_id, net, vat_rate, tax_label) VALUES
 ('00000000-0000-0000-0000-0000000d0001', 1, '00000000-0000-0000-0000-0000000b0001', NULL, 'Oliefilter',
  5, 10, 'amount', 5, '00000000-0000-0000-0000-000000000021', 45, 21, 'Btw 21%'),
 ('00000000-0000-0000-0000-0000000d0001', 2, NULL, '00000000-0000-0000-0000-0000000b0002', 'Montage',
  2, 50, 'none', 0, '00000000-0000-0000-0000-000000000021', 100, 21, 'Btw 21%');
"#;

const CUSTOMER: Uuid = Uuid::from_u128(0xc0001);
const QUOTE: Uuid = Uuid::from_u128(0xd0001);
const INVENTORY: Uuid = Uuid::from_u128(0xa1001);
const TAX: Uuid = Uuid::from_u128(0x21);

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap()
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

async fn version(pool: &PgPool, table: &str, id: Uuid) -> DateTime<Utc> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT updated_at FROM {table} WHERE id = $1"
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn on_hand(pool: &PgPool) -> BigDecimal {
    sqlx::query_scalar("SELECT quantity_on_hand FROM inventory WHERE id = $1")
        .bind(INVENTORY)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Per line: delivered, invoiced, to deliver, to invoice.
fn progress(order: &SalesOrderFull) -> Vec<(BigDecimal, BigDecimal, BigDecimal, BigDecimal)> {
    order
        .lines
        .iter()
        .map(|l| {
            (
                l.delivered.normalized(),
                l.invoiced.normalized(),
                l.to_deliver.normalized(),
                l.to_invoice.normalized(),
            )
        })
        .collect()
}

fn p(values: [&str; 4]) -> (BigDecimal, BigDecimal, BigDecimal, BigDecimal) {
    (
        d(values[0]).normalized(),
        d(values[1]).normalized(),
        d(values[2]).normalized(),
        d(values[3]).normalized(),
    )
}

fn statuses(order: &SalesOrderFull) -> (String, String, String) {
    (
        order.order.status.clone(),
        order.order.delivery_status.clone(),
        order.order.invoice_status.clone(),
    )
}

fn s(status: &str, delivery: &str, invoice: &str) -> (String, String, String) {
    (status.into(), delivery.into(), invoice.into())
}

/// The statuses of the order in the list must be those of the detail.
async fn list_agrees(pool: &PgPool, order: &SalesOrderFull) {
    let query =
        ResourceQuery::<SalesOrderOrderBy, SalesOrderFilterBy>::from_str("paging:1-100").unwrap();
    let (_, rows) = SalesOrdersRepository::get_paged(pool, &query)
        .await
        .unwrap();
    let row = rows.iter().find(|r| r.id == order.order.id).unwrap();
    assert_eq!(
        (
            row.status.clone(),
            row.delivery_status.clone(),
            row.invoice_status.clone()
        ),
        statuses(order)
    );
}

async fn to_invoice_ids(pool: &PgPool) -> Vec<Uuid> {
    let query = ResourceQuery::<SalesOrderOrderBy, SalesOrderFilterBy>::from_str(
        "filtering:invoice_status-|to_invoice| paging:1-100",
    )
    .unwrap();
    let (_, rows) = SalesOrdersRepository::get_paged(pool, &query)
        .await
        .unwrap();
    rows.into_iter().map(|r| r.id).collect()
}

/// The one draft delivery note of the order (made by the confirmation, a
/// backorder or a cancellation).
async fn draft_note(pool: &PgPool, order: Uuid) -> Uuid {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM delivery_notes WHERE sales_order_id = $1 AND status = 'draft'",
    )
    .bind(order)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(ids.len(), 1, "{ids:?}");
    ids[0]
}

/// The open notes of the agenda filter (open, today or week).
async fn agenda(pool: &PgPool, filter: &str) -> Vec<Uuid> {
    let query = ResourceQuery::<DeliveryNoteOrderBy, DeliveryNoteFilterBy>::from_str(&format!(
        "filtering:agenda-|{filter}| paging:1-100"
    ))
    .unwrap();
    let (_, rows) = DeliveryNotesRepository::get_paged(pool, &query)
        .await
        .unwrap();
    rows.into_iter().map(|r| r.id).collect()
}

async fn invoice(pool: &PgPool, order: Uuid, sub: Uuid) -> Uuid {
    match SalesOrdersRepository::to_invoice(
        pool,
        order,
        date("2027-03-10"),
        date("2027-04-10"),
        sub,
    )
    .await
    .unwrap()
    {
        ToInvoiceOutcome::Created(id) => id,
        other => panic!("{other:?}"),
    }
}

async fn invoice_lines(
    pool: &PgPool,
    id: Uuid,
) -> Vec<(String, BigDecimal, BigDecimal, BigDecimal)> {
    let invoice = InvoicesRepository::get_full(pool, id).await.unwrap();
    invoice
        .lines
        .iter()
        .map(|l| {
            assert!(l.sales_order_line_id.is_some(), "{}", l.description);
            (
                l.description.clone(),
                l.quantity.normalized(),
                l.discount_value.normalized(),
                l.net.normalized(),
            )
        })
        .collect()
}

fn il(
    description: &str,
    quantity: &str,
    discount: &str,
    net: &str,
) -> (String, BigDecimal, BigDecimal, BigDecimal) {
    (
        description.to_string(),
        d(quantity).normalized(),
        d(discount).normalized(),
        d(net).normalized(),
    )
}

/// The draft of invoice `full` for `customer`, with `goods` of its product
/// line; the other lines as they are.
fn redraft(full: &InvoiceFull, customer: Uuid, goods: &str) -> DocumentDraft {
    DocumentDraft {
        id: Some(full.invoice.id),
        customer_id: customer,
        date: date("2027-03-20"),
        second_date: date("2027-04-20"),
        language: "nl".to_string(),
        notes: String::new(),
        currency: Default::default(),
        lines: full
            .lines
            .iter()
            .map(|l| SalesLineInput {
                product_id: l.product_id,
                service_id: l.service_id,
                description: l.description.clone(),
                quantity: if l.product_id.is_some() {
                    d(goods)
                } else {
                    l.quantity.clone()
                },
                unit_price: l.unit_price.clone(),
                discount: Discount::None,
                discount_value: d("0"),
                tax_id: TAX,
                net: if l.product_id.is_some() {
                    l.unit_price.clone() * d(goods)
                } else {
                    l.net.clone()
                },
                sales_order_line_id: l.sales_order_line_id,
                purchase_price: None,
            })
            .collect(),
    }
}

#[tokio::test]
#[ignore]
async fn sales_orders_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let orders: &dyn SalesOrdersRepository = &pool;
    let notes: &dyn DeliveryNotesRepository = &pool;
    let invoices: &dyn InvoicesRepository = &pool;

    // --- A draft quote is not confirmed; an issued one is, once ---
    assert_eq!(
        orders
            .confirm_quote(QUOTE, date("2027-03-02"), sub)
            .await
            .unwrap(),
        ConfirmQuoteOutcome::NotConfirmable
    );
    let at = version(&pool, "quotes", QUOTE).await;
    assert!(matches!(
        QuotesRepository::issue(&pool, QUOTE, at).await.unwrap(),
        IssueOutcome::Issued
    ));
    let ConfirmQuoteOutcome::Created(order_id) = orders
        .confirm_quote(QUOTE, date("2027-03-02"), sub)
        .await
        .unwrap()
    else {
        panic!("not created");
    };
    assert_eq!(
        orders
            .confirm_quote(QUOTE, date("2027-03-02"), sub)
            .await
            .unwrap(),
        ConfirmQuoteOutcome::AlreadyOrdered
    );
    let quote = QuotesRepository::get_full(&pool, QUOTE)
        .await
        .unwrap()
        .quote;
    assert_eq!(quote.status, "accepted");
    assert_eq!(quote.sales_order_id, Some(order_id));
    assert_eq!(
        quote.sales_order_display_number.as_deref(),
        Some("B2027/00001")
    );
    // The quote is now invoiced through its order only.
    assert!(matches!(
        QuotesRepository::to_invoice(&pool, QUOTE, date("2027-03-02"), date("2027-04-01"), sub)
            .await
            .unwrap(),
        QuoteInvoice::NotInvoiceable
    ));

    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(order.order.display_number.as_deref(), Some("B2027/00001"));
    assert_eq!(
        order.order.quote_display_number.as_deref(),
        Some("O2027/00001")
    );
    assert_eq!(order.order.total, d("175.45"));
    // The service can be invoiced at once; the goods after delivery.
    assert_eq!(statuses(&order), s("confirmed", "to_deliver", "to_invoice"));
    assert_eq!(
        progress(&order),
        vec![p(["0", "0", "5", "0"]), p(["0", "0", "0", "2"])]
    );
    list_agrees(&pool, &order).await;

    // --- First delivery: 3 of 5 ---
    // The confirmation made the draft note, planned on the delivery date,
    // in the only warehouse, with only the goods and the customer address.
    let note1 = draft_note(&pool, order_id).await;
    assert_eq!(order.delivery_notes.len(), 1);
    let note = notes.get_full(note1).await.unwrap();
    assert_eq!(note.note.warehouse_name.as_deref(), Some("Magazijn"));
    assert_eq!(note.note.planned_date, date("2027-03-02"));
    assert_eq!(note.note.customer_name, "Klant BE");
    assert!(
        note.delivery_address.contains("Gent"),
        "{}",
        note.delivery_address
    );
    // The agenda by the planned day: today (or late), this week, open.
    let plan = |shift: i32| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE delivery_notes SET planned_date = current_date + $2 WHERE id = $1")
                .bind(note1)
                .bind(shift)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    plan(-3).await;
    assert!(agenda(&pool, "today").await.contains(&note1));
    assert!(agenda(&pool, "week").await.contains(&note1));
    plan(30).await;
    assert!(!agenda(&pool, "today").await.contains(&note1));
    assert!(!agenda(&pool, "week").await.contains(&note1));
    assert!(agenda(&pool, "open").await.contains(&note1));
    assert!(agenda(&pool, "all").await.contains(&note1));
    assert_eq!(note.lines.len(), 1);
    assert_eq!(note.lines[0].quantity, d("5"));
    // A second draft holds nothing more: everything is on the first.
    assert_eq!(
        orders
            .to_delivery(order_id, None, date("2027-03-05"), sub)
            .await
            .unwrap(),
        ToDeliveryOutcome::NothingToDeliver
    );
    let input = |id: Uuid, at: DateTime<Utc>, line: Uuid, quantity: &str| DeliveryNoteInput {
        id,
        updated_at: at,
        warehouse_id: Some(Uuid::from_u128(0xa0001)),
        planned_date: date("2027-03-02"),
        notes: "Achterdeur".to_string(),
        lines: vec![(line, d(quantity))],
    };
    let line1 = note.lines[0].id;
    assert_eq!(
        notes
            .update_draft(input(
                note1,
                version(&pool, "delivery_notes", note1).await,
                line1,
                "6",
            ))
            .await
            .unwrap(),
        UpdateOutcome::TooMuch("Oliefilter".to_string())
    );
    assert_eq!(
        notes
            .update_draft(input(
                note1,
                version(&pool, "delivery_notes", note1).await,
                line1,
                "3",
            ))
            .await
            .unwrap(),
        UpdateOutcome::Updated
    );
    let stale = version(&pool, "delivery_notes", note1).await;
    sqlx::query("UPDATE delivery_notes SET updated_at = clock_timestamp() WHERE id = $1")
        .bind(note1)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        notes
            .validate(note1, stale, date("2027-03-05"), sub)
            .await
            .unwrap(),
        ValidateOutcome::Changed
    );
    let at = version(&pool, "delivery_notes", note1).await;
    assert_eq!(
        notes
            .validate(note1, at, date("2027-03-05"), sub)
            .await
            .unwrap(),
        ValidateOutcome::Validated
    );
    assert_eq!(on_hand(&pool).await, d("7"));
    let note = notes.get_full(note1).await.unwrap();
    assert_eq!(note.note.display_number.as_deref(), Some("L2027/00001"));
    assert_eq!(note.note.status, "validated");
    assert_eq!(note.note.delivery_date, date("2027-03-05"));
    let (movements,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM inventory_movements
         WHERE reference_type = 'delivery_notes' AND reference_id = $1 AND quantity = -3",
    )
    .bind(note1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(movements, 1);
    // A validated note does not change.
    assert_eq!(
        notes
            .update_draft(input(
                note1,
                version(&pool, "delivery_notes", note1).await,
                line1,
                "1",
            ))
            .await
            .unwrap(),
        UpdateOutcome::NotDraft
    );

    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(statuses(&order), s("confirmed", "partial", "to_invoice"));
    assert_eq!(
        progress(&order),
        vec![p(["3", "0", "2", "3"]), p(["0", "0", "0", "2"])]
    );
    list_agrees(&pool, &order).await;
    assert!(to_invoice_ids(&pool).await.contains(&order_id));

    // --- First invoice: the 3 delivered and the 2 services ---
    let invoice1 = invoice(&pool, order_id, sub).await;
    // The amount discount of 5 on 5 pieces: 3 pieces get 3.
    assert_eq!(
        invoice_lines(&pool, invoice1).await,
        vec![
            il("Oliefilter", "3", "3", "27"),
            il("Montage", "2", "0", "100")
        ]
    );
    assert_eq!(
        orders
            .to_invoice(order_id, date("2027-03-10"), date("2027-04-10"), sub)
            .await
            .unwrap(),
        ToInvoiceOutcome::NothingToInvoice
    );
    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(statuses(&order), s("confirmed", "partial", "partial"));
    list_agrees(&pool, &order).await;
    assert!(!to_invoice_ids(&pool).await.contains(&order_id));
    let at = version(&pool, "invoices", invoice1).await;
    assert_eq!(
        invoices.finalize(invoice1, at, sub).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let full = invoices.get_full(invoice1).await.unwrap();
    assert_eq!(full.invoice.sales_order_id, Some(order_id));
    assert_eq!(
        full.invoice.sales_order_display_number.as_deref(),
        Some("B2027/00001")
    );

    // --- Second delivery: the remaining 2, and their invoice ---
    // The validation put the rest on a new draft (backorder), on the
    // same planned day; nothing more to make by hand.
    let note2 = draft_note(&pool, order_id).await;
    let backorder = notes.get_full(note2).await.unwrap();
    assert_eq!(backorder.lines[0].quantity, d("2"));
    assert_eq!(backorder.note.planned_date, date("2027-03-02"));
    assert_eq!(
        orders
            .to_delivery(order_id, None, date("2027-03-05"), sub)
            .await
            .unwrap(),
        ToDeliveryOutcome::NothingToDeliver
    );
    let at = version(&pool, "delivery_notes", note2).await;
    assert_eq!(
        notes
            .validate(note2, at, date("2027-03-06"), sub)
            .await
            .unwrap(),
        ValidateOutcome::Validated
    );
    assert_eq!(on_hand(&pool).await, d("5"));
    let invoice2 = invoice(&pool, order_id, sub).await;
    // The rest of the discount: 5 x 2/5 = 2.
    assert_eq!(
        invoice_lines(&pool, invoice2).await,
        vec![il("Oliefilter", "2", "2", "18")]
    );
    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(statuses(&order), s("done", "delivered", "invoiced"));
    list_agrees(&pool, &order).await;
    assert_eq!(order.delivery_notes.len(), 2);
    assert_eq!(order.invoices.len(), 2);
    // A delivered order is not cancelled.
    assert_eq!(
        orders.cancel(order_id).await.unwrap(),
        CancelOutcome::Delivered
    );

    // --- Cancelling a delivery that is invoiced is refused ---
    assert_eq!(
        notes.cancel(note2, sub).await.unwrap(),
        NoteCancel::Invoiced("Oliefilter".to_string())
    );
    invoices.delete_draft(invoice2).await.unwrap();
    // The movement of a delivery note is not deleted on its own.
    let (movement,): (Uuid,) =
        sqlx::query_as("SELECT id FROM inventory_movements WHERE reference_id = $1 LIMIT 1")
            .bind(note2)
            .fetch_one(&pool)
            .await
            .unwrap();
    let movements: &dyn InventoryMovementsRepository = &pool;
    assert!(matches!(
        movements.delete_by_id(movement).await,
        Err(RepositoryError::VatRule(m)) if m == DOCUMENT_MOVEMENT
    ));
    // Without the stock record the goods left from, nothing is cancelled.
    let hide = |deleted: bool| {
        sqlx::query("UPDATE inventory SET deleted_at = CASE WHEN $1 THEN now() END").bind(deleted)
    };
    hide(true).execute(&pool).await.unwrap();
    assert!(matches!(
        notes.cancel(note2, sub).await,
        Err(RepositoryError::VatRule(m)) if m == NO_STOCK_RECORD
    ));
    hide(false).execute(&pool).await.unwrap();
    assert_eq!(
        notes.get_full(note2).await.unwrap().note.status,
        "validated"
    );
    assert_eq!(on_hand(&pool).await, d("5"));
    assert_eq!(
        notes.cancel(note2, sub).await.unwrap(),
        NoteCancel::Cancelled
    );
    assert_eq!(on_hand(&pool).await, d("7"));
    assert_eq!(
        notes.cancel(note2, sub).await.unwrap(),
        NoteCancel::NotValidated
    );
    // What is open again is on a draft note.
    let note3 = draft_note(&pool, order_id).await;
    assert_eq!(
        notes.get_full(note3).await.unwrap().lines[0].quantity,
        d("2")
    );
    assert!(!agenda(&pool, "open").await.contains(&note2));
    assert!(agenda(&pool, "all").await.contains(&note2));
    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(statuses(&order), s("confirmed", "partial", "partial"));
    assert_eq!(
        progress(&order),
        vec![p(["3", "3", "2", "0"]), p(["0", "2", "0", "0"])]
    );
    list_agrees(&pool, &order).await;

    // --- A credit note gives the invoiced quantity back once final ---
    let CreditOutcome::Created(credit) = invoices
        .credit(invoice1, date("2027-03-15"), sub)
        .await
        .unwrap()
    else {
        panic!("no credit note");
    };
    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(progress(&order)[0], p(["3", "3", "2", "0"]));
    // A credit note cannot hold more than the invoice it credits.
    let full = invoices.get_full(credit).await.unwrap();
    assert!(matches!(
        invoices.update_draft(redraft(&full, CUSTOMER, "4")).await,
        Err(RepositoryError::VatRule(m)) if m == order_links::CREDIT_TOO_MUCH
    ));
    let at = version(&pool, "invoices", credit).await;
    assert_eq!(
        invoices.finalize(credit, at, sub).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(statuses(&order), s("confirmed", "partial", "to_invoice"));
    assert_eq!(
        progress(&order),
        vec![p(["3", "0", "2", "3"]), p(["0", "0", "0", "2"])]
    );
    list_agrees(&pool, &order).await;

    // --- Saving a draft invoice again keeps its order lines ---
    let invoice3 = invoice(&pool, order_id, sub).await;
    let full = invoices.get_full(invoice3).await.unwrap();
    let rule = |r: Result<InvoiceFull, RepositoryError>| match r {
        Err(RepositoryError::VatRule(m)) => m,
        other => panic!("expected a rule, got {other:?}"),
    };
    assert_eq!(
        rule(invoices.update_draft(redraft(&full, CUSTOMER, "4")).await),
        order_links::LINK_TOO_MUCH
    );
    assert_eq!(
        rule(
            invoices
                .update_draft(redraft(&full, Uuid::now_v7(), "1"))
                .await
        ),
        order_links::ORDER_CUSTOMER
    );
    let mut new_invoice = redraft(&full, CUSTOMER, "1");
    new_invoice.id = None;
    assert_eq!(
        rule(invoices.insert_draft(new_invoice, sub).await),
        order_links::LINK_WITHOUT_ORDER
    );
    let draft = redraft(&full, CUSTOMER, "1");
    invoices.update_draft(draft).await.unwrap();
    let order = orders.get_full(order_id).await.unwrap();
    assert_eq!(
        progress(&order),
        vec![p(["3", "1", "2", "2"]), p(["0", "2", "0", "0"])]
    );
    list_agrees(&pool, &order).await;

    // --- An order made directly: draft, confirmed with the next number ---
    let draft = DocumentDraft {
        id: None,
        customer_id: CUSTOMER,
        date: date("2027-04-01"),
        second_date: date("2027-04-08"),
        language: "fr".to_string(),
        notes: String::new(),
        currency: Default::default(),
        lines: vec![SalesLineInput {
            product_id: None,
            service_id: None,
            description: "Advies".to_string(),
            quantity: d("1"),
            unit_price: d("80"),
            discount: Discount::None,
            discount_value: d("0"),
            tax_id: TAX,
            net: d("80"),
            purchase_price: None,
            sales_order_line_id: None,
        }],
    };
    let direct = orders.insert_draft(draft, sub).await.unwrap();
    assert_eq!(statuses(&direct), s("draft", "none", "nothing"));
    list_agrees(&pool, &direct).await;
    let id = direct.order.id;
    assert_eq!(
        orders
            .to_invoice(id, date("2027-04-01"), date("2027-04-01"), sub)
            .await
            .unwrap(),
        ToInvoiceOutcome::NotConfirmed
    );
    assert_eq!(
        orders
            .confirm(id, direct.order.updated_at, date("2027-04-01"), sub)
            .await
            .unwrap(),
        ConfirmOutcome::Confirmed
    );
    let direct = orders.get_full(id).await.unwrap();
    assert_eq!(direct.order.display_number.as_deref(), Some("B2027/00002"));
    // Services only: nothing to deliver, the whole line to invoice.
    assert_eq!(statuses(&direct), s("confirmed", "none", "to_invoice"));
    assert_eq!(
        orders
            .to_delivery(id, None, date("2027-04-01"), sub)
            .await
            .unwrap(),
        ToDeliveryOutcome::NothingToDeliver
    );
    // Cancelling: allowed without deliveries and invoices.
    assert_eq!(orders.cancel(id).await.unwrap(), CancelOutcome::Cancelled);
    let direct = orders.get_full(id).await.unwrap();
    assert_eq!(statuses(&direct), s("cancelled", "none", "nothing"));
    list_agrees(&pool, &direct).await;
    assert_eq!(
        orders.cancel(id).await.unwrap(),
        CancelOutcome::NotConfirmed
    );
}

/// Integrity point 3: two delivery notes of the same two products, one in
/// the order filter, belt and the other belt, filter, validated at the
/// same time: the stock rows are locked in id order, so they wait for each
/// other instead of deadlocking, and both leave the stock.
#[tokio::test]
#[ignore]
async fn notes_of_the_same_products_in_another_order_do_not_deadlock() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO products (id, name, unit_of_measure_id, created_by_id) VALUES
          ('00000000-0000-0000-0000-0000000b0003', 'Riem', '00000000-0000-0000-0000-0000000000e1',
           '00000000-0000-0000-0000-000000000001');
         INSERT INTO inventory (id, product_id, warehouse_id, currency_code, created_by_id) VALUES
          ('00000000-0000-0000-0000-0000000a1003', '00000000-0000-0000-0000-0000000b0003',
           '00000000-0000-0000-0000-0000000a0001', 'EUR', '00000000-0000-0000-0000-000000000001');
         INSERT INTO inventory_movements (inventory_id, movement_type, quantity, tax_id, created_by_id) VALUES
          ('00000000-0000-0000-0000-0000000a1003', 'in', 10, '00000000-0000-0000-0000-000000000021',
           '00000000-0000-0000-0000-000000000001');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let filter = "00000000-0000-0000-0000-0000000b0001";
    let belt = "00000000-0000-0000-0000-0000000b0003";
    let mut n = 0x100u128;
    let mut note_of = async |first: &str, second: &str| {
        n += 1;
        let quote = Uuid::from_u128(0xd0000 + n);
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO quotes (id, customer_id, quote_date, valid_until, language, created_by_id)
             VALUES ('{quote}', '{CUSTOMER}', '2027-03-01', '2027-03-31', 'nl', '{USER}');
             INSERT INTO quote_lines (quote_id, line_no, product_id, description, quantity, unit_price,
                 discount_type, discount_value, tax_id, net, vat_rate, tax_label) VALUES
              ('{quote}', 1, '{first}', 'Een', 1, 10, 'none', 0, '{TAX}', 10, 21, 'Btw 21%'),
              ('{quote}', 2, '{second}', 'Twee', 1, 10, 'none', 0, '{TAX}', 10, 21, 'Btw 21%');"
        )))
        .execute(&pool)
        .await
        .unwrap();
        let at = version(&pool, "quotes", quote).await;
        QuotesRepository::issue(&pool, quote, at).await.unwrap();
        let ConfirmQuoteOutcome::Created(order) =
            SalesOrdersRepository::confirm_quote(&pool, quote, date("2027-03-02"), sub)
                .await
                .unwrap()
        else {
            panic!("not created");
        };
        let note = draft_note(&pool, order).await;
        (note, version(&pool, "delivery_notes", note).await)
    };
    for _ in 0..3 {
        let (a, at_a) = note_of(filter, belt).await;
        let (b, at_b) = note_of(belt, filter).await;
        let (x, y) = tokio::join!(
            DeliveryNotesRepository::validate(&pool, a, at_a, date("2027-03-05"), sub),
            DeliveryNotesRepository::validate(&pool, b, at_b, date("2027-03-05"), sub),
        );
        assert_eq!(x.unwrap(), ValidateOutcome::Validated);
        assert_eq!(y.unwrap(), ValidateOutcome::Validated);
    }
    let left: Vec<BigDecimal> = sqlx::query_scalar(
        "SELECT quantity_on_hand FROM inventory WHERE id IN ($1, $2) ORDER BY id",
    )
    .bind(INVENTORY)
    .bind(Uuid::from_u128(0xa1003))
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left, vec![d("4"), d("4")]);
}
