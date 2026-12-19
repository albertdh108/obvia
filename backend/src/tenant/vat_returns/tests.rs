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
use crate::tenant::vat_returns::repository::{
    CloseOutcome, CreateOutcome, VatReturnsRepository, XmlOutcome,
};
use chrono::{DateTime, Utc};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::collections::BTreeMap;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";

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

async fn purchase_draft(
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

async fn finalize_purchase(pool: &PgPool, id: Uuid) {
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

/// Turns the small business exemption of the Dutch pack on or off as if
/// on `today`.
pub(crate) async fn kor_switch(
    pool: &PgPool,
    switch: crate::countries::small_business::Switch,
    today: &str,
) -> crate::countries::small_business::SwitchPlan {
    let mut tx = pool.begin().await.unwrap();
    let plan = crate::countries::small_business::switch(
        &mut tx,
        &crate::countries::nl::Netherlands,
        &switch,
        today.parse().unwrap(),
        Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    plan
}

pub(crate) fn kor_on(start: &str) -> crate::countries::small_business::Switch {
    crate::countries::small_business::Switch {
        enabled: true,
        start_date: Some(start.parse().unwrap()),
        ..Default::default()
    }
}

async fn close_return(pool: &PgPool, id: Uuid) -> CloseOutcome {
    let at = VatReturnsRepository::get(pool, id)
        .await
        .unwrap()
        .updated_at;
    VatReturnsRepository::close(pool, id, at, Uuid::parse_str(USER).unwrap())
        .await
        .unwrap()
}

async fn next_return(pool: &PgPool) -> Uuid {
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
const ACC_604: &str = "00000000-0000-0000-0000-00000000a604";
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

/// A Dutch company (its own scratch database): accounts of the NL chart,
/// 1550 btw-afdracht as settlement account (countries/nl/setup.json).
const NL_SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000ad001', 'NL', '1011 AB', 'Amsterdam', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'NL123456789B01',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a130', '1300', 'Debiteuren', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a160', '1600', 'Crediteuren', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a150', '1500', 'Btw hoog tarief', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a154', '1540', 'Voorbelasting', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a155', '1550', 'Btw-afdracht', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a400', '4000', 'Kosten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a800', '8000', 'Omzet', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'VK', 'Verkopen', 'sale', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000b', 'IK', 'Inkopen', 'purchase', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000c', 'MEM', 'Memoriaal', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 vat_period = 'quarter',
 sales_journal_id = '00000000-0000-0000-0000-00000000000a',
 purchase_journal_id = '00000000-0000-0000-0000-00000000000b',
 receivable_account_id = '00000000-0000-0000-0000-00000000a130',
 revenue_account_id = '00000000-0000-0000-0000-00000000a800',
 vat_account_id = '00000000-0000-0000-0000-00000000a150',
 payable_account_id = '00000000-0000-0000-0000-00000000a160',
 deductible_vat_account_id = '00000000-0000-0000-0000-00000000a154',
 vat_settlement_payable_account_id = '00000000-0000-0000-0000-00000000a155',
 vat_settlement_recoverable_account_id = '00000000-0000-0000-0000-00000000a155';
INSERT INTO customers (id, name, status, customer_type, vat_number, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant NL', 'active', 'company', 'NL111111111B01', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0002', 'Client BE', 'active', 'company', 'BE0987654321', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0003', 'Leverancier NL', 'active', 'company', 'NL222222222B01', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0004', 'Lieferant DE', 'active', 'company', 'DE123456789', false, true, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'NL', 'S', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000009', 9, 'Btw 9%', 'NL', 'S', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000a0', 0, 'Btw 0%', 'NL', 'Z', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000ae', 0, 'Btw verlegd', 'NL', 'AE', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, supply_kind, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000c0', 0, 'Intracommunautaire levering', 'NL', 'K', 'goods', '00000000-0000-0000-0000-000000000001');
"#;

/// The Dutch return (OB-aangifte) of a quarter: every rubriek, credit notes
/// negative, the whole euros, closing without a file with the settlement on
/// 1550 and the period lock, the PDF, and no return under the KOR. Runs the
/// unfinished NL pack (`WITH_UNFINISHED`); needs a scratch database with
/// all tenant migrations and nothing else; it commits.
#[tokio::test]
#[ignore]
async fn ob_aangifte_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::countries::WITH_UNFINISHED
        .scope(true, nl_vat_return(url))
        .await;
}

async fn nl_vat_return(url: String) {
    use crate::countries::small_business::{
        END_BEFORE_EXEMPT_DOCUMENT, END_NOT_AT_PERIOD_END, INTRA_COMMUNITY_UNDER_EXEMPTION,
        PREVIOUS_YEAR_TURNOVER_REQUIRED, START_BEFORE_VAT_DOCUMENT, START_IN_CLOSED_RETURN,
        START_NOT_AT_PERIOD_START, Switch, SwitchPlan, setting_on,
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(NL_SEED).execute(&pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(
        crate::countries::pack_for(&mut conn)
            .await
            .unwrap()
            .country(),
        "NL"
    );
    const TAX_9: &str = "00000000-0000-0000-0000-000000000009";
    const TAX_0: &str = "00000000-0000-0000-0000-0000000000a0";
    const TAX_AE: &str = "00000000-0000-0000-0000-0000000000ae";
    const ACC_4000: &str = "00000000-0000-0000-0000-00000000a400";

    // Register numbers (KvK) of the company and the Dutch customer: they go
    // into the copies on the invoice, and from there to Peppol (D6).
    sqlx::raw_sql(
        "UPDATE owner_profile SET registration_number = '12345678';
         UPDATE customers SET registration_number = '87654321'
          WHERE id = '00000000-0000-0000-0000-0000000c0001';",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Sales: 21 %, 9 %, 0 %, an intra-Community supply, a domestic reverse
    // charge, and a credit note of part of the 21 % invoice.
    let high = sales_draft(&pool, 1, 1, "2027-01-15", TAX_21, "1000.00").await;
    let low = sales_draft(&pool, 2, 1, "2027-01-16", TAX_9, "200.00").await;
    let zero = sales_draft(&pool, 3, 1, "2027-01-17", TAX_0, "50.00").await;
    let icp = sales_draft(&pool, 4, 2, "2027-02-01", TAX_K, "400.00").await;
    let shifted = sales_draft(&pool, 5, 1, "2027-02-02", TAX_AE, "300.00").await;
    for id in [high, low, zero, icp, shifted] {
        assert_eq!(
            finalize_sale(&pool, id).await.unwrap(),
            FinalizeOutcome::Finalized
        );
    }
    let credit = credit_draft(&pool, false, 1, high, "2027-03-01", "100.00").await;
    assert_eq!(
        finalize_sale(&pool, credit).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    // The invoice carries the RF reference of the NL pack.
    let reference: String =
        sqlx::query_scalar("SELECT structured_reference FROM invoices WHERE id = $1")
            .bind(high)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(crate::countries::eu::rf_valid(&reference), "{reference}");

    // Peppol: KvK 0106 for the company and the Dutch customer from the
    // copies; the Belgian customer's copy has no register number and keeps
    // 0208 from its VAT number.
    let copies = |id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (serde_json::Value, serde_json::Value)>(
                "SELECT seller, customer FROM invoices WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    use crate::tenant::peppol::build::party_from_copy;
    let (seller, buyer) = copies(high).await;
    let legal = |copy: &serde_json::Value| party_from_copy(copy, None, None).legal_id;
    assert_eq!(legal(&seller), Some(("0106".into(), "12345678".into())));
    assert_eq!(legal(&buyer), Some(("0106".into(), "87654321".into())));
    let (_, belgian) = copies(icp).await;
    assert!(belgian.get("registration_number").is_none());
    assert_eq!(legal(&belgian), Some(("0208".into(), "0987654321".into())));

    // The customer screen stores the register number (an OIN here) through
    // the repository, on insert and on update.
    {
        use crate::tenant::customers::dto::user_input::CustomerUserInput;
        use crate::tenant::customers::repository::CustomersRepository;
        let sub = Uuid::parse_str(USER).unwrap();
        // The customer is read back with its author's name.
        sqlx::query("UPDATE users SET first_name = 'Test', last_name = 'Gebruiker' WHERE id = $1")
            .bind(sub)
            .execute(&pool)
            .await
            .unwrap();
        let mut input = CustomerUserInput {
            id: "".parse().unwrap(),
            name: "Gemeente Voorbeeld".parse().unwrap(),
            contact_name: None,
            email: "".parse().unwrap(),
            phone_number: "".parse().unwrap(),
            vat_number: "".parse().unwrap(),
            language: None,
            payment_days: None,
            is_customer: true,
            is_supplier: false,
            iban: None,
            bic: None,
            registration_number: Some("00000001001234567000".into()),
            expense_account_id: None,
            status: "active".parse().unwrap(),
            customer_type: "legal".parse().unwrap(),
            billing_address: None,
            mailing_address: None,
        };
        let made = CustomersRepository::insert(&pool, &input, sub)
            .await
            .unwrap();
        let full = CustomersRepository::get_by_id(&pool, made.id)
            .await
            .unwrap();
        assert_eq!(
            full.registration_number.as_deref(),
            Some("00000001001234567000")
        );
        input.id = made.id.to_string().parse().unwrap();
        input.registration_number = None;
        CustomersRepository::update(&pool, &input, sub)
            .await
            .unwrap();
        let full = CustomersRepository::get_by_id(&pool, made.id)
            .await
            .unwrap();
        assert_eq!(full.registration_number, None);
    }

    // Purchases: a domestic one with VAT, one from an EU supplier with the
    // VAT shifted to us.
    let domestic = purchase_draft(&pool, 1, 3, "2027-02-10", false, ACC_4000, "500.00").await;
    let from_eu = purchase_draft(&pool, 2, 4, "2027-02-11", true, ACC_4000, "250.00").await;
    finalize_purchase(&pool, domestic).await;
    finalize_purchase(&pool, from_eu).await;

    let id = next_return(&pool).await;
    let view = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(view.period_start.to_string(), "2027-01-01");
    assert_eq!(view.period_end.to_string(), "2027-03-31");
    assert_eq!(view.country, "NL");
    assert_eq!(view.filing, "none");
    assert_eq!(view.entries_without_grids, 0);
    assert_eq!(
        grid_list(&view),
        pairs(&[
            ("1a_btw", "189.00"),
            ("1a_omzet", "900.00"),
            ("1b_btw", "18.00"),
            ("1b_omzet", "200.00"),
            ("1e_omzet", "350.00"),
            ("3b_omzet", "400.00"),
            ("4b_btw", "52.50"),
            ("4b_omzet", "250.00"),
            ("5b_btw", "157.50"),
            ("totaal_te_betalen", "102.00"),
        ])
    );
    assert_eq!(view.total_xx, "259.50");
    assert_eq!(view.total_yy, "157.50");
    // The books agree with the return.
    assert_eq!(view.ledger_balance, "102.00");
    assert_eq!(view.balance_difference, "0.00");
    let whole = view.whole_euros.clone().unwrap();
    let whole_grids: Vec<(String, String)> = whole.grids.into_iter().collect();
    assert_eq!(
        whole_grids,
        pairs(&[
            ("1a_btw", "189"),
            ("1a_omzet", "900"),
            ("1b_btw", "18"),
            ("1b_omzet", "200"),
            ("1e_omzet", "350"),
            ("3b_omzet", "400"),
            ("4b_btw", "52"),
            ("4b_omzet", "250"),
            ("5b_btw", "158"),
        ])
    );
    assert_eq!(
        (whole.due.as_str(), whole.deductible.as_str()),
        ("259", "158")
    );
    assert_eq!(whole.balance, "101");

    // Private use typed in (1d): in 5a and the total.
    let at = view.updated_at;
    let manual = [("1d_btw".to_string(), "10.25".to_string())].into();
    VatReturnsRepository::update_manual(&pool, id, at, manual)
        .await
        .unwrap();
    let view = VatReturnsRepository::get(&pool, id).await.unwrap();
    let whole = view.whole_euros.clone().unwrap();
    assert_eq!(whole.grids["1d_btw"], "10");
    assert_eq!((whole.due.as_str(), whole.balance.as_str()), ("269", "111"));
    assert_eq!(view.total_due, "112.25");
    // Not booked yet: the books are 10.25 short, and it shows.
    assert_eq!(view.return_balance, "112.25");
    assert_eq!(view.balance_difference, "-10.25");
    assert!(view.signed_manual);

    // The drill-down of a form grid finds the invoice and the credit note.
    let lines = VatReturnsRepository::lines(&pool, id, "1a_omzet".into())
        .await
        .unwrap();
    let amounts: Vec<&str> = lines.iter().map(|l| l.amount.as_str()).collect();
    assert_eq!(amounts, ["1000.00", "-100.00"]);

    // The PDF: the form in its order, in whole euros.
    let printed = crate::tenant::vat_returns::print::print_return(
        &view,
        "Test BV",
        "NL123456789B01",
        crate::common::i18n::Lang::Nl,
    )
    .unwrap();
    let pdf = crate::common::i18n::scope(crate::common::i18n::Lang::Nl, async {
        crate::common::pdf::PdfGenerator::gen_pdf_temporary(
            &crate::common::pdf::PdfTemplates::VatReturnView,
            printed,
        )
    })
    .await
    .unwrap();
    let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
    for expected in [
        "Btw-aangifte",
        "Concept",
        "Leveringen/diensten belast met hoog tarief",
        "Omzet",
        "Totaal te betalen of terug te vragen",
        "111",
        "158",
    ] {
        assert!(text.contains(expected), "{expected} missing in\n{text}");
    }
    let first = text.find("1a").unwrap();
    assert!(first < text.find("5b").unwrap());

    // Closing books 1d on 1515 btw privégebruik: without that account in
    // the chart the return does not close.
    assert_eq!(
        close_return(&pool, id).await,
        CloseOutcome::ManualGridAccount("1d_btw".into())
    );
    sqlx::query(
        "INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
          ('00000000-0000-0000-0000-00000000a151', '1515', 'Btw privégebruik', $1::uuid)",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();

    // Closing: no file, the settlement on 1550, the period locked.
    assert_eq!(close_return(&pool, id).await, CloseOutcome::Closed);
    let (xml, settlement): (Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT xml, settlement_entry_id FROM vat_returns WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(xml, None);
    let settlement = settlement.unwrap();
    let afdracht: (String, String) = sqlx::query_as(
        "SELECT sum(l.debit)::text, sum(l.credit)::text FROM accounting_entry_lines l
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE l.entry_id = $1 AND a.code = '1550'",
    )
    .bind(settlement)
    .fetch_one(&pool)
    .await
    .unwrap();
    // The typed-in 1d is owed too: 1550 takes 112.25, 1515 the debit of
    // 10.25 (cleared once the private use is booked there).
    assert_eq!(afdracht, ("0.00".to_string(), "112.25".to_string()));
    let privé: (String, String) = sqlx::query_as(
        "SELECT sum(l.debit)::text, sum(l.credit)::text FROM accounting_entry_lines l
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE l.entry_id = $1 AND a.code = '1515'",
    )
    .bind(settlement)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(privé, ("10.25".to_string(), "0.00".to_string()));
    let locked: Option<chrono::NaiveDate> =
        sqlx::query_scalar("SELECT vat_locked_until FROM invoicing_settings")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(locked.map(|d| d.to_string()).as_deref(), Some("2027-03-31"));
    let closed = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(closed.whole_euros.unwrap().balance, "111");
    // The private use itself was never booked on 1515: still visible.
    assert_eq!(closed.balance_difference, "-10.25");
    assert!(matches!(
        VatReturnsRepository::xml(&pool, id).await.unwrap(),
        XmlOutcome::Xml(crate::tenant::vat_return::xml::XmlError::NoFiling)
    ));

    // The KOR: from the first day of a quarter (art. 25a lid 5), not from
    // a day of the closed return, not before a document with VAT (the
    // invoice of 2 April), then from 1 July.
    assert_eq!(
        kor_switch(&pool, kor_on("2027-03-15"), "2027-03-01").await,
        SwitchPlan::RefusedUntil(START_NOT_AT_PERIOD_START, "2027-04-01".parse().unwrap())
    );
    assert_eq!(
        kor_switch(&pool, kor_on("2027-01-01"), "2027-03-01").await,
        SwitchPlan::Refused(START_IN_CLOSED_RETURN)
    );
    let late = sales_draft(&pool, 6, 1, "2027-04-02", TAX_21, "10.00").await;
    assert_eq!(
        finalize_sale(&pool, late).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    assert_eq!(
        kor_switch(&pool, kor_on("2027-04-01"), "2027-03-01").await,
        SwitchPlan::Refused(START_BEFORE_VAT_DOCUMENT)
    );
    // The books start in 2027: the owner gives the turnover of 2026.
    assert_eq!(
        kor_switch(&pool, kor_on("2027-07-01"), "2027-03-01").await,
        SwitchPlan::Refused(PREVIOUS_YEAR_TURNOVER_REQUIRED)
    );
    let with_2026 = Switch {
        previous_year_turnover: Some("12000.00".into()),
        ..kor_on("2027-07-01")
    };
    assert_eq!(
        kor_switch(&pool, with_2026, "2027-03-01").await,
        SwitchPlan::Open("2027-07-01".parse().unwrap())
    );
    // The second quarter is before the KOR (the invoice of 2 April has
    // VAT): it still has a return. Under the KOR from its first day a
    // quarter has none (opgaaf_icp_on_a_database checks the listing).
    assert!(matches!(
        VatReturnsRepository::create(&pool, None, Uuid::parse_str(USER).unwrap())
            .await
            .unwrap(),
        CreateOutcome::Created(_)
    ));

    // A credit note of an invoice with VAT from before the KOR corrects
    // that VAT; it carries no KOR mention.
    let credit = credit_draft(&pool, false, 2, low, "2027-07-10", "20.00").await;
    assert_eq!(
        finalize_sale(&pool, credit).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let (seller, vat): (serde_json::Value, String) =
        sqlx::query_as("SELECT seller, total_vat::text FROM invoices WHERE id = $1")
            .bind(credit)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(seller.get("small_business_exemption").is_none());
    assert_eq!(vat, "1.80");
    // A new invoice with VAT is refused; an exempt one has the mention.
    let taxed = sales_draft(&pool, 7, 1, "2027-07-11", TAX_21, "10.00").await;
    assert_eq!(
        finalize_sale(&pool, taxed).await.unwrap(),
        FinalizeOutcome::VatUnderExemption
    );
    sqlx::query(
        "INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000000e0', 0, 'Vrijgesteld (KOR)', 'NL', 'E', $1::uuid)",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    let exempt = sales_draft(
        &pool,
        8,
        1,
        "2027-07-12",
        "00000000-0000-0000-0000-0000000000e0",
        "50.00",
    )
    .await;
    assert_eq!(
        finalize_sale(&pool, exempt).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let (seller,): (serde_json::Value,) =
        sqlx::query_as("SELECT seller FROM invoices WHERE id = $1")
            .bind(exempt)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(seller["small_business_exemption"].is_string());
    // No intra-community supply under the KOR (directive art. 139(1)).
    let intra = sales_draft(&pool, 10, 2, "2027-07-13", TAX_K, "40.00").await;
    assert_eq!(
        finalize_sale(&pool, intra).await.unwrap(),
        FinalizeOutcome::ExemptionRefused(INTRA_COMMUNITY_UNDER_EXEMPTION)
    );

    // A purchase under the KOR: its VAT is cost, nothing on 1540, no 5b.
    let bought = purchase_draft(&pool, 3, 3, "2027-07-15", false, ACC_4000, "100.00").await;
    finalize_purchase(&pool, bought).await;
    let booked: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT a.code, l.debit::text, l.credit::text FROM purchase_invoices p
         JOIN accounting_entry_lines l ON l.entry_id = p.journal_entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE p.id = $1 ORDER BY a.code",
    )
    .bind(bought)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        booked,
        [
            ("1600".to_string(), "0.00".to_string(), "121.00".to_string()),
            ("4000".to_string(), "121.00".to_string(), "0.00".to_string()),
        ]
    );
    let grids: Vec<(String,)> = sqlx::query_as(
        "SELECT g.grid FROM purchase_invoices p
         JOIN accounting_entry_lines l ON l.entry_id = p.journal_entry_id
         JOIN accounting_line_vat_grids g ON g.line_id = l.id
         WHERE p.id = $1 AND g.grid LIKE '5b%'",
    )
    .bind(bought)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(grids.is_empty(), "{grids:?}");

    // Off: not before the last exempt invoice; then history stays.
    let off = |end: &str| Switch {
        enabled: false,
        end_date: Some(end.parse().unwrap()),
        ..Switch::default()
    };
    assert_eq!(
        kor_switch(&pool, off("2027-07-11"), "2027-08-01").await,
        SwitchPlan::Refused(END_BEFORE_EXEMPT_DOCUMENT)
    );
    // A voluntary end falls on the end of a quarter; the limit crossed
    // ends it at once.
    assert_eq!(
        kor_switch(&pool, off("2027-07-31"), "2027-08-01").await,
        SwitchPlan::Refused(END_NOT_AT_PERIOD_END)
    );
    let crossed = Switch {
        limit_crossed: true,
        ..off("2027-07-31")
    };
    assert_eq!(
        kor_switch(&pool, crossed, "2027-08-01").await,
        SwitchPlan::Close("2027-07-31".parse().unwrap())
    );
    let setting = setting_on(&mut conn).await.unwrap();
    assert!(!setting.enabled);
    assert!(setting.applies_on("2027-07-15".parse().unwrap()));
    assert!(!setting.applies_on("2027-08-01".parse().unwrap()));
    // The purchase of July keeps its grids as booked when they are
    // recomputed after the KOR ended.
    let entry: Uuid =
        sqlx::query_scalar("SELECT journal_entry_id FROM purchase_invoices WHERE id = $1")
            .bind(bought)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        crate::tenant::vat_return::record::regrade(&mut conn, entry)
            .await
            .unwrap()
    );
    let grids: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM purchase_invoices p
         JOIN accounting_entry_lines l ON l.entry_id = p.journal_entry_id
         JOIN accounting_line_vat_grids g ON g.line_id = l.id
         WHERE p.id = $1 AND g.grid LIKE '5b%'",
    )
    .bind(bought)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(grids, 0);
    // From August: VAT again.
    let after = sales_draft(&pool, 9, 1, "2027-08-03", TAX_21, "10.00").await;
    assert_eq!(
        finalize_sale(&pool, after).await.unwrap(),
        FinalizeOutcome::Finalized
    );
}

/// The Dutch opgaaf ICP: per VAT number goods, services and simplified ABC
/// supplies in whole euros, a credit note netted, a customer without a VAT
/// number kept off the form, the check against rubriek 3b of the same
/// quarter, the period rules of art. 37a lid 3 (50,000 euro), the PDF, and
/// no listing under the KOR. Runs the unfinished NL pack; needs a scratch
/// database with all tenant migrations and nothing else; it commits.
#[tokio::test]
#[ignore]
async fn opgaaf_icp_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::countries::WITH_UNFINISHED
        .scope(true, nl_icp(url))
        .await;
}

async fn nl_icp(url: String) {
    use crate::tenant::vat_listings::icp::{
        IcpOutcome, IcpPeriod, NO_ICP, PERIOD_SHAPE, QUARTER_NOT_ALLOWED, TWO_MONTHS, print_icp,
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(NL_SEED).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        r#"
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad007', 'DE', '10115', 'Berlin', 'Hauptstrasse', '1', '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, vat_number, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0005', 'Kunde DE', 'active', 'company', 'DE123456789', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0006', 'Client FR', 'active', 'company', 'FR12345678901', true, false, '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, billing_address, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0007', 'Kunde ohne Nummer', 'active', 'company', '00000000-0000-0000-0000-0000000ad007', true, false, '00000000-0000-0000-0000-000000000001');
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    const TAX_AE: &str = "00000000-0000-0000-0000-0000000000ae";
    let d = |s: &str| s.parse::<chrono::NaiveDate>().unwrap();
    let icp = |start: &'static str, end: &'static str| {
        let pool = pool.clone();
        async move {
            VatListingsRepository::icp(&pool, d(start), d(end))
                .await
                .unwrap()
        }
    };

    // Q1 2027: goods to BE (credited in part), services to DE, an ABC
    // supply to BE, goods to FR, and goods to a German customer without a
    // VAT number.
    let goods_be = sales_draft(&pool, 1, 2, "2027-01-10", TAX_K, "400.00").await;
    let services = sales_draft(&pool, 2, 5, "2027-02-05", TAX_AE, "300.50").await;
    let abc = sales_draft(&pool, 3, 2, "2027-02-06", TAX_K, "120.40").await;
    let goods_fr = sales_draft(&pool, 4, 6, "2027-03-01", TAX_K, "99.50").await;
    let no_number = sales_draft(&pool, 5, 7, "2027-03-02", TAX_K, "10.00").await;
    // A company has one K tax per rate (the taxes key is rate, country and
    // category), so the ABC supply is made with the K tax set to
    // triangular for the time of that invoice (open point, D10).
    let kind = |k: &'static str| {
        sqlx::query("UPDATE taxes SET supply_kind = $1 WHERE id = $2::uuid")
            .bind(k)
            .bind(TAX_K)
            .execute(&pool)
    };
    for id in [goods_be, services, abc, goods_fr, no_number] {
        kind(if id == abc { "triangular" } else { "goods" })
            .await
            .unwrap();
        assert_eq!(
            finalize_sale(&pool, id).await.unwrap(),
            FinalizeOutcome::Finalized
        );
    }
    kind("goods").await.unwrap();
    let credit = credit_draft(&pool, false, 1, goods_be, "2027-03-05", "50.00").await;
    assert_eq!(
        finalize_sale(&pool, credit).await.unwrap(),
        FinalizeOutcome::Finalized
    );

    let IcpOutcome::View(view) = icp("2027-01-01", "2027-03-31").await else {
        panic!("Q1 refused");
    };
    assert_eq!(view.period, IcpPeriod::Quarter);
    assert_eq!(view.deadline, d("2027-04-30"));
    // Country, number, goods, services, ABC, problem; one text per row.
    let rows: Vec<String> = view
        .rows
        .iter()
        .map(|r| {
            format!(
                "{}|{}|{}|{}|{}|{}",
                r.country,
                r.vat_number,
                r.goods,
                r.services,
                r.triangular,
                r.problem.as_deref().unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            "||10|||no_vat_number",
            "BE|0987654321|350||120|",
            "DE|123456789||301||",
            "FR|12345678901|100|||",
        ]
    );
    // 350 + 120 + 301 + 100 on the form; 3b is 350 + 300.50 + 120.40 +
    // 99.50 + 10 = 880.40, so 880: one euro of rounding up, ten euro of the
    // customer without a VAT number.
    assert_eq!(
        (
            view.total.as_str(),
            view.return_3b.as_str(),
            view.difference.as_str()
        ),
        ("871", "880", "-9")
    );
    // The same 3b as the VAT return of the quarter.
    let id = next_return(&pool).await;
    let ret = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(ret.whole_euros.unwrap().grids["3b_omzet"], "880");

    // A month: January has the BE goods before the credit note.
    let IcpOutcome::View(january) = icp("2027-01-01", "2027-01-31").await else {
        panic!("January refused");
    };
    assert_eq!(january.period, IcpPeriod::Month);
    assert_eq!(january.deadline, d("2027-02-28"));
    assert_eq!(january.rows.len(), 1);
    assert_eq!(january.rows[0].goods, "400");
    assert_eq!(january.difference, "0");

    // Not a calendar period; two months without crossing the limit.
    assert_eq!(
        icp("2027-01-05", "2027-03-31").await,
        IcpOutcome::Refused(PERIOD_SHAPE)
    );
    assert_eq!(
        icp("2027-01-01", "2027-02-28").await,
        IcpOutcome::Refused(TWO_MONTHS)
    );

    // Over 50,000 euro of goods in April: Q2 and the four quarters after
    // it per month; the month itself is fine.
    let big = sales_draft(&pool, 6, 2, "2027-04-10", TAX_K, "60000.00").await;
    assert_eq!(
        finalize_sale(&pool, big).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    assert_eq!(
        icp("2027-04-01", "2027-06-30").await,
        IcpOutcome::Refused(QUARTER_NOT_ALLOWED)
    );
    assert_eq!(
        icp("2027-07-01", "2027-09-30").await,
        IcpOutcome::Refused(QUARTER_NOT_ALLOWED)
    );
    assert!(matches!(
        icp("2027-04-01", "2027-04-30").await,
        IcpOutcome::View(_)
    ));

    // The PDF, in Dutch.
    let printed = print_icp(
        &view,
        "Test BV",
        "NL123456789B01",
        crate::common::i18n::Lang::Nl,
    );
    let pdf = crate::common::i18n::scope(crate::common::i18n::Lang::Nl, async {
        crate::common::pdf::PdfGenerator::gen_pdf_temporary(
            &crate::common::pdf::PdfTemplates::IcpView,
            printed,
        )
    })
    .await
    .unwrap();
    let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
    for expected in [
        "Opgaaf intracommunautaire prestaties (ICP)",
        "Uiterlijk indienen op",
        "30/04/2027",
        "Goederen",
        "Diensten",
        "ABC-leveringen",
        "0987654321",
        "Geen btw-identificatienummer: niet op de opgaaf",
        "Rubriek 3b van de btw-aangifte",
        "Verschil",
        "871",
        "880",
    ] {
        assert!(text.contains(expected), "{expected} missing in\n{text}");
    }

    // Under the KOR for a whole period: no listing and no return (art.
    // 37a lid 1, art. 25a lid 1). A period in which it ends is filed.
    // (The turnover of this test is over the limit, so the switch would
    // refuse: the periods are written directly.)
    sqlx::query(
        "INSERT INTO small_business_periods (start_date, end_date)
         VALUES ('2027-10-01', '2027-11-15'), ('2028-01-01', NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        icp("2027-10-01", "2027-10-31").await,
        IcpOutcome::Refused(NO_ICP)
    );
    assert!(matches!(
        icp("2027-11-01", "2027-11-30").await,
        IcpOutcome::View(_)
    ));
    for _ in ["Q2", "Q3", "Q4"] {
        next_return(&pool).await;
    }
    let (start, end): (chrono::NaiveDate, chrono::NaiveDate) = sqlx::query_as(
        "SELECT period_start, period_end FROM vat_returns ORDER BY period_start DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (start.to_string(), end.to_string()),
        ("2027-10-01".into(), "2027-12-31".into())
    );
    assert_eq!(
        VatReturnsRepository::create(&pool, None, Uuid::parse_str(USER).unwrap())
            .await
            .unwrap(),
        CreateOutcome::SmallBusiness
    );
}

/// camt.053 for a Dutch company: a customer pays an invoice by its RF
/// reference and the line is matched at once; a payment of part of another
/// invoice with the RF typed in the text is suggested; the same file, or
/// the same statement under another number, is not read twice. Runs the
/// unfinished NL pack; needs a scratch database with all tenant migrations
/// and nothing else; it commits.
#[tokio::test]
#[ignore]
async fn camt053_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::countries::WITH_UNFINISHED
        .scope(true, nl_camt053(url))
        .await;
}

async fn nl_camt053(url: String) {
    use crate::tenant::bank_statements::camt053::{
        parse,
        tests::{CUSTOMER_IBAN, OWN_IBAN, payment, sample, statement, v02},
    };
    use crate::tenant::bank_statements::repository::{BankStatementsRepository, ImportOutcome};
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(NL_SEED).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
          ('00000000-0000-0000-0000-00000000a110', '1100', 'Bank', $1::uuid);
         ",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000d', 'BNK', 'Bank', 'financial',
                 '00000000-0000-0000-0000-00000000a110', $1, $2::uuid)",
    )
    .bind(OWN_IBAN)
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let reference = |id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT structured_reference FROM invoices WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let paid = sales_draft(&pool, 1, 1, "2027-02-15", TAX_21, "100.00").await;
    let part = sales_draft(&pool, 2, 1, "2027-02-16", TAX_21, "200.00").await;
    for id in [paid, part] {
        assert_eq!(
            finalize_sale(&pool, id).await.unwrap(),
            FinalizeOutcome::Finalized
        );
    }
    let paid_rf = reference(paid).await;
    let part_rf = reference(part).await;
    assert!(paid_rf.starts_with("RF"), "{paid_rf}");

    let file = sample(&paid_rf, "121.00");
    let outcome = BankStatementsRepository::import(
        &pool,
        "ing.xml".into(),
        parse(file.as_bytes()).unwrap(),
        sub,
    )
    .await
    .unwrap();
    let ImportOutcome::Imported(result) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(result.auto_matched, 1);
    assert_eq!(result.statements[0].display_number, "BNK/2027/041");
    let allocated: Vec<(String,)> =
        sqlx::query_as("SELECT amount::text FROM bank_allocations WHERE invoice_id = $1")
            .bind(paid)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(allocated, [("121.00".to_string(),)]);

    // Idempotent: the same file, and the same statement id with another
    // sequence number, are refused as read before.
    for again in [
        file.clone(),
        file.replace("<ElctrncSeqNb>41<", "<ElctrncSeqNb>99<"),
    ] {
        let outcome = BankStatementsRepository::import(
            &pool,
            "ing.xml".into(),
            parse(again.as_bytes()).unwrap(),
            sub,
        )
        .await
        .unwrap();
        assert_eq!(outcome, ImportOutcome::Duplicate("BNK/2027/041".into()));
    }

    // Part of the second invoice, its RF typed in groups of four in the
    // free text: suggested with the amount of the line, not matched.
    let grouped = part_rf
        .chars()
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let next = v02(&statement(
        "20270302000001",
        "42",
        "1100.00",
        &payment(
            "100.00",
            "CRDT",
            "Klant BV",
            CUSTOMER_IBAN,
            &format!("<Ustrd>Deelbetaling {grouped}</Ustrd>"),
        ),
    ))
    .replace("2027-03-01", "2027-03-02");
    let outcome = BankStatementsRepository::import(
        &pool,
        "ing2.xml".into(),
        parse(next.as_bytes()).unwrap(),
        sub,
    )
    .await
    .unwrap();
    let ImportOutcome::Imported(result) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(result.auto_matched, 0);
    let full = BankStatementsRepository::get_full(&pool, result.statements[0].id)
        .await
        .unwrap();
    let line = &full.lines[0];
    assert_eq!(
        line.line.structured_reference.as_deref(),
        Some(part_rf.as_str())
    );
    assert_eq!(
        line.suggestions
            .iter()
            .map(|s| (
                s.target_id,
                s.reason.clone(),
                s.amount.with_scale(2).to_string()
            ))
            .collect::<Vec<_>>(),
        [(
            part,
            "structured_reference_amount".to_string(),
            "100.00".to_string()
        )]
    );

    // Two statements of one day without a sequence number: each the next
    // number of the journal, and read again they are known by their id.
    let unnumbered = v02(&format!(
        "{}{}",
        statement(
            "S20270303A",
            "",
            "1010.00",
            &payment(
                "10.00",
                "CRDT",
                "Klant BV",
                CUSTOMER_IBAN,
                "<Ustrd>Een</Ustrd>"
            ),
        ),
        statement(
            "S20270303B",
            "",
            "1020.00",
            &payment(
                "20.00",
                "CRDT",
                "Klant BV",
                CUSTOMER_IBAN,
                "<Ustrd>Twee</Ustrd>"
            ),
        ),
    ))
    .replace("<ElctrncSeqNb></ElctrncSeqNb>", "")
    .replace("2027-03-01", "2027-03-03");
    let outcome = BankStatementsRepository::import(
        &pool,
        "rabo.xml".into(),
        parse(unnumbered.as_bytes()).unwrap(),
        sub,
    )
    .await
    .unwrap();
    let ImportOutcome::Imported(result) = outcome else {
        panic!("{outcome:?}");
    };
    let numbers: Vec<&str> = result
        .statements
        .iter()
        .map(|s| s.display_number.as_str())
        .collect();
    assert_eq!(numbers, ["BNK/2027/043", "BNK/2027/044"]);
    let outcome = BankStatementsRepository::import(
        &pool,
        "rabo.xml".into(),
        parse(unnumbered.as_bytes()).unwrap(),
        sub,
    )
    .await
    .unwrap();
    assert_eq!(outcome, ImportOutcome::Duplicate("BNK/2027/043".into()));
}

/// The XAF 4.0 audit file of the Dutch company: master data, the opening
/// balance from earlier software, sales with a credit note and a purchase
/// with their VAT, a period of the year, and the official XSD when
/// OBVIA_XAF_XSD is set. Runs the unfinished NL pack; needs a scratch
/// database with all tenant migrations and nothing else; it commits.
#[tokio::test]
#[ignore]
async fn xaf_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::countries::WITH_UNFINISHED
        .scope(true, nl_xaf(url))
        .await;
}

async fn nl_xaf(url: String) {
    use crate::tenant::audit_file::repository::{AuditFileRepository, XafOutcome, XafRequest};
    use crate::tenant::audit_file::xaf::{AuditFile, validates_against_the_xsd, write};
    use bigdecimal::{BigDecimal, Zero};
    use chrono::NaiveDate;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(NL_SEED).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        "UPDATE users SET first_name = 'Test', last_name = 'Boekhouder';
         UPDATE owner_profile SET registration_number = '12345678';
         UPDATE address SET building = 'A';
         INSERT INTO accounting_accounts (id, code, name, reference_code, created_by_id) VALUES
          ('00000000-0000-0000-0000-00000000a050', '0500', 'Geplaatst kapitaal', 'BEivGokGea',
           '00000000-0000-0000-0000-000000000001');
         UPDATE accounting_accounts SET reference_code = CASE code
             WHEN '1300' THEN 'BVorDebHad' WHEN '1500' THEN 'BSchBepBla'
             WHEN '1540' THEN 'BSchBepBoo' WHEN '1550' THEN 'BSchBepBaf'
             WHEN '1600' THEN 'BSchCreHac' END
          WHERE code IN ('1300', '1500', '1540', '1550', '1600');
         INSERT INTO accounting_entries (id, fiscal_year_id, journal_id, entry_date, description,
             status, kind, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-0000000f2027',
             '00000000-0000-0000-0000-00000000000c', '2027-01-01', 'Beginbalans', 'draft',
             'opening_balance', '00000000-0000-0000-0000-000000000001');
         INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit, customer_id)
         VALUES ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a130',
                 50, 0, '00000000-0000-0000-0000-0000000c0001'),
                ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a050',
                 0, 50, NULL);
         UPDATE accounting_entries SET status = 'posted', posted_at = now(),
             posted_by_id = created_by_id, number = 1
          WHERE id = '00000000-0000-0000-0000-0000000e0001';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let sale = sales_draft(&pool, 1, 1, "2027-02-15", TAX_21, "100.00").await;
    assert_eq!(
        finalize_sale(&pool, sale).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let credit = credit_draft(&pool, false, 1, sale, "2027-02-20", "20.00").await;
    assert_eq!(
        finalize_sale(&pool, credit).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let purchase = purchase_draft(
        &pool,
        1,
        3,
        "2027-03-10",
        false,
        "00000000-0000-0000-0000-00000000a400",
        "200.00",
    )
    .await;
    finalize_purchase(&pool, purchase).await;
    let april = sales_draft(&pool, 2, 2, "2027-04-05", TAX_21, "50.00").await;
    assert_eq!(
        finalize_sale(&pool, april).await.unwrap(),
        FinalizeOutcome::Finalized
    );

    let year = Uuid::parse_str("00000000-0000-0000-0000-0000000f2027").unwrap();
    let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
    let request = |from: Option<&str>, to: Option<&str>| XafRequest {
        fiscal_year_id: year,
        from: from.map(day),
        to: to.map(day),
        country: "NL".into(),
        currency: "EUR".into(),
        rgs_version: Some("3.9".into()),
        software_version: "test".into(),
        created: day("2028-01-15"),
    };
    let export = |from: Option<&'static str>, to: Option<&'static str>| {
        let pool = pool.clone();
        let request = request(from, to);
        async move {
            match AuditFileRepository::audit_file(&pool, request)
                .await
                .unwrap()
            {
                XafOutcome::File(file) => *file,
                other => panic!("{other:?}"),
            }
        }
    };
    let n = |text: &str| text.parse::<BigDecimal>().unwrap();
    // The consistency rules [0004] to [0010] of the explanation.
    let balanced = |file: &AuditFile| {
        let opening = file
            .opening
            .iter()
            .fold(BigDecimal::zero(), |sum, (_, a)| sum + a);
        assert!(opening.is_zero(), "opening balance {opening}");
        for journal in &file.journals {
            for t in &journal.transactions {
                let sum = t
                    .lines
                    .iter()
                    .fold(BigDecimal::zero(), |s, l| s + &l.amount);
                assert!(sum.is_zero(), "{} {} is off by {sum}", journal.id, t.nr);
            }
        }
    };
    let amounts = |file: &AuditFile, journal: &str| -> Vec<Vec<String>> {
        file.journals
            .iter()
            .find(|j| j.id == journal)
            .unwrap()
            .transactions
            .iter()
            .map(|t| {
                t.lines
                    .iter()
                    .map(|l| {
                        let vat: Vec<String> = l
                            .vat
                            .iter()
                            .map(|v| format!(" {} {}", v.id, v.amount.with_scale(2)))
                            .collect();
                        format!(
                            "{} {} {}{}{}",
                            l.account,
                            l.amount.with_scale(2),
                            l.doc_ref,
                            l.invoice
                                .as_deref()
                                .map(|i| format!(" inv {i}"))
                                .unwrap_or_default(),
                            vat.concat()
                        )
                    })
                    .collect()
            })
            .collect()
    };

    let file = export(None, None).await;
    balanced(&file);
    assert_eq!(file.fiscal_year, "2027");
    assert_eq!(file.company.name, "Test BV");
    assert_eq!(file.company.tax_country, "NL");
    assert_eq!(file.company.commerce_nr.as_deref(), Some("12345678"));
    assert_eq!(
        file.company
            .address
            .as_ref()
            .unwrap()
            .number_extension
            .as_deref(),
        Some("A")
    );
    assert_eq!(
        file.opening,
        [
            ("0500".to_string(), n("-50.00")),
            ("1300".to_string(), n("50.00"))
        ]
    );
    let ledger: Vec<(&str, bool, Option<&str>)> = file
        .accounts
        .iter()
        .map(|a| (a.id.as_str(), a.balance, a.rgs.as_deref()))
        .collect();
    assert!(ledger.contains(&("0500", true, Some("BEivGokGea"))));
    assert!(ledger.contains(&("1300", true, Some("BVorDebHad"))));
    assert!(ledger.contains(&("4000", false, None)));
    assert!(ledger.contains(&("8000", false, None)));
    let codes: Vec<(&str, Option<&str>, Option<&str>)> = file
        .vat_codes
        .iter()
        .map(|v| (v.id.as_str(), v.to_pay.as_deref(), v.to_claim.as_deref()))
        .collect();
    assert!(codes.contains(&("S21", Some("1500"), Some("1540"))));
    assert!(codes.contains(&("S9", Some("1500"), Some("1540"))));
    let klant = file.parties.iter().find(|p| p.name == "Klant NL").unwrap();
    assert_eq!((klant.kind, klant.opening.clone()), ("C", n("50.00")));
    assert_eq!(klant.closing, n("146.80"));
    let supplier = file
        .parties
        .iter()
        .find(|p| p.name == "Leverancier NL")
        .unwrap();
    assert_eq!(
        (supplier.kind, supplier.closing.clone()),
        ("S", n("-242.00"))
    );
    assert_eq!(file.parties.len(), 4);
    assert_eq!(
        amounts(&file, "VK"),
        [
            vec![
                "1300 121.00 2027/00001 inv 2027/00001 S21 -21.00",
                "8000 -100.00 2027/00001",
                "1500 -21.00 2027/00001",
            ],
            vec![
                "1300 -24.20 2027/00002 inv 2027/00002 S21 4.20",
                "8000 20.00 2027/00002",
                "1500 4.20 2027/00002",
            ],
            vec![
                "1300 60.50 2027/00003 inv 2027/00003 S21 -10.50",
                "8000 -50.00 2027/00003",
                "1500 -10.50 2027/00003",
            ],
        ]
    );
    assert_eq!(
        amounts(&file, "IK"),
        [vec![
            "4000 200.00 IK/2027/00001",
            "1540 42.00 IK/2027/00001",
            "1600 -242.00 IK/2027/00001 inv F1 S21 42.00",
        ]]
    );
    let vk = file.journals.iter().find(|j| j.id == "VK").unwrap();
    assert_eq!(vk.kind, Some("S"));
    assert_eq!(vk.transactions[0].period, 2);
    assert_eq!(vk.transactions[0].user.as_deref(), Some("Test Boekhouder"));
    // The opening balance is not a transaction.
    let mem = file.journals.iter().find(|j| j.id == "MEM").unwrap();
    assert!(mem.transactions.is_empty());
    let xml = write(&file);
    if let Some(valid) = validates_against_the_xsd("nl-2027.xaf", &xml) {
        assert!(valid, "the audit file of 2027 does not validate");
    }

    // The second quarter: the first quarter in the opening balance.
    let q2 = export(Some("2027-04-01"), Some("2027-06-30")).await;
    balanced(&q2);
    assert_eq!(q2.start, day("2027-01-01"));
    assert_eq!(q2.periods.len(), 12);
    assert_eq!(amounts(&q2, "VK").len(), 1);
    assert!(amounts(&q2, "IK").is_empty());
    let opening = |code: &str| {
        q2.opening
            .iter()
            .find(|(c, _)| c == code)
            .map(|(_, a)| a.clone())
    };
    assert_eq!(opening("1300"), Some(n("146.80")));
    assert_eq!(opening("1600"), Some(n("-242.00")));
    let klant = q2.parties.iter().find(|p| p.name == "Klant NL").unwrap();
    assert_eq!(
        (klant.opening.clone(), klant.closing.clone()),
        (n("146.80"), n("146.80"))
    );
    if let Some(valid) = validates_against_the_xsd("nl-2027-q2.xaf", &write(&q2)) {
        assert!(
            valid,
            "the audit file of the second quarter does not validate"
        );
    }

    assert_eq!(
        AuditFileRepository::audit_file(&pool, request(Some("2026-12-01"), None))
            .await
            .unwrap(),
        XafOutcome::PeriodOutside
    );
    let mut unknown = request(None, None);
    unknown.fiscal_year_id = Uuid::now_v7();
    assert_eq!(
        AuditFileRepository::audit_file(&pool, unknown)
            .await
            .unwrap(),
        XafOutcome::YearNotFound
    );

    // The next year, 2027 not closed: its result accounts start at zero,
    // their 2027 total (a loss of 70) opens on the result line in equity.
    sqlx::query(
        "INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000f2028', '2028', '2028-01-01', '2028-12-31',
                 $1::uuid)",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    let mut next = request(None, None);
    next.fiscal_year_id = Uuid::parse_str("00000000-0000-0000-0000-0000000f2028").unwrap();
    assert_eq!(
        AuditFileRepository::audit_file(&pool, next.clone())
            .await
            .unwrap(),
        XafOutcome::NoResultAccount
    );
    sqlx::query(
        "INSERT INTO accounting_accounts (id, code, name, reference_code, created_by_id) VALUES
          ('00000000-0000-0000-0000-00000000a055', '0550', 'Onverdeelde winst', 'BEivOreOvw',
           $1::uuid)",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    let XafOutcome::File(file) = AuditFileRepository::audit_file(&pool, next).await.unwrap() else {
        panic!("no file for 2028");
    };
    balanced(&file);
    let opening: Vec<(&str, String)> = file
        .opening
        .iter()
        .map(|(code, amount)| (code.as_str(), amount.with_scale(2).to_string()))
        .collect();
    assert_eq!(
        opening,
        [
            ("0500", "-50.00".to_string()),
            ("0550", "70.00".to_string()),
            ("1300", "207.30".to_string()),
            ("1500", "-27.30".to_string()),
            ("1540", "42.00".to_string()),
            ("1600", "-242.00".to_string()),
        ]
    );
}

/// The balance sheet for the KvK filing of the Dutch company: two fiscal
/// years, the second with last year's figures, the micro and the small
/// layout, the check, the size class and the PDF. Runs the unfinished NL
/// pack; needs a scratch database with all tenant migrations and nothing
/// else; it commits.
#[tokio::test]
#[ignore]
async fn kvk_filing_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::countries::WITH_UNFINISHED
        .scope(true, nl_kvk_filing(url))
        .await;
}

async fn nl_kvk_filing(url: String) {
    use crate::common::i18n::Lang;
    use crate::tenant::kvk_filing::layout::{ClassReason, SizeClass};
    use crate::tenant::kvk_filing::repository::KvkFilingRepository;
    use crate::tenant::kvk_filing::service::view_of;
    use crate::tenant::kvk_filing::view::{Choices, KvkFilingView};
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(NL_SEED).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        "UPDATE owner_profile SET registration_number = '12345678';
         INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
          ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31',
           '00000000-0000-0000-0000-000000000001');
         INSERT INTO accounting_accounts (id, code, name, reference_code, created_by_id) VALUES
          ('00000000-0000-0000-0000-00000000a050', '0500', 'Geplaatst kapitaal', 'BEivGokGea',
           '00000000-0000-0000-0000-000000000001'),
          ('00000000-0000-0000-0000-00000000a101', '1010', 'Bank', 'BLimBanRba',
           '00000000-0000-0000-0000-000000000001');
         UPDATE accounting_accounts SET reference_code = CASE code
             WHEN '1300' THEN 'BVorDebHad' WHEN '1500' THEN 'BSchBepBla'
             WHEN '1540' THEN 'BSchBepBoo' WHEN '1550' THEN 'BSchBepBaf'
             WHEN '1600' THEN 'BSchCreHac' WHEN '8000' THEN 'WOmzNohOlh' END
          WHERE code IN ('1300', '1500', '1540', '1550', '1600', '8000');
         INSERT INTO accounting_entries (id, fiscal_year_id, journal_id, entry_date, description,
             status, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-0000000f2026',
             '00000000-0000-0000-0000-00000000000c', '2026-01-02', 'Storting kapitaal', 'draft',
             '00000000-0000-0000-0000-000000000001');
         INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
         VALUES ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a101',
                 18000, 0),
                ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a050',
                 0, 18000);
         UPDATE accounting_entries SET status = 'posted', posted_at = now(),
             posted_by_id = created_by_id, number = 1
          WHERE id = '00000000-0000-0000-0000-0000000e0001';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let sale_2026 = sales_draft(&pool, 1, 1, "2026-06-01", TAX_21, "100.00").await;
    let sale_2027 = sales_draft(&pool, 2, 1, "2027-02-15", TAX_21, "1000.00").await;
    for id in [sale_2026, sale_2027] {
        assert_eq!(
            finalize_sale(&pool, id).await.unwrap(),
            FinalizeOutcome::Finalized
        );
    }
    let purchase = purchase_draft(
        &pool,
        1,
        3,
        "2027-03-10",
        false,
        "00000000-0000-0000-0000-00000000a400",
        "200.00",
    )
    .await;
    finalize_purchase(&pool, purchase).await;

    let view = |year: &'static str, model: Option<&'static str>, employees: Option<u32>| {
        let pool = pool.clone();
        async move {
            let id = Uuid::parse_str(year).unwrap();
            let books = KvkFilingRepository::books(&pool, id)
                .await
                .unwrap()
                .unwrap();
            let choices = Choices {
                model: model.map(str::to_string),
                employees,
                previous_employees: employees,
            };
            view_of(&books, &choices, Lang::Nl).unwrap()
        }
    };
    let lines = |v: &KvkFilingView| -> Vec<String> {
        v.lines
            .iter()
            .map(|l| {
                format!(
                    "{} {} {}",
                    l.id,
                    l.current.as_deref().unwrap_or("-"),
                    l.previous.as_deref().unwrap_or("-")
                )
            })
            .collect()
    };
    const Y2026: &str = "00000000-0000-0000-0000-0000000f2026";
    const Y2027: &str = "00000000-0000-0000-0000-0000000f2027";

    // 2027, micro: last year's figures next to this year's; the result of
    // both years (not appropriated) in the equity; the input VAT (an RGS
    // debt code) lowers the debts.
    let v = view(Y2027, None, None).await;
    assert_eq!(v.model, "micro");
    assert_eq!(
        lines(&v),
        [
            "VLA 19331.00 18121.00",
            "TA 19331.00 18121.00",
            "EV 18900.00 18100.00",
            "S1 431.00 21.00",
            "S 431.00 21.00",
            "TP 19331.00 18121.00",
        ]
    );
    assert_eq!(v.lines[0].label, "Vlottende activa");
    assert!(v.balanced && v.previous_balanced == Some(true));
    assert!(v.unmapped.is_empty());
    assert_eq!(v.company, "Test BV");
    assert_eq!(v.kvk_number.as_deref(), Some("12345678"));
    // Micro on both balance dates, decided by assets and turnover without
    // the number of employees.
    assert_eq!(v.size.class, Some(SizeClass::Micro));
    assert_eq!(v.size.reason, ClassReason::TwoYears);
    assert!(!v.size.confirm);
    assert_eq!(v.size.years[0].turnover.as_deref(), Some("1000.00"));
    assert_eq!(v.size.years[1].turnover.as_deref(), Some("100.00"));
    assert_eq!(v.size.years[0].micro_limits.assets.to_string(), "450000");
    assert!(v.source.law.contains("model C"));
    assert_eq!(v.size.sources.len(), 2);

    // The small layout (model C) on request: items without an amount in
    // both years are left out (Besluit modellen jaarrekening art. 4 lid 3).
    let v = view(Y2027, Some("small"), Some(1)).await;
    assert_eq!(
        lines(&v),
        [
            "A - -",
            "A.IV 0.00 0.00",
            "B - -",
            "B.II 1331.00 121.00",
            "B.IV 18000.00 18000.00",
            "B.V 19331.00 18121.00",
            "C 431.00 21.00",
            "D 18900.00 18100.00",
            "E 18900.00 18100.00",
            "H - -",
            "H.I 18000.00 18000.00",
            "H.VI 900.00 100.00",
            "H.T 18900.00 18100.00",
        ]
    );
    assert!(v.balanced);

    // 2026, the first fiscal year: no previous column; art. 398 lid 1.
    let v = view(Y2026, None, None).await;
    assert!(v.previous_date.is_none());
    assert_eq!(v.size.reason, ClassReason::FirstYear);
    assert!(v.lines.iter().all(|l| l.previous.is_none()));
    assert_eq!(
        v.lines
            .iter()
            .find(|l| l.id == "TA")
            .unwrap()
            .current
            .as_deref(),
        Some("18121.00")
    );

    // The PDF the user types over, in the language of the request.
    let pdf = crate::common::i18n::scope(Lang::Nl, async {
        let document = crate::tenant::kvk_filing::print::print(
            &view(Y2027, Some("small"), Some(1)).await,
            Lang::Nl,
        );
        assert_eq!(
            document.title,
            "Verkorte balans (kleine onderneming, model C)"
        );
        assert_eq!(document.class, "Micro");
        crate::common::pdf::PdfGenerator::gen_pdf_temporary(
            &crate::common::pdf::PdfTemplates::KvkFilingView,
            document,
        )
        .unwrap()
    })
    .await;
    assert!(pdf.starts_with(b"%PDF"));
}
