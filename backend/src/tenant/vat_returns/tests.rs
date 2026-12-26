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

//! The whole VAT return on a real database: grids at posting, back-fill,
//! the return with its sums and drill-down, the listings, closing with the
//! settlement entry and the lock. Needs a scratch database with all tenant
//! migrations and nothing else (never a real tenant):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_btw \
//!     cargo test vat_return_on_a_database -- --ignored
//!
//! It commits; recreate the scratch database before running it again.

use crate::common::error::RepositoryError;
use crate::tenant::invoices::repository::{FinalizeOutcome, InvoicesRepository};
use crate::tenant::journal_entries::repository::{
    JournalEntriesRepository, REVERSE_DOCUMENT_ENTRY, REVERSE_SETTLEMENT_ENTRY,
};
use crate::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use crate::tenant::vat_listings::repository::VatListingsRepository;
use crate::tenant::vat_return::lock::PERIOD_LOCKED;
use crate::tenant::vat_return::record::backfill;
use crate::tenant::vat_returns::dto::{GRID_INVALID, GRID_READ_ONLY, ManualGrids, UpdateInput};
use crate::tenant::vat_returns::repository::{
    CloseOutcome, CreateOutcome, UpdateOutcome, VatReturnsRepository, XmlOutcome,
};
use chrono::{DateTime, Utc};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::collections::BTreeMap;
use uuid::Uuid;

pub(crate) const USER: &str = "00000000-0000-0000-0000-000000000001";

pub(crate) const SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a400', '400000', 'Klanten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a411', '411000', 'Terug te vorderen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a412', '4112', 'Rekening-courant btw (vordering)', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a452', '4512', 'Rekening-courant btw (schuld)', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a604', '604000', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a612', '612000', 'Diensten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'VER', 'Verkopen', 'sale', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000b', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000c', 'DIV', 'Diverse', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 sales_journal_id = '00000000-0000-0000-0000-00000000000a',
 purchase_journal_id = '00000000-0000-0000-0000-00000000000b',
 receivable_account_id = '00000000-0000-0000-0000-00000000a400',
 revenue_account_id = '00000000-0000-0000-0000-00000000a700',
 vat_account_id = '00000000-0000-0000-0000-00000000a451',
 payable_account_id = '00000000-0000-0000-0000-00000000a440',
 deductible_vat_account_id = '00000000-0000-0000-0000-00000000a411',
 vat_settlement_payable_account_id = '00000000-0000-0000-0000-00000000a452',
 vat_settlement_recoverable_account_id = '00000000-0000-0000-0000-00000000a412';
INSERT INTO customers (id, name, status, customer_type, vat_number, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant BE', 'active', 'company', 'BE0987654394', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0002', 'Client FR', 'active', 'company', 'FR12345678901', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0003', 'Leverancier BE', 'active', 'company', 'BE0111222376', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0004', 'Lieferant DE', 'active', 'company', 'DE123456789', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0005', 'Kleine klant', 'active', 'company', 'BE0222333403', true, false, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000007', 0, 'Btw 0% S (unknown to the pack)', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, supply_kind, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000c0', 0, 'Intracommunautaire levering', 'BE', 'K', 'goods', '00000000-0000-0000-0000-000000000001');
"#;

pub(crate) async fn sales_draft(
    pool: &PgPool,
    n: u128,
    customer: u128,
    date: &str,
    tax: &str,
    net: &str,
) -> Uuid {
    let id = Uuid::from_u128(0xd000 + n);
    sqlx::query(
        "INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, created_by_id)
         VALUES ($1, 'invoice', $2, $3::date, $3::date + 30, 'nl', $4::uuid)",
    )
    .bind(id)
    .bind(Uuid::from_u128(0xc0000 + customer))
    .bind(date)
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net, vat_rate)
         SELECT $1, 1, 'Line', 1, $3::numeric, t.id, $3::numeric, t.rate FROM taxes t WHERE t.id = $2::uuid",
    )
    .bind(id)
    .bind(tax)
    .bind(net)
    .execute(pool)
    .await
    .unwrap();
    id
}

pub(crate) async fn purchase_draft(
    pool: &PgPool,
    n: u128,
    supplier: u128,
    date: &str,
    reverse_charge: bool,
    account: &str,
    net: &str,
) -> Uuid {
    let id = Uuid::from_u128(0xe000 + n);
    sqlx::query(
        "INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date, due_date,
             reverse_charge, created_by_id)
         VALUES ($1, 'invoice', $2, $3, $4::date, $4::date + 30, $5, $6::uuid)",
    )
    .bind(id)
    .bind(Uuid::from_u128(0xc0000 + supplier))
    .bind(format!("F{n}"))
    .bind(date)
    .bind(reverse_charge)
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity,
             unit_price, tax_id, vat_rate, expense_account_id, net)
         VALUES ($1, 1, 'Line', 1, $2::numeric, '00000000-0000-0000-0000-000000000021', 21,
                 $3::uuid, $2::numeric)",
    )
    .bind(id)
    .bind(net)
    .bind(account)
    .execute(pool)
    .await
    .unwrap();
    id
}

