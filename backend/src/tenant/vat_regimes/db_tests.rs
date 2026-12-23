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

//! The special VAT regimes on a real database: an import from the United
//! Kingdom with its customs declaration (VAT paid to customs, and deferred
//! with the licence ET 14.000), the co-contractor regime and the margin
//! scheme, each through posting to the grids of the VAT return. Needs a
//! scratch database with all tenant migrations and nothing else (run by
//! `backend/testing/db_tests.sh`).

use crate::common::error::RepositoryError;
use crate::tenant::invoices::repository::{FinalizeOutcome, InvoicesRepository};
use crate::tenant::journal_entries::repository::{
    JournalEntriesRepository, REVERSE_DOCUMENT_ENTRY,
};
use crate::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use crate::tenant::vat_regimes::imports::dto::ImportDeclarationInput;
use crate::tenant::vat_regimes::imports::repository::{
    ImportDeclarationsRepository, ImportFinalizeOutcome,
};
use crate::tenant::vat_returns::repository::{CreateOutcome, VatReturnsRepository};
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use std::str::FromStr;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";

const SEED: &str = r#"
INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000ad002', 'GB', 'B1 1AA', 'Birmingham', 'High Street', '2', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a400', '400000', 'Klanten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a411', '411000', 'Terug te vorderen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a604', '604000', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a221', '221000', 'Gebouwen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'VER', 'Verkopen', 'sale', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000000b', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 sales_journal_id = '00000000-0000-0000-0000-00000000000a',
 purchase_journal_id = '00000000-0000-0000-0000-00000000000b',
 receivable_account_id = '00000000-0000-0000-0000-00000000a400',
 revenue_account_id = '00000000-0000-0000-0000-00000000a700',
 vat_account_id = '00000000-0000-0000-0000-00000000a451',
 payable_account_id = '00000000-0000-0000-0000-00000000a440',
 deductible_vat_account_id = '00000000-0000-0000-0000-00000000a411';
INSERT INTO customers (id, name, status, customer_type, vat_number, billing_address, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Parts Ltd', 'active', 'company', 'GB123456789', '00000000-0000-0000-0000-0000000ad002', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0002', 'Expediteur BV', 'active', 'company', 'BE0111222376', NULL, false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0003', 'Aannemer BV', 'active', 'company', 'BE0222333403', NULL, true, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0004', 'Klant BV', 'active', 'company', 'BE0987654394', NULL, true, false, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000000', 0, 'Btw 0%', 'BE', 'Z', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, is_rate_applicable, description, country_code, tax_category, supply_kind, legal_text, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000000ae', NULL, false, 'Medecontractant', 'BE', 'AE', 'immovable_works', 'Verlegging van heffing', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000000ee', NULL, false, 'Winstmarge', 'BE', 'E', 'margin', 'Bijzondere regeling', '00000000-0000-0000-0000-000000000001');
"#;

const UK_SUPPLIER: u128 = 0xc0000 + 1;
const FORWARDER: u128 = 0xc0000 + 2;
const CONTRACTOR: u128 = 0xc0000 + 3;
const CUSTOMER: u128 = 0xc0000 + 4;
const TAX_21: u128 = 0x21;
const TAX_0: u128 = 0x0;
const TAX_AE: u128 = 0xae;
const TAX_MARGIN: u128 = 0xee;
const ACC_604: u128 = 0xa604;
const ACC_221: u128 = 0xa221;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn sub() -> Uuid {
    Uuid::parse_str(USER).unwrap()
}

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap()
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

#[allow(clippy::too_many_arguments)]
async fn purchase(
    pool: &PgPool,
    n: u128,
    supplier: u128,
    date: &str,
    reverse_charge: bool,
    tax: u128,
    rate: Option<&str>,
    account: u128,
    net: &str,
) -> Uuid {
    let invoice = id(0xe000 + n);
    sqlx::query(
        "INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date,
             due_date, reverse_charge, created_by_id)
         VALUES ($1, 'invoice', $2, $3, $4::date, $4::date + 30, $5, $6::uuid)",
    )
    .bind(invoice)
    .bind(id(supplier))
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
         VALUES ($1, 1, 'Line', 1, $2::numeric, $3, $4::numeric, $5, $2::numeric)",
    )
    .bind(invoice)
    .bind(net)
    .bind(id(tax))
    .bind(rate)
    .bind(id(account))
    .execute(pool)
    .await
    .unwrap();
    let at = version(pool, "purchase_invoices", invoice).await;
    assert_eq!(
        PurchaseInvoicesRepository::finalize(pool, invoice, at, sub())
            .await
            .unwrap(),
        FinalizeOutcome::Finalized
    );
    invoice
}

