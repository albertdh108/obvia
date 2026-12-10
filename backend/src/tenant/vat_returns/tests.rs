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
 ('00000000-0000-0000-0000-00000000a440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a411', '411000', 'Terug te vorderen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a412', '4112', 'Rekening-courant btw (vordering)', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a452', '4512', 'Rekening-courant btw (schuld)', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a604', '604000', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a612', '612000', 'Diensten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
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
 ('00000000-0000-0000-0000-0000000c0001', 'Klant BE', 'active', 'company', 'BE0987654321', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0002', 'Client FR', 'active', 'company', 'FR12345678901', true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0003', 'Leverancier BE', 'active', 'company', 'BE0111222333', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0004', 'Lieferant DE', 'active', 'company', 'DE123456789', false, true, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, supply_kind, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000c0', 0, 'Intracommunautaire levering', 'BE', 'K', 'goods', '00000000-0000-0000-0000-000000000001');
"#;

async fn sales_draft(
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

async fn version(pool: &PgPool, table: &str, id: Uuid) -> DateTime<Utc> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT updated_at FROM {table} WHERE id = $1"
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn finalize_sale(pool: &PgPool, id: Uuid) -> Result<FinalizeOutcome, RepositoryError> {
    let at = version(pool, "invoices", id).await;
    InvoicesRepository::finalize(pool, id, at, Uuid::parse_str(USER).unwrap()).await
}

async fn finalize_purchase(pool: &PgPool, id: Uuid) {
    let at = version(pool, "purchase_invoices", id).await;
    let outcome =
        PurchaseInvoicesRepository::finalize(pool, id, at, Uuid::parse_str(USER).unwrap())
            .await
            .unwrap();
    assert_eq!(format!("{outcome:?}"), "Finalized");
}

const TAX_21: &str = "00000000-0000-0000-0000-000000000021";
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

    let intra = sales_draft(&pool, 2, 2, "2027-02-10", TAX_K, "500.00").await;
    assert_eq!(
        finalize_sale(&pool, intra).await.unwrap(),
        FinalizeOutcome::Finalized
    );
    let goods = purchase_draft(&pool, 1, 3, "2027-02-20", false, ACC_604, "200.00").await;
    finalize_purchase(&pool, goods).await;
    let services = purchase_draft(&pool, 2, 4, "2027-03-05", true, ACC_612, "100.00").await;
    finalize_purchase(&pool, services).await;

    let CreateOutcome::Created(id) = VatReturnsRepository::create(&pool, None, sub)
        .await
        .unwrap()
    else {
        panic!("not created");
    };
    let view = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(view.period_start.to_string(), "2027-01-01");
    assert_eq!(view.period_end.to_string(), "2027-03-31");
    let expected: Vec<(&str, &str)> = vec![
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
        ("BE0987654321", "1000.00", "210.00")
    );
    let XmlOutcome::File(file) = VatReturnsRepository::xml(&pool, id).await.unwrap() else {
        panic!("no xml");
    };
    assert_eq!(file.file_name, "btw-aangifte-2027-Q1.xml");
    assert!(
        file.content
            .contains("<Amount GridNumber=\"71\">168.00</Amount>")
    );

    let at = VatReturnsRepository::get(&pool, id)
        .await
        .unwrap()
        .updated_at;
    assert_eq!(
        VatReturnsRepository::close(&pool, id, at, sub)
            .await
            .unwrap(),
        CloseOutcome::Closed
    );
    let closed = VatReturnsRepository::get(&pool, id).await.unwrap();
    assert_eq!(closed.status, "closed");
    assert_eq!(closed.grids, view.grids);
    let entry = closed.settlement_entry_id.expect("settlement entry");
    assert_eq!(
        closed.settlement_entry_display_number.as_deref(),
        Some("DIV/2027/00001")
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
            ("451000".into(), "231.00".into(), "0.00".into()),
            ("4512".into(), "0.00".into(), "168.00".into()),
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

    // The next period follows; a closed return cannot be deleted.
    let CreateOutcome::Created(next) = VatReturnsRepository::create(&pool, None, sub)
        .await
        .unwrap()
    else {
        panic!("not created");
    };
    let next_view = VatReturnsRepository::get(&pool, next).await.unwrap();
    assert_eq!(next_view.period_start.to_string(), "2027-04-01");
    assert_eq!(next_view.grids.get("71").map(String::as_str), Some("0.00"));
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
}