/// A draft credit note of `invoice` (sales or purchase).
async fn credit_draft(
    pool: &PgPool,
    purchase: bool,
    n: u128,
    invoice: Uuid,
    date: &str,
    net: &str,
) -> Uuid {
    let id = Uuid::from_u128(if purchase { 0xe800 } else { 0xd800 } + n);
    if purchase {
        sqlx::query(
            "INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date,
                 due_date, reverse_charge, credited_invoice_id, created_by_id)
             SELECT $1, 'credit_note', supplier_id, $3, $4::date, $4::date + 30, reverse_charge,
                 id, $5::uuid FROM purchase_invoices WHERE id = $2",
        )
        .bind(id)
        .bind(invoice)
        .bind(format!("C{n}"))
        .bind(date)
        .bind(USER)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description,
                 quantity, unit_price, tax_id, vat_rate, expense_account_id, net)
             SELECT $1, 1, 'Line', 1, $3::numeric, tax_id, vat_rate, expense_account_id,
                 $3::numeric FROM purchase_invoice_lines WHERE purchase_invoice_id = $2",
        )
        .bind(id)
        .bind(invoice)
        .bind(net)
        .execute(pool)
        .await
        .unwrap();
    } else {
        sqlx::query(
            "INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language,
                 credited_invoice_id, created_by_id)
             SELECT $1, 'credit_note', customer_id, $3::date, $3::date + 30, 'nl', id, $4::uuid
             FROM invoices WHERE id = $2",
        )
        .bind(id)
        .bind(invoice)
        .bind(date)
        .bind(USER)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price,
                 tax_id, net, vat_rate)
             SELECT $1, 1, 'Line', 1, $3::numeric, tax_id, $3::numeric, vat_rate
             FROM invoice_lines WHERE invoice_id = $2",
        )
        .bind(id)
        .bind(invoice)
        .bind(net)
        .execute(pool)
        .await
        .unwrap();
    }
    id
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

pub(crate) async fn finalize_sale(
    pool: &PgPool,
    id: Uuid,
) -> Result<FinalizeOutcome, RepositoryError> {
    let at = version(pool, "invoices", id).await;
    InvoicesRepository::finalize(pool, id, at, Uuid::parse_str(USER).unwrap()).await
}

async fn try_finalize_purchase(pool: &PgPool, id: Uuid) -> FinalizeOutcome {
    let at = version(pool, "purchase_invoices", id).await;
    PurchaseInvoicesRepository::finalize(pool, id, at, Uuid::parse_str(USER).unwrap())
        .await
        .unwrap()
}

pub(crate) async fn finalize_purchase(pool: &PgPool, id: Uuid) {
    assert_eq!(
        try_finalize_purchase(pool, id).await,
        FinalizeOutcome::Finalized
    );
}