async fn sale(
    pool: &PgPool,
    n: u128,
    tax: u128,
    net: &str,
    purchase_price: Option<&str>,
) -> (Uuid, Result<FinalizeOutcome, RepositoryError>) {
    let invoice = id(0xd000 + n);
    sqlx::query(
        "INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, created_by_id)
         VALUES ($1, 'invoice', $2, '2027-02-10', '2027-03-12', 'nl', $3::uuid)",
    )
    .bind(invoice)
    .bind(id(CUSTOMER))
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id,
             net, vat_rate, purchase_price)
         SELECT $1, 1, 'Line', 1, $3::numeric, t.id, $3::numeric,
             CASE WHEN t.is_rate_applicable THEN t.rate END, $4::numeric
         FROM taxes t WHERE t.id = $2",
    )
    .bind(invoice)
    .bind(id(tax))
    .bind(net)
    .bind(purchase_price)
    .execute(pool)
    .await
    .unwrap();
    let at = version(pool, "invoices", invoice).await;
    (
        invoice,
        InvoicesRepository::finalize(pool, invoice, at, sub()).await,
    )
}

/// Grid code to amount of the entry of a document.
async fn entry_grids(pool: &PgPool, table: &str, document: Uuid) -> Vec<(String, String)> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT g.grid::TEXT, g.amount::TEXT FROM {table} x
         JOIN accounting_entry_lines l ON l.entry_id = x.journal_entry_id
         JOIN accounting_line_vat_grids g ON g.line_id = l.id
         WHERE x.id = $1 ORDER BY g.grid"
    )))
    .bind(document)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Account code, debit, credit and contact of the entry of a document.
async fn entry_lines(
    pool: &PgPool,
    table: &str,
    document: Uuid,
) -> Vec<(String, String, String, Option<Uuid>)> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.code::TEXT, l.debit::TEXT, l.credit::TEXT, l.customer_id FROM {table} x
         JOIN accounting_entry_lines l ON l.entry_id = x.journal_entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE x.id = $1 ORDER BY a.code"
    )))
    .bind(document)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn declaration(
    number: &str,
    paid_to: Option<u128>,
    deferred: Option<bool>,
    invoices: &[Uuid],
) -> ImportDeclarationInput {
    ImportDeclarationInput {
        document_number: number.into(),
        declaration_date: "2027-02-05".into(),
        supplier_id: id(UK_SUPPLIER).to_string(),
        paid_to_id: paid_to.map(|p| id(p).to_string()).unwrap_or_default(),
        deferred,
        customs_value: "1000.00".into(),
        duties: "27.00".into(),
        other_costs: "183.00".into(),
        vat_amount: "254.10".into(),
        purchase_invoice_ids: invoices.iter().map(Uuid::to_string).collect(),
        ..Default::default()
    }
}

async fn finalize_declaration(pool: &PgPool, declaration: Uuid) -> ImportFinalizeOutcome {
    let at = version(pool, "import_declarations", declaration).await;
    ImportDeclarationsRepository::finalize(pool, declaration, at, sub())
        .await
        .unwrap()
}