/// (invoice date, booking date) of a purchase document.
async fn purchase_dates(pool: &PgPool, id: Uuid) -> (String, String) {
    sqlx::query_as(
        "SELECT p.invoice_date::text, e.entry_date::text FROM purchase_invoices p
         JOIN accounting_entries e ON e.id = p.journal_entry_id WHERE p.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn grid_list(view: &crate::tenant::vat_returns::model::VatReturnView) -> Vec<(String, String)> {
    view.grids
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub(crate) async fn close_return(pool: &PgPool, id: Uuid) -> CloseOutcome {
    let at = VatReturnsRepository::get(pool, id)
        .await
        .unwrap()
        .updated_at;
    VatReturnsRepository::close(pool, id, at, Uuid::parse_str(USER).unwrap())
        .await
        .unwrap()
}

pub(crate) async fn next_return(pool: &PgPool) -> Uuid {
    let CreateOutcome::Created(id) =
        VatReturnsRepository::create(pool, None, Uuid::parse_str(USER).unwrap())
            .await
            .unwrap()
    else {
        panic!("not created");
    };
    id
}

pub(crate) const TAX_21: &str = "00000000-0000-0000-0000-000000000021";
const TAX_7: &str = "00000000-0000-0000-0000-000000000007";
const TAX_K: &str = "00000000-0000-0000-0000-0000000000c0";
pub(crate) const ACC_604: &str = "00000000-0000-0000-0000-00000000a604";
const ACC_612: &str = "00000000-0000-0000-0000-00000000a612";

#[tokio::test]
#[ignore]
async fn vat_return_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();

    // Posted "before the VAT return existed": no grids while the company is
    // not Belgian, then filled in by the back-fill.
    sqlx::query("UPDATE owner_profile SET vat_number = 'NL123456789B01'")
        .execute(&pool)
        .await
        .unwrap();
    let early = sales_draft(&pool, 1, 1, "2027-01-15", TAX_21, "1000.00").await;
    assert_eq!(
        finalize_sale(&pool, early).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    // A tax rate the pack does not know: the entry stays without grids.
    let unknown = sales_draft(&pool, 4, 1, "2027-01-20", TAX_7, "50.00").await;
    assert_eq!(
        finalize_sale(&pool, unknown).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let none: i64 = sqlx::query_scalar("SELECT count(*) FROM accounting_line_vat_grids")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(none, 0);
    sqlx::query("UPDATE owner_profile SET vat_number = 'BE0123456749'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(backfill(&pool).await.unwrap(), 1);
    assert_eq!(backfill(&pool).await.unwrap(), 0);
    // Recomputing an entry that is done is allowed (back-fill after a rule
    // change), and gives the same grids.
    sqlx::query("DELETE FROM accounting_entry_vat_done")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(backfill(&pool).await.unwrap(), 1);

    let intra = sales_draft(&pool, 2, 2, "2027-02-10", TAX_K, "500.00").await;
    assert_eq!(
        finalize_sale(&pool, intra).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    // A Belgian company: the invoice gets the structured reference of its
    // pack.
    let reference: Option<String> =
        sqlx::query_scalar("SELECT structured_reference FROM invoices WHERE id = $1")
            .bind(intra)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(reference.is_some_and(|r| r.starts_with("+++")));
    let goods = purchase_draft(&pool, 1, 3, "2027-02-20", false, ACC_604, "200.00").await;
    finalize_purchase(&pool, goods).await;
    let services = purchase_draft(&pool, 2, 4, "2027-03-05", true, ACC_612, "100.00").await;
    finalize_purchase(&pool, services).await;

    // A normal purchase is booked on its own date.
    assert_eq!(
        purchase_dates(&pool, goods).await,
        ("2027-02-20".into(), "2027-02-20".into())
    );
    // Entries cannot be reversed when they belong to a document.
    let goods_entry: Uuid =
        sqlx::query_scalar("SELECT journal_entry_id FROM purchase_invoices WHERE id = $1")
            .bind(goods)
            .fetch_one(&pool)
            .await
            .unwrap();
    match JournalEntriesRepository::reverse(
        &pool,
        goods_entry,
        "2027-03-31".parse().unwrap(),
        Uuid::from_u128(0xf2027),
        "Storno".into(),
        sub,
    )
    .await
    {
        Err(RepositoryError::VatRule(message)) => assert_eq!(message, REVERSE_DOCUMENT_ENTRY),
        other => panic!("not refused: {other:?}"),
    }

    let id = next_return(&pool).await;
    // An invoice of the year before (no return covers it), credited later.
    let old = sales_draft(&pool, 5, 5, "2026-12-10", TAX_21, "100.00").await;
    assert_eq!(
        finalize_sale(&pool, old).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    // The first period comes from all posted sales and purchases.
    let view = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(view.period_start.to_string(), "2027-01-01");
    // The sale with the unknown tax rate has no grids: listed, and closing
    // is refused until its tax is fixed.
    assert_eq!(view.entries_without_grids, 1);
    let missing = VatReturnsRepository::without_grids(&pool, id)
        .await
        .unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].document_id, Some(unknown));
    assert_eq!(
        close_return(&pool, id).await,
        CloseOutcome::EntriesWithoutGrids(1)
    );
    sqlx::query("UPDATE taxes SET tax_category = 'Z' WHERE id = $1::uuid")
        .bind(TAX_7)
        .execute(&pool)
        .await
        .unwrap();
    // A manual entry on a VAT account, without grids: the ledger and the
    // return differ by its amount (10.00), and by the VAT of the 2026
    // invoice that no return covers (21.00).
    let manual: Uuid = sqlx::query_scalar(
        "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000c', '00000000-0000-0000-0000-0000000f2027',
                 '2027-03-10', $1::uuid) RETURNING id",
    )
    .bind(USER)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit) VALUES
         ($1, 1, '00000000-0000-0000-0000-00000000a604', 10, 0),
         ($1, 2, '00000000-0000-0000-0000-00000000a451', 0, 10)",
    )
    .bind(manual)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE accounting_entries SET status = 'posted', number = 1, posted_at = now(),
             posted_by_id = $2::uuid WHERE id = $1",
    )
    .bind(manual)
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    let view = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(view.entries_without_grids, 0);
    assert_eq!(
        (
            view.ledger_balance.as_str(),
            view.return_balance.as_str(),
            view.balance_difference.as_str()
        ),
        ("199.00", "168.00", "31.00")
    );
    assert_eq!(view.period_end.to_string(), "2027-03-31");
    let expected: Vec<(&str, &str)> = vec![
        ("00", "50.00"),
        ("03", "1000.00"),
        ("46", "500.00"),
        ("54", "210.00"),
        ("55", "21.00"),
        ("59", "63.00"),
        ("71", "168.00"),
        ("81", "200.00"),
        ("82", "100.00"),
        ("88", "100.00"),
    ];
    let grids: Vec<(&str, &str)> = view
        .grids
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(grids, expected);
    assert_eq!(
        (view.total_xx.as_str(), view.total_yy.as_str()),
        ("231.00", "63.00")
    );
    assert_eq!(
        (view.total_due.as_str(), view.total_refund.as_str()),
        ("168.00", "0.00")
    );

    let lines = VatReturnsRepository::lines(&pool, id, "03".into())
        .await
        .unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].document_kind.as_deref(), Some("invoice"));
    assert_eq!(lines[0].contact_name.as_deref(), Some("Klant BE"));
    assert_eq!(lines[0].amount, "1000.00");
    let lines = VatReturnsRepository::lines(&pool, id, "88".into())
        .await
        .unwrap();
    assert_eq!(lines[0].document_kind.as_deref(), Some("purchase_invoice"));
    // Grid 46 gathers the stored code with its listing letter (46L).
    let lines = VatReturnsRepository::lines(&pool, id, "46".into())
        .await
        .unwrap();
    assert_eq!(
        lines.iter().map(|l| l.amount.as_str()).collect::<Vec<_>>(),
        ["500.00"]
    );

    let intra_rows = VatListingsRepository::intra(
        &pool,
        "2027-01-01".parse().unwrap(),
        "2027-03-31".parse().unwrap(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(intra_rows.len(), 1);
    assert_eq!(
        (
            intra_rows[0].vat_number.as_str(),
            intra_rows[0].code.as_str(),
            intra_rows[0].amount.as_str()
        ),
        ("FR12345678901", "L", "500.00")
    );
    assert_eq!(intra_rows[0].problem, None);
    let clients = VatListingsRepository::clients(&pool, 2027)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(clients.len(), 1);
    assert_eq!(
        (
            clients[0].vat_number.as_str(),
            clients[0].turnover.as_str(),
            clients[0].vat.as_str()
        ),
        ("BE0987654394", "1050.00", "210.00")
    );
    let XmlOutcome::File(file) = VatReturnsRepository::xml(&pool, id).await.unwrap() else {
        panic!("no xml");
    };
    assert_eq!(file.file_name, "btw-aangifte-2027-Q1.xml");
    assert!(
        file.content
            .contains("<Amount GridNumber=\"71\">168.00</Amount>")
    );

    // Customer data changed after the documents: the listings keep the
    // copies on the documents.
    sqlx::query(
        "UPDATE customers SET name = 'Nieuwe naam', vat_number = 'BE0555666775' WHERE id = $1",
    )
    .bind(Uuid::from_u128(0xc0001))
    .execute(&pool)
    .await
    .unwrap();
    let clients = VatListingsRepository::clients(&pool, 2027)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (clients[0].name.as_str(), clients[0].vat_number.as_str()),
        ("Klant BE", "BE0987654394")
    );

    assert_eq!(close_return(&pool, id).await, CloseOutcome::Closed);
    let closed = VatReturnsRepository::get(&pool, id).await.unwrap();
    // Once closed the difference is still shown (without the settlement).
    assert_eq!(closed.balance_difference, "31.00");
    assert_eq!(closed.status, "closed");
    assert_eq!(closed.grids, view.grids);
    let entry = closed.settlement_entry_id.expect("settlement entry");
    assert_eq!(
        closed.settlement_entry_display_number.as_deref(),
        Some("DIV/2027/00002")
    );
    let settlement: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT a.code, l.debit::text, l.credit::text FROM accounting_entry_lines l
         JOIN accounting_accounts a ON a.id = l.account_id WHERE l.entry_id = $1 ORDER BY a.code",
    )
    .bind(entry)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        settlement,
        vec![
            ("411000".into(), "0.00".into(), "63.00".into()),
            ("451000".into(), "262.00".into(), "0.00".into()),
            ("4512".into(), "0.00".into(), "199.00".into()),
        ]
    );
    let locked: Option<chrono::NaiveDate> =
        sqlx::query_scalar("SELECT vat_locked_until FROM invoicing_settings")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(locked.map(|d| d.to_string()).as_deref(), Some("2027-03-31"));

    // The closed period is locked: making a document final is refused, and
    // the database refuses any posting itself.
    let late = sales_draft(&pool, 3, 1, "2027-03-30", TAX_21, "10.00").await;
    match finalize_sale(&pool, late).await {
        Err(RepositoryError::VatRule(message)) => assert_eq!(message, PERIOD_LOCKED),
        other => panic!("not refused: {other:?}"),
    }
    let draft: Uuid = sqlx::query_scalar(
        "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000c', '00000000-0000-0000-0000-0000000f2027',
                 '2027-03-15', $1::uuid) RETURNING id",
    )
    .bind(USER)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit) VALUES
         ($1, 1, '00000000-0000-0000-0000-00000000a604', 10, 0),
         ($1, 2, '00000000-0000-0000-0000-00000000a440', 0, 10)",
    )
    .bind(draft)
    .execute(&pool)
    .await
    .unwrap();
    let refused = sqlx::query(
        "UPDATE accounting_entries SET status = 'posted', number = 99, posted_at = now(),
             posted_by_id = $2::uuid WHERE id = $1",
    )
    .bind(draft)
    .bind(USER)
    .execute(&pool)
    .await
    .map_err(RepositoryError::from)
    .unwrap_err();
    assert!(refused.is_period_locked());
    match JournalEntriesRepository::reverse(
        &pool,
        entry,
        "2027-04-01".parse().unwrap(),
        Uuid::from_u128(0xf2027),
        "Storno".into(),
        sub,
    )
    .await
    {
        Err(RepositoryError::VatRule(message)) => assert_eq!(message, REVERSE_SETTLEMENT_ENTRY),
        other => panic!("not refused: {other:?}"),
    }

    // Purchases received late, dated in the closed period, are booked on
    // the first open day and count in the next return.
    let late_invoice = purchase_draft(&pool, 3, 3, "2027-03-20", false, ACC_604, "100.00").await;
    finalize_purchase(&pool, late_invoice).await;
    assert_eq!(
        purchase_dates(&pool, late_invoice).await,
        ("2027-03-20".into(), "2027-04-01".into())
    );
    let late_credit = credit_draft(&pool, true, 1, goods, "2027-03-25", "20.00").await;
    finalize_purchase(&pool, late_credit).await;
    assert_eq!(
        purchase_dates(&pool, late_credit).await,
        ("2027-03-25".into(), "2027-04-01".into())
    );
    // A credit note of an invoice of an earlier year: the customer is on
    // the client listing whatever the amount.
    let old_credit = credit_draft(&pool, false, 1, old, "2027-05-05", "10.00").await;
    assert_eq!(
        finalize_sale(&pool, old_credit).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let clients = VatListingsRepository::clients(&pool, 2027)
        .await
        .unwrap()
        .unwrap();
    let small: Vec<(&str, &str, &str)> = clients
        .iter()
        .map(|c| (c.vat_number.as_str(), c.turnover.as_str(), c.vat.as_str()))
        .collect();
    assert_eq!(
        small,
        vec![
            ("BE0222333403", "-10.00", "-2.10"),
            ("BE0987654394", "1050.00", "210.00")
        ]
    );

    // The next period follows; a closed return cannot be deleted.
    let next = next_return(&pool).await;
    let next_view = VatReturnsRepository::get(&pool, next).await.unwrap();
    assert_eq!(next_view.period_start.to_string(), "2027-04-01");
    // Received credit notes only in 85 with their VAT in 63; 81 is not
    // lowered.
    assert_eq!(
        grid_list(&next_view),
        pairs(&[
            ("49", "10.00"),
            ("59", "21.00"),
            ("63", "4.20"),
            ("64", "2.10"),
            ("72", "18.90"),
            ("81", "100.00"),
            ("85", "20.00")
        ])
    );
    assert_eq!(next_view.balance_difference, "0.00");
    // Issue #6: a draft with a stored grid 91 (no longer editable) keeps it
    // when its other grids are saved; the amount is shown, never counted.
    sqlx::query("UPDATE vat_returns SET manual_grids = '{\"91\": \"1200.00\"}' WHERE id = $1")
        .bind(next)
        .execute(&pool)
        .await
        .unwrap();
    let before = VatReturnsRepository::get(&pool, next).await.unwrap();
    assert_eq!(
        format!(
            "{:?}",
            VatReturnsRepository::update_manual(
                &pool,
                next,
                before.updated_at,
                BTreeMap::from([("62".to_string(), "1.00".to_string())]),
            )
            .await
            .unwrap()
        ),
        "Updated"
    );
    let saved = VatReturnsRepository::get(&pool, next).await.unwrap();
    assert_eq!(
        saved.manual_grids,
        BTreeMap::from([
            ("62".to_string(), "1.00".to_string()),
            ("91".to_string(), "1200.00".to_string()),
        ])
    );
    assert!(!saved.grids.contains_key("91"));
    assert_eq!(saved.total_refund, "19.90");

    // Issue #7: the form of the period defines the grids typed in, for the
    // screen and the update alike: 61 and 62 on a current return.
    assert_eq!(saved.country, "BE");
    let fields: Vec<(String, bool)> = saved
        .manual_fields
        .iter()
        .map(|f| (f.code.clone(), f.editable))
        .collect();
    assert_eq!(fields, vec![("61".into(), true), ("62".into(), true)]);
    assert_eq!(
        VatReturnsRepository::manual_fields(&pool, next)
            .await
            .unwrap(),
        saved.manual_fields
    );
    // Writing 91 on a current return is refused, the draft untouched; the
    // request of older clients (grid_91) the same way.
    let refused = |json: serde_json::Value| {
        let mut input = serde_json::json!({
            "id": next.to_string(),
            "updated_at": saved.updated_at.to_rfc3339(),
        });
        input
            .as_object_mut()
            .unwrap()
            .extend(json.as_object().unwrap().clone());
        let input: UpdateInput = serde_json::from_value(input).unwrap();
        ManualGrids::parse(&input, &saved.manual_fields).unwrap_err()
    };
    assert_eq!(
        refused(serde_json::json!({"grid_91": "5"}))["grid_91"],
        GRID_INVALID
    );
    assert_eq!(
        refused(serde_json::json!({"grids": {"62": "2", "91": "5"}}))["grid_91"],
        GRID_INVALID
    );
    assert_eq!(
        VatReturnsRepository::update_manual(
            &pool,
            next,
            saved.updated_at,
            BTreeMap::from([
                ("62".to_string(), "2.00".to_string()),
                ("91".to_string(), "5.00".to_string()),
            ]),
        )
        .await
        .unwrap(),
        UpdateOutcome::NotEditable("91".into())
    );
    let untouched = VatReturnsRepository::get(&pool, next).await.unwrap();
    assert_eq!(untouched.manual_grids, saved.manual_grids);
    assert_eq!(untouched.updated_at, saved.updated_at);

    // A return of a period before the abolition of 91: there 91 is a field,
    // read-only; its stored value counts, is refused as input and survives
    // a save of 61.
    let old: Uuid = sqlx::query_scalar(
        "INSERT INTO vat_returns (period_start, period_end, created_by_id, country, manual_grids)
         VALUES ('2021-07-01', '2021-09-30', $1, 'BE', '{\"91\": \"300.00\"}') RETURNING id",
    )
    .bind(sub)
    .fetch_one(&pool)
    .await
    .unwrap();
    let old_view = VatReturnsRepository::get(&pool, old).await.unwrap();
    let old_fields: Vec<(String, bool)> = old_view
        .manual_fields
        .iter()
        .map(|f| (f.code.clone(), f.editable))
        .collect();
    assert_eq!(
        old_fields,
        vec![
            ("61".into(), true),
            ("62".into(), true),
            ("91".into(), false)
        ]
    );
    assert_eq!(old_view.grids.get("91").map(String::as_str), Some("300.00"));
    let input: UpdateInput = serde_json::from_value(serde_json::json!({
        "id": old.to_string(),
        "updated_at": old_view.updated_at.to_rfc3339(),
        "grids": {"91": "1"},
    }))
    .unwrap();
    assert_eq!(
        ManualGrids::parse(&input, &old_view.manual_fields).unwrap_err()["grid_91"],
        GRID_READ_ONLY
    );
    assert_eq!(
        VatReturnsRepository::update_manual(
            &pool,
            old,
            old_view.updated_at,
            BTreeMap::from([("91".to_string(), "1.00".to_string())]),
        )
        .await
        .unwrap(),
        UpdateOutcome::NotEditable("91".into())
    );
    assert_eq!(
        VatReturnsRepository::update_manual(
            &pool,
            old,
            old_view.updated_at,
            BTreeMap::from([("61".to_string(), "3.00".to_string())]),
        )
        .await
        .unwrap(),
        UpdateOutcome::Updated
    );
    assert_eq!(
        VatReturnsRepository::get(&pool, old)
            .await
            .unwrap()
            .manual_grids,
        BTreeMap::from([
            ("61".to_string(), "3.00".to_string()),
            ("91".to_string(), "300.00".to_string()),
        ])
    );
    sqlx::query("DELETE FROM vat_returns WHERE id = $1")
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();

    // A company of a country without a VAT return (here: the Netherlands,
    // no pack) gets no Belgian rules: no new return, no closing, no XML of
    // a draft; its existing Belgian returns stay viewable with the Belgian
    // grids they were made with.
    sqlx::query("INSERT INTO company_country (country_code) VALUES ('NL')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        VatReturnsRepository::create(&pool, None, sub)
            .await
            .unwrap(),
        CreateOutcome::NoPack
    );
    let legacy = VatReturnsRepository::get(&pool, next).await.unwrap();
    assert_eq!(legacy.country, "BE");
    assert_eq!(legacy.total_refund, saved.total_refund);
    assert_eq!(legacy.manual_fields, saved.manual_fields);
    assert_eq!(close_return(&pool, next).await, CloseOutcome::NoPack);
    assert!(matches!(
        VatReturnsRepository::xml(&pool, next).await.unwrap(),
        XmlOutcome::NoPack
    ));
    sqlx::query("DELETE FROM company_country")
        .execute(&pool)
        .await
        .unwrap();
    // The invoice constraint no longer asks for a reference (Hungary, no
    // pack): every invoice finalized here under the Belgian or the legacy
    // pack (the derived Dutch number at the start) still got one.
    let without: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM invoices WHERE status = 'final' AND structured_reference IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let finals: i64 = sqlx::query_scalar("SELECT count(*) FROM invoices WHERE status = 'final'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(finals > 0);
    assert_eq!(without, 0);
    assert_eq!(
        format!(
            "{:?}",
            VatReturnsRepository::delete(&pool, id).await.unwrap()
        ),
        "Closed"
    );
    assert_eq!(
        format!(
            "{:?}",
            VatReturnsRepository::delete(&pool, next).await.unwrap()
        ),
        "Deleted"
    );

    // A period with only a purchase credit note: nothing negative, the
    // return closes.
    let q2 = next_return(&pool).await;
    assert_eq!(close_return(&pool, q2).await, CloseOutcome::Closed);
    let only_credit = credit_draft(&pool, true, 2, goods, "2027-08-10", "50.00").await;
    finalize_purchase(&pool, only_credit).await;
    let q3 = next_return(&pool).await;
    let q3_view = VatReturnsRepository::get(&pool, q3).await.unwrap();
    assert_eq!(q3_view.period_start.to_string(), "2027-07-01");
    assert_eq!(
        grid_list(&q3_view),
        pairs(&[("63", "10.50"), ("71", "10.50"), ("85", "50.00")])
    );
    assert!(matches!(
        VatReturnsRepository::xml(&pool, q3).await.unwrap(),
        XmlOutcome::File(_)
    ));
    assert_eq!(close_return(&pool, q3).await, CloseOutcome::Closed);

    // Issue #6: a Belgian number with a wrong check number is not left out
    // of the client listing but shown, and its XML refused; an
    // intra-Community number is not cut to fit but refused.
    sqlx::query(
        "INSERT INTO customers (id, name, status, customer_type, vat_number, is_customer, is_supplier, created_by_id) VALUES
         ('00000000-0000-0000-0000-0000000c0006', 'Oud nummer', 'active', 'company', 'BE0987654321', true, false, $1::uuid),
         ('00000000-0000-0000-0000-0000000c0007', 'Klant NL', 'active', 'company', 'NL123456789B019', true, false, $1::uuid)",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    let wrong_be = sales_draft(&pool, 50, 6, "2027-10-05", TAX_21, "400.00").await;
    let wrong_nl = sales_draft(&pool, 51, 7, "2027-10-06", TAX_K, "300.00").await;
    for id in [wrong_be, wrong_nl] {
        assert_eq!(
            finalize_sale(&pool, id).await.unwrap(),
            FinalizeOutcome::Finalized
        );
    }
    let clients = VatListingsRepository::clients(&pool, 2027)
        .await
        .unwrap()
        .unwrap();
    let wrong: Vec<(&str, &str, &str, bool)> = clients
        .iter()
        .filter(|c| c.invalid)
        .map(|c| {
            (
                c.name.as_str(),
                c.vat_number.as_str(),
                c.turnover.as_str(),
                c.invalid,
            )
        })
        .collect();
    assert_eq!(wrong, vec![("Oud nummer", "BE0987654321", "400.00", true)]);
    match VatListingsRepository::clients_xml(&pool, 2027)
        .await
        .unwrap()
    {
        XmlOutcome::Invalid(problems) => {
            assert_eq!(problems.len(), 1);
            assert!(
                problems[0].contains("Oud nummer (BE0987654321)"),
                "{problems:?}"
            );
        }
        other => panic!("not refused: {other:?}"),
    }
    let (q4_start, q4_end) = ("2027-10-01".parse().unwrap(), "2027-12-31".parse().unwrap());
    let intra = VatListingsRepository::intra(&pool, q4_start, q4_end)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(intra[0].vat_number, "NL123456789B019");
    assert_eq!(intra[0].problem.as_deref(), Some("vat_invalid"));
    match VatListingsRepository::intra_xml(&pool, q4_start, q4_end)
        .await
        .unwrap()
    {
        XmlOutcome::Invalid(problems) => {
            assert!(
                problems[0].contains("Klant NL (NL123456789B019)"),
                "{problems:?}"
            );
        }
        other => panic!("not refused: {other:?}"),
    }

    // A late purchase whose first open day has no fiscal year is refused.
    sqlx::query("UPDATE invoicing_settings SET vat_locked_until = '2027-12-31'")
        .execute(&pool)
        .await
        .unwrap();
    let no_year = purchase_draft(&pool, 4, 3, "2027-11-15", false, ACC_604, "10.00").await;
    assert_eq!(
        try_finalize_purchase(&pool, no_year).await,
        FinalizeOutcome::NoFiscalYearForLateBooking
    );
}

/// ADR 0017: a Belgian company with the module be_intervat deactivated
/// closes its return without the Intervat XML (here the XML could not even
/// be made: the declarant's VAT number is invalid), and asking for the XML
/// of the closed return says none was stored.
#[tokio::test]
#[ignore]
async fn vat_return_closes_without_intervat_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    crate::modules::register_built(&["be_intervat"]);
    sqlx::query("INSERT INTO company_country (country_code, derived) VALUES ('BE', false)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE owner_profile SET vat_number = 'BE0000000000'")
        .execute(&pool)
        .await
        .unwrap();
    let id = next_return(&pool).await;
    assert!(crate::modules::repository::is_active(&pool, "be_intervat").await);
    assert!(
        matches!(close_return(&pool, id).await, CloseOutcome::Xml(_)),
        "with Intervat active the XML is required"
    );
    let mut conn = pool.acquire().await.unwrap();
    crate::modules::repository::deactivate(&mut conn, "be_intervat", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(close_return(&pool, id).await, CloseOutcome::Closed);
    assert!(matches!(
        VatReturnsRepository::xml(&pool, id).await.unwrap(),
        XmlOutcome::Xml(crate::tenant::vat_return::xml::XmlError::NotStored)
    ));
}

/// Issue #7: the returns made before the country column are marked as
/// Belgian (the only grids Obvia had), so they keep their grids. Needs its
/// own empty scratch database:
///
///   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_empty \
///     cargo test vat_return_country_migration -- --ignored
#[tokio::test]
#[ignore]
async fn vat_return_country_migration_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    let all = sqlx::migrate!("./migrations/tenant");
    let mut before = sqlx::migrate!("./migrations/tenant");
    before.migrations = all
        .migrations
        .iter()
        .filter(|m| m.version < 20261223120000)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    before.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
         INSERT INTO vat_returns (period_start, period_end, created_by_id, status, closed_at,
                                  closed_by_id, xml)
         VALUES ('2026-10-01', '2026-12-31', '00000000-0000-0000-0000-000000000001', 'closed',
                 now(), '00000000-0000-0000-0000-000000000001', '<xml/>');
         INSERT INTO vat_returns (period_start, period_end, created_by_id, updated_at)
         VALUES ('2027-01-01', '2027-03-31', '00000000-0000-0000-0000-000000000001',
                 '2027-01-02T10:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let before: Vec<(String, DateTime<Utc>)> =
        sqlx::query_as("SELECT status::TEXT, updated_at FROM vat_returns ORDER BY period_start")
            .fetch_all(&pool)
            .await
            .unwrap();
    // A closed return cannot be changed (trigger): the migration must not
    // touch the rows, nor a draft's version.
    all.run(&pool).await.unwrap();
    let after: Vec<(String, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT status::TEXT, updated_at, country FROM vat_returns ORDER BY period_start",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(after.len(), 2);
    for ((status, at), (status_after, at_after, country)) in before.iter().zip(&after) {
        assert_eq!((status, at), (status_after, at_after));
        assert_eq!(country, "BE");
    }
    assert_eq!(after[0].0, "closed");
    // New rows name their country.
    assert!(
        sqlx::query(
            "INSERT INTO vat_returns (period_start, period_end, created_by_id)
             VALUES ('2027-04-01', '2027-06-30', '00000000-0000-0000-0000-000000000001')",
        )
        .execute(&pool)
        .await
        .is_err()
    );
}

/// Issue #7: a company whose pack has no VAT return (here: a confirmed
/// Dutch company, the unsupported pack) still lists and opens the returns
/// it made before (marked BE), but cannot make or close one.
mod routes_without_a_pack {
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::vat_returns::model::VatReturnView;
    use crate::tenant::vat_returns::repository::MockVatReturnsRepository;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use chrono::Utc;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn old_return(id: Uuid) -> VatReturnView {
        VatReturnView {
            id,
            period_start: "2026-10-01".parse().unwrap(),
            period_end: "2026-12-31".parse().unwrap(),
            status: "closed".into(),
            grids: BTreeMap::from([("03".to_string(), "100.00".to_string())]),
            manual_grids: BTreeMap::new(),
            country: "BE".into(),
            manual_fields: Vec::new(),
            total_due: "21.00".into(),
            total_refund: "0.00".into(),
            total_xx: "21.00".into(),
            total_yy: "0.00".into(),
            ledger_balance: "0.00".into(),
            return_balance: "0.00".into(),
            balance_difference: "0.00".into(),
            entries_without_grids: 0,
            settlement_entry_id: None,
            settlement_entry_display_number: None,
            closed_at: Some(Utc::now()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn app(repo: MockVatReturnsRepository, country: &str) -> Router {
        let mut state = MockAppState::new();
        crate::countries::repository::tests::with_country(&mut state, Some(country));
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let repo = Arc::new(repo);
        state
            .expect_vat_returns_repo()
            .returning(move |_| Ok(repo.clone()));
        Router::new().nest(
            "/api",
            crate::tenant::vat_returns::routes::routes(Arc::new(state)),
        )
    }

    fn request(method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7()))),
            )
            .header("Content-Type", "application/json")
            .method(method)
            .uri(uri)
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn older_returns_stay_readable_without_a_pack() {
        let id = Uuid::now_v7();
        let mut repo = MockVatReturnsRepository::new();
        repo.expect_list()
            .returning(move || Ok(vec![old_return(id)]));
        repo.expect_get().returning(move |_| Ok(old_return(id)));
        repo.expect_create().never();
        repo.expect_close().never();
        repo.expect_xml().never();
        let app = app(repo, "NL");
        let response = app
            .clone()
            .oneshot(request("GET", "/api/vat_returns/list", json!({})))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = extract_json_response(response).await;
        assert_eq!(body["data"][0]["country"], "BE");
        let response = app
            .clone()
            .oneshot(request(
                "GET",
                &format!("/api/vat_returns/get?uuid={id}"),
                json!({}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        for (method, uri, body) in [
            ("POST", "/api/vat_returns/create".to_string(), json!({})),
            (
                "POST",
                "/api/vat_returns/close".to_string(),
                json!({"id": id.to_string(), "updated_at": Utc::now().to_rfc3339()}),
            ),
            ("GET", format!("/api/vat_returns/xml?id={id}"), json!({})),
        ] {
            let response = app
                .clone()
                .oneshot(request(method, &uri, body))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
            assert_eq!(
                extract_json_response(response).await["error"]["message"],
                json!(crate::countries::middleware::UNAVAILABLE),
                "{uri}"
            );
        }
    }
}

/// Issue #9: the non-deductible VAT is now shared over expense accounts in
/// whole cents by the largest remainder. A document posted under the
/// earlier rounding (0.02 over four accounts was 0.01, 0.01, 0.01, -0.01)
/// keeps its posted amounts per account when its grids are recomputed, and
/// a credit note of the whole invoice mirrors them, so the two net to zero
/// per account.
#[tokio::test]
#[ignore]
async fn grids_and_credit_notes_follow_the_posted_costs_on_a_database() {
    use bigdecimal::BigDecimal;
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    // Goods 604000 and 601000, services 612000 and 610000.
    sqlx::raw_sql(
        "INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
          ('00000000-0000-0000-0000-00000000a601', '601000', 'Grondstoffen', '00000000-0000-0000-0000-000000000001'),
          ('00000000-0000-0000-0000-00000000a610', '610000', 'Huur', '00000000-0000-0000-0000-000000000001');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let a604 = Uuid::parse_str(ACC_604).unwrap();
    let a612 = Uuid::parse_str(ACC_612).unwrap();
    let a601 = Uuid::from_u128(0xa601);
    let a610 = Uuid::from_u128(0xa610);
    let accounts = [a604, a612, a601, a610];
    let invoice = Uuid::from_u128(0xe0901);
    sqlx::query(
        "INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date, due_date,
             reverse_charge, created_by_id)
         VALUES ($1, 'invoice', '00000000-0000-0000-0000-0000000c0003', 'F901', '2027-02-20',
                 '2027-03-20', false, $2::uuid)",
    )
    .bind(invoice)
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    // Four lines of 0.02 at 21 %, no VAT deductible: 0.02 of VAT is cost.
    for (n, account) in accounts.iter().enumerate() {
        sqlx::query(
            "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity,
                 unit_price, tax_id, vat_rate, deductible_percent, expense_account_id, net)
             VALUES ($1, $2, 'Line', 1, 0.02, $3::uuid, 21, 0, $4, 0.02)",
        )
        .bind(invoice)
        .bind(n as i32 + 1)
        .bind(TAX_21)
        .bind(account)
        .execute(&pool)
        .await
        .unwrap();
    }
    finalize_purchase(&pool, invoice).await;
    let entry: Uuid =
        sqlx::query_scalar("SELECT journal_entry_id FROM purchase_invoices WHERE id = $1")
            .bind(invoice)
            .fetch_one(&pool)
            .await
            .unwrap();
    let per_account = |entry: Uuid| {
        let pool = pool.clone();
        async move {
            let mut out = Vec::new();
            for account in accounts {
                let v: BigDecimal = sqlx::query_scalar(
                    "SELECT coalesce(sum(debit - credit), 0) FROM accounting_entry_lines
                     WHERE entry_id = $1 AND account_id = $2",
                )
                .bind(entry)
                .bind(account)
                .fetch_one(&pool)
                .await
                .unwrap();
                out.push(v.with_scale(2).to_string());
            }
            out
        }
    };
    // Posted now: one cent each to the first two accounts.
    assert_eq!(per_account(entry).await, ["0.03", "0.03", "0.02", "0.02"]);
    let grids = |entry: Uuid| {
        let pool = pool.clone();
        async move {
            let rows: Vec<(String, BigDecimal)> = sqlx::query_as(
                "SELECT g.grid, g.amount FROM accounting_line_vat_grids g
                 JOIN accounting_entry_lines l ON l.id = g.line_id
                 WHERE l.entry_id = $1 AND g.grid IN ('81', '82') ORDER BY g.grid",
            )
            .bind(entry)
            .fetch_all(&pool)
            .await
            .unwrap();
            rows.into_iter()
                .map(|(g, a)| (g, a.with_scale(2).to_string()))
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(grids(entry).await, pairs(&[("81", "0.05"), ("82", "0.05")]));
    // As the earlier rounding posted it: 0.03, 0.03, 0.03, 0.01.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "SET session_replication_role = replica;
         UPDATE accounting_entry_lines SET debit = 0.03 WHERE entry_id = '{entry}' AND account_id = '{a601}';
         UPDATE accounting_entry_lines SET debit = 0.01 WHERE entry_id = '{entry}' AND account_id = '{a610}';
         SET session_replication_role = origin;"
    )))
    .execute(&pool)
    .await
    .unwrap();
    // Recomputed grids follow the posted lines: goods 0.06, services 0.04.
    let mut conn = pool.acquire().await.unwrap();
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    assert!(
        crate::tenant::vat_return::record::regrade(&mut tx, entry)
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    assert_eq!(grids(entry).await, pairs(&[("81", "0.06"), ("82", "0.04")]));

    // A credit note of the whole invoice mirrors the posted costs.
    let credit = Uuid::from_u128(0xe8901);
    sqlx::query(
        "INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date,
             due_date, reverse_charge, credited_invoice_id, created_by_id)
         SELECT $1, 'credit_note', supplier_id, 'C901', '2027-03-10', '2027-04-10', false, id,
             $3::uuid FROM purchase_invoices WHERE id = $2",
    )
    .bind(credit)
    .bind(invoice)
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity,
             unit_price, tax_id, vat_rate, deductible_percent, expense_account_id, net)
         SELECT $1, line_no, description, quantity, unit_price, tax_id, vat_rate,
             deductible_percent, expense_account_id, net
         FROM purchase_invoice_lines WHERE purchase_invoice_id = $2",
    )
    .bind(credit)
    .bind(invoice)
    .execute(&pool)
    .await
    .unwrap();
    finalize_purchase(&pool, credit).await;
    let credit_entry: Uuid =
        sqlx::query_scalar("SELECT journal_entry_id FROM purchase_invoices WHERE id = $1")
            .bind(credit)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        per_account(credit_entry).await,
        ["-0.03", "-0.03", "-0.03", "-0.01"]
    );
}

/// A VAT return closes while an entry dated in its period is posted by
/// hand in the journal of the settlement entry (integrity point 3): the
/// posting waits for the closing, then sees the new lock date and is
/// refused. Before, the posting locked the journal first and waited for the
/// settings row only in the lock trigger, while the closing held the
/// settings row and then locked the journal for its settlement entry:
/// PostgreSQL aborted one of them ("deadlock detected").
#[tokio::test]
#[ignore]
async fn posting_while_a_vat_return_closes_waits_and_is_refused() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let entry = Uuid::from_u128(0xe0001);
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
         VALUES ('{entry}', '00000000-0000-0000-0000-00000000000c',
                 '00000000-0000-0000-0000-0000000f2026', '2026-02-10', '{USER}');
         INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit) VALUES
          ('{entry}', 1, '{ACC_604}', 10, 0),
          ('{entry}', 2, '00000000-0000-0000-0000-00000000a440', 0, 10);"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let at = version(&pool, "accounting_entries", entry).await;

    // The closing, as `close` does it: the settings row first, the new
    // lock date at the end, committed after the posting started.
    let mut closing = pool.begin().await.unwrap();
    sqlx::raw_sql(
        "SELECT id FROM invoicing_settings FOR UPDATE;
         UPDATE invoicing_settings SET vat_locked_until = '2026-03-31';",
    )
    .execute(&mut *closing)
    .await
    .unwrap();
    let other = pool.clone();
    let posting =
        tokio::spawn(async move { JournalEntriesRepository::post(&other, entry, at, sub).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !posting.is_finished(),
        "the posting did not wait for the closing"
    );
    // The settlement entry of the closing, in the journal of the posting.
    sqlx::query("SELECT id FROM accounting_journals WHERE id = $1 FOR UPDATE")
        .bind(Uuid::from_u128(0xc))
        .execute(&mut *closing)
        .await
        .unwrap();
    closing.commit().await.unwrap();
    let result = posting.await.unwrap();
    assert!(
        matches!(&result, Err(e) if e.is_period_locked()),
        "{result:?}"
    );
    let status: String = sqlx::query_scalar("SELECT status FROM accounting_entries WHERE id = $1")
        .bind(entry)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "draft");
}