#[tokio::test]
#[ignore]
async fn vat_regimes_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();

    // --- Import from the United Kingdom, VAT paid to customs by the
    // forwarder: the goods in 81 from the supplier's invoice (no VAT on
    // it), the import VAT deductible in 59 from the declaration, owed to
    // the forwarder.
    let uk = purchase(
        &pool,
        1,
        UK_SUPPLIER,
        "2027-02-03",
        false,
        TAX_0,
        Some("0"),
        ACC_604,
        "1000.00",
    )
    .await;
    assert_eq!(
        entry_grids(&pool, "purchase_invoices", uk).await,
        pairs(&[("81", "1000.00")])
    );
    let draft = declaration("26BEH1000000000001", Some(FORWARDER), None, &[uk])
        .parse()
        .unwrap();
    assert_eq!(draft.vat_base, d("1210.00"));
    let deferred_default = ImportDeclarationsRepository::deferral_default(&pool)
        .await
        .unwrap();
    assert!(!deferred_default);
    let paid = ImportDeclarationsRepository::insert_draft(&pool, &draft, false, sub())
        .await
        .unwrap();
    let view = ImportDeclarationsRepository::get(&pool, paid)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.purchase_invoices.as_array().unwrap().len(), 1);
    assert_eq!(view.purchase_invoices[0]["id"], uk.to_string());
    assert_eq!(
        finalize_declaration(&pool, paid).await,
        ImportFinalizeOutcome::Finalized
    );
    assert_eq!(
        entry_grids(&pool, "import_declarations", paid).await,
        pairs(&[("59", "254.10")])
    );
    assert_eq!(
        entry_lines(&pool, "import_declarations", paid).await,
        vec![
            ("411000".into(), "254.10".into(), "0.00".into(), None),
            (
                "440000".into(),
                "0.00".into(),
                "254.10".into(),
                Some(id(FORWARDER))
            ),
        ]
    );
    // Final: never changed, its entry not reversed.
    assert!(
        sqlx::query("UPDATE import_declarations SET notes = 'x' WHERE id = $1")
            .bind(paid)
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query(
            "DELETE FROM import_declaration_purchase_invoices WHERE import_declaration_id = $1"
        )
        .bind(paid)
        .execute(&pool)
        .await
        .is_err()
    );
    let entry: Uuid =
        sqlx::query_scalar("SELECT journal_entry_id FROM import_declarations WHERE id = $1")
            .bind(paid)
            .fetch_one(&pool)
            .await
            .unwrap();
    match JournalEntriesRepository::reverse(
        &pool,
        entry,
        "2027-02-28".parse().unwrap(),
        id(0xf2027),
        "Storno".into(),
        sub(),
    )
    .await
    {
        Err(RepositoryError::VatRule(message)) => assert_eq!(message, REVERSE_DOCUMENT_ENTRY),
        other => panic!("not refused: {other:?}"),
    }

    // Paid to customs without saying by whom: refused.
    let orphan = ImportDeclarationsRepository::insert_draft(
        &pool,
        &declaration("26BEH1000000000002", None, None, &[])
            .parse()
            .unwrap(),
        false,
        sub(),
    )
    .await
    .unwrap();
    assert_eq!(
        finalize_declaration(&pool, orphan).await,
        ImportFinalizeOutcome::PaidToMissing
    );
    ImportDeclarationsRepository::delete_draft(&pool, orphan)
        .await
        .unwrap();

    // --- Licence ET 14.000: the setting makes new declarations deferred;
    // base in 87, VAT due in 57, deductible in 59; 411 against 451.
    sqlx::query("UPDATE invoicing_settings SET import_vat_deferral = true")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        ImportDeclarationsRepository::deferral_default(&pool)
            .await
            .unwrap()
    );
    let uk2 = purchase(
        &pool,
        2,
        UK_SUPPLIER,
        "2027-02-04",
        false,
        TAX_0,
        Some("0"),
        ACC_604,
        "500.00",
    )
    .await;
    let deferred = ImportDeclarationsRepository::insert_draft(
        &pool,
        &declaration("26BEH1000000000003", None, Some(true), &[uk2])
            .parse()
            .unwrap(),
        true,
        sub(),
    )
    .await
    .unwrap();
    assert_eq!(
        finalize_declaration(&pool, deferred).await,
        ImportFinalizeOutcome::Finalized
    );
    assert_eq!(
        entry_grids(&pool, "import_declarations", deferred).await,
        pairs(&[("57", "254.10"), ("59", "254.10"), ("87", "1210.00")])
    );
    assert_eq!(
        entry_lines(&pool, "import_declarations", deferred).await,
        vec![
            ("411000".into(), "254.10".into(), "0.00".into(), None),
            ("451000".into(), "0.00".into(), "254.10".into(), None),
        ]
    );
    let linked = ImportDeclarationsRepository::list(&pool, Some(uk2))
        .await
        .unwrap();
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].id, deferred);

    // --- Co-contractor: works on a building by a Belgian contractor,
    // reverse charge (87, 56, 59 and 83); a sale under AE to a Belgian
    // customer in 45.
    let works = purchase(
        &pool,
        3,
        CONTRACTOR,
        "2027-02-06",
        true,
        TAX_21,
        Some("21"),
        ACC_221,
        "10000.00",
    )
    .await;
    assert_eq!(
        entry_grids(&pool, "purchase_invoices", works).await,
        pairs(&[
            ("56", "2100.00"),
            ("59", "2100.00"),
            ("83", "10000.00"),
            ("87", "10000.00")
        ])
    );
    let (ae_sale, outcome) = sale(&pool, 1, TAX_AE, "800.00", None).await;
    assert_eq!(outcome.unwrap(), FinalizeOutcome::Finalized);
    assert_eq!(
        entry_grids(&pool, "invoices", ae_sale).await,
        pairs(&[("45", "800.00")])
    );

    // --- Margin scheme: sold for 1 500, bought for 1 000: 00 = 1 000,
    // 03 = 413.22, 54 = 86.78; the invoice has no VAT, the VAT on the
    // margin moves from revenue to 451.
    let (_, outcome) = sale(&pool, 2, TAX_MARGIN, "1500.00", None).await;
    assert_eq!(
        outcome.unwrap(),
        FinalizeOutcome::MarginWithoutPurchasePrice
    );
    let (margin_sale, outcome) = sale(&pool, 3, TAX_MARGIN, "1500.00", Some("1000.00")).await;
    assert_eq!(outcome.unwrap(), FinalizeOutcome::Finalized);
    assert_eq!(
        entry_grids(&pool, "invoices", margin_sale).await,
        pairs(&[("00", "1000.00"), ("03", "413.22"), ("54", "86.78")])
    );
    assert_eq!(
        entry_lines(&pool, "invoices", margin_sale).await,
        vec![
            (
                "400000".into(),
                "1500.00".into(),
                "0.00".into(),
                Some(id(CUSTOMER))
            ),
            ("451000".into(), "0.00".into(), "86.78".into(), None),
            ("700000".into(), "0.00".into(), "1413.22".into(), None),
        ]
    );
    let total_vat: String =
        sqlx::query_scalar("SELECT total_vat::TEXT FROM invoices WHERE id = $1")
            .bind(margin_sale)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(total_vat, "0.00");
    // Peppol: the margin tax carries VATEX-EU-F (second-hand goods).
    let facts = crate::tenant::peppol::repository::PeppolRepository::taxes(&pool)
        .await
        .unwrap();
    let margin_facts = facts.iter().find(|t| t.id == id(TAX_MARGIN)).unwrap();
    assert_eq!(
        margin_facts.exemption_reason_code.as_deref(),
        Some("VATEX-EU-F")
    );

    // --- The return of the quarter: every grid, and the drill-down of 57
    // to the customs declaration.
    let CreateOutcome::Created(ret) = VatReturnsRepository::create(&pool, None, sub())
        .await
        .unwrap()
    else {
        panic!("no return");
    };
    let view = VatReturnsRepository::get(&pool, ret).await.unwrap();
    let grid = |code: &str| view.grids.get(code).cloned().unwrap_or_default();
    assert_eq!(
        (view.period_start.to_string(), view.period_end.to_string()),
        ("2027-01-01".into(), "2027-03-31".into())
    );
    assert_eq!(grid("00"), "1000.00");
    assert_eq!(grid("03"), "413.22");
    assert_eq!(grid("45"), "800.00");
    assert_eq!(grid("54"), "86.78");
    assert_eq!(grid("56"), "2100.00");
    assert_eq!(grid("57"), "254.10");
    // 254.10 (customs) + 254.10 (deferred) + 2 100 (co-contractor).
    assert_eq!(grid("59"), "2608.20");
    assert_eq!(grid("81"), "1500.00");
    assert_eq!(grid("83"), "10000.00");
    // 1 210 (deferred import) + 10 000 (co-contractor).
    assert_eq!(grid("87"), "11210.00");
    // XX = 86.78 + 2 100 + 254.10; YY = 2 608.20: 72 = 167.32.
    assert_eq!(grid("72"), "167.32");
    let lines = VatReturnsRepository::lines(&pool, ret, "57".into())
        .await
        .unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].document_kind.as_deref(),
        Some("import_declaration")
    );
    assert_eq!(lines[0].document_id, Some(deferred));
    assert_eq!(
        lines[0].document_display_number.as_deref(),
        Some("26BEH1000000000003")
    );
    assert_eq!(lines[0].contact_name.as_deref(), Some("Parts Ltd"));
    assert_eq!(view.entries_without_grids, 0);
}
