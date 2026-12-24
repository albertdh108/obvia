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

//! The fixed assets on a real database: a board from a purchase in the
//! middle of the year, the job that posts once, a sale with a gain, a
//! modification, a closed VAT period. Needs a scratch database with all
//! tenant migrations and nothing else (`backend/testing/db_tests.sh`).

use crate::tenant::assets::dto::*;
use crate::tenant::assets::repository::{self as repo};
use crate::tenant::stock_valuation::db_tests::{USER, balance, d, m};
use bigdecimal::BigDecimal;
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use uuid::Uuid;

const DIV: Uuid = Uuid::from_u128(0xd);
const ASSET: Uuid = Uuid::from_u128(0x240);
const DEPRECIATION: Uuid = Uuid::from_u128(0x249);
const EXPENSE: Uuid = Uuid::from_u128(0x6302);
const GAIN: Uuid = Uuid::from_u128(0x7630);

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000240', '240', 'Meubilair', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000249', '249', 'Geboekte afschrijvingen meubilair', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000006302', '6302', 'Afschrijvingen materiële vaste activa', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000007630', '7630', 'Meerwaarden op materiële vaste activa', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000006630', '6630', 'Minderwaarden op materiële vaste activa', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
"#;

async fn setup() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let settings = repo::save_settings(
        &mut conn,
        &SettingsInput {
            expense_threshold: "0".into(),
            auto_post: true,
            journal_id: Some(DIV),
            gain_account_id: None,
            loss_account_id: None,
        },
    )
    .await
    .unwrap();
    // The gain and loss accounts come from the country pack.
    assert_eq!(settings.gain_account_id, Some(GAIN));
    assert!(settings.templates.iter().any(|t| t.key == "computers"));
    Some(pool)
}

fn input(
    name: &str,
    date: &str,
    value: &str,
    number: i32,
    period: i32,
    prorata: &str,
) -> AssetInput {
    AssetInput {
        id: None,
        name: name.into(),
        model_id: None,
        acquisition_date: d(date),
        prorata_date: None,
        original_value: value.into(),
        salvage_value: String::new(),
        already_depreciated: String::new(),
        method: "linear".into(),
        method_number: number,
        method_period: period,
        degressive_factor: String::new(),
        prorata: prorata.into(),
        asset_account_id: ASSET,
        depreciation_account_id: DEPRECIATION,
        expense_account_id: EXPENSE,
        journal_id: None,
        note: String::new(),
    }
}

async fn post(pool: &PgPool, until: &str) -> crate::tenant::assets::model::PostResult {
    let mut tx = pool.begin().await.unwrap();
    let r = repo::post_until(&mut tx, None, d(until), USER)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    r
}

#[tokio::test]
#[ignore]
async fn a_purchase_in_the_middle_of_the_year_the_job_and_a_sale_with_a_gain() {
    let Some(pool) = setup().await else { return };
    let mut conn = pool.acquire().await.unwrap();

    // A model from the pack's suggestion: 3 years linear, per day.
    let model = repo::model_from_template(&mut conn, "computers", USER)
        .await
        .unwrap();
    assert_eq!((model.method_number, model.prorata.as_str()), (3, "daily"));
    assert_eq!(model.asset_account_id, ASSET);

    // Degressive is refused for a company since 2020 (Belgian pack).
    let mut degressive = input("Server", "2026-04-15", "3000", 3, 12, "daily");
    degressive.method = "degressive".into();
    degressive.degressive_factor = "0.4".into();
    let draft = repo::save(&mut conn, &degressive, USER).await.unwrap();
    assert_eq!(draft.rule_problems.len(), 1);
    assert!(repo::confirm(&mut conn, draft.head.id).await.is_err());
    repo::delete(&mut conn, draft.head.id).await.unwrap();

    // Bought 15 April 2026, 3000, 3 years linear, prorata per day.
    let mut i = input("Server", "2026-04-15", "3000", 3, 12, "daily");
    i.model_id = Some(model.id);
    let draft = repo::save(&mut conn, &i, USER).await.unwrap();
    assert!(draft.rule_problems.is_empty());
    let asset = repo::confirm(&mut conn, draft.head.id).await.unwrap();
    assert_eq!(asset.head.status, "open");
    assert_eq!(asset.head.end_date, Some(d("2029-04-14")));
    let dates: Vec<_> = asset.lines.iter().map(|l| l.line_date).collect();
    assert_eq!(
        dates,
        vec![
            d("2026-12-31"),
            d("2027-12-31"),
            d("2028-12-31"),
            d("2029-04-14")
        ]
    );
    let total: BigDecimal = asset.lines.iter().map(|l| l.amount.clone()).sum();
    assert_eq!(total, m("3000.00"));
    assert_eq!(asset.lines[1].amount, m("1000.00"));
    assert_eq!(asset.lines[2].amount, m("1000.00"));
    // 1000 a year; 2026 has 261 of its 365 days.
    let first = asset.lines[0].amount.clone();
    assert_eq!(first, m("715.07"));
    // Confirming posts nothing.
    assert_eq!(balance(&mut conn, EXPENSE, "2029-12-31").await, m("0"));

    // The job: once, then nothing.
    assert_eq!(post(&pool, "2026-12-31").await.posted, 1);
    assert_eq!(post(&pool, "2026-12-31").await.posted, 0);
    assert_eq!(balance(&mut conn, EXPENSE, "2026-12-31").await, first);
    assert_eq!(
        balance(&mut conn, DEPRECIATION, "2026-12-31").await,
        -first.clone()
    );
    let todo = repo::todo(&mut conn, d("2026-12-31")).await.unwrap();
    assert_eq!((todo.to_confirm, todo.due_lines), (0, 0));

    // Sold on 30 June 2027 for 2500: the depreciation of 2027 up to that
    // day (181 days), then the gain.
    let sold = repo::dispose(
        &mut conn,
        &DisposeInput {
            id: asset.head.id,
            date: d("2027-06-30"),
            kind: "sold".into(),
            sale_amount: "2500".into(),
            sale_account_id: None,
            sale_invoice_id: None,
        },
        USER,
    )
    .await
    .unwrap();
    assert_eq!(
        (sold.head.status.as_str(), sold.head.disposal.as_deref()),
        ("close", Some("sold"))
    );
    let year_2027 = &sold.depreciated - &first;
    assert_eq!(year_2027, m("495.89"));
    let book = m("3000") - &sold.depreciated;
    assert_eq!(sold.book_value, book);
    assert_eq!(
        balance(&mut conn, GAIN, "2027-12-31").await,
        -(m("2500") - &book)
    );
    assert_eq!(balance(&mut conn, DEPRECIATION, "2027-12-31").await, m("0"));
    // The asset account: the sale (2500) netted with the gross value.
    assert_eq!(balance(&mut conn, ASSET, "2027-12-31").await, m("-500.00"));
    // Nothing more to post.
    assert_eq!(post(&pool, "2029-12-31").await.posted, 0);

    // The register of 2027: in at the start, out in the year.
    let register = repo::register(&mut conn, d("2027-01-01"), d("2027-12-31"))
        .await
        .unwrap();
    let r = &register.rows[0].amounts;
    assert_eq!(
        (
            r.gross_start.clone(),
            r.disposals.clone(),
            r.gross_end.clone()
        ),
        (m("3000"), m("3000"), m("0"))
    );
    assert_eq!(r.depreciation_start, first);
    assert_eq!(r.depreciation_year, year_2027);
    assert_eq!(r.depreciation_end, m("0"));
}

#[tokio::test]
#[ignore]
async fn a_closed_vat_period_waits_and_a_modification() {
    let Some(pool) = setup().await else { return };
    let mut conn = pool.acquire().await.unwrap();

    // 1200 over 12 months, no prorata: 100 a month.
    let draft = repo::save(
        &mut conn,
        &input("Printer", "2026-01-01", "1200", 12, 1, "none"),
        USER,
    )
    .await
    .unwrap();
    // A company since 2020 needs prorata: refused, then per day.
    assert!(repo::confirm(&mut conn, draft.head.id).await.is_err());
    let mut i = input("Printer", "2026-01-01", "1200", 12, 1, "daily");
    i.id = Some(draft.head.id);
    repo::save(&mut conn, &i, USER).await.unwrap();
    let asset = repo::confirm(&mut conn, draft.head.id).await.unwrap();
    assert_eq!(asset.lines.len(), 12);
    let total: BigDecimal = asset.lines.iter().map(|l| l.amount.clone()).sum();
    assert_eq!(total, m("1200.00"));

    // The VAT period up to March is closed: nothing is posted.
    sqlx::query("UPDATE invoicing_settings SET vat_locked_until = '2026-03-31'")
        .execute(&mut *conn)
        .await
        .unwrap();
    let r = post(&pool, "2026-06-30").await;
    assert_eq!((r.posted, r.blocked.len()), (0, 1));
    assert_eq!(balance(&mut conn, EXPENSE, "2026-12-31").await, m("0"));

    // Open again: the six months, once.
    sqlx::query("UPDATE invoicing_settings SET vat_locked_until = NULL")
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(post(&pool, "2026-06-30").await.posted, 6);
    assert_eq!(post(&pool, "2026-06-30").await.posted, 0);
    let six = balance(&mut conn, EXPENSE, "2026-06-30").await;

    // Modify on 30 June: the book value goes down to 300 and the asset
    // ends after nine months instead of twelve.
    let book = m("1200") - &six;
    let modified = repo::modify(
        &mut conn,
        &ModifyInput {
            id: asset.head.id,
            date: d("2026-06-30"),
            new_value: "300".into(),
            method_number: 9,
            counter_account_id: None,
            note: String::new(),
        },
        USER,
    )
    .await
    .unwrap();
    assert_eq!(modified.book_value, m("300.00"));
    assert_eq!(
        balance(&mut conn, EXPENSE, "2026-06-30").await,
        &six + (&book - m("300"))
    );
    assert_eq!(modified.head.end_date, Some(d("2026-09-30")));
    let open: Vec<_> = modified
        .lines
        .iter()
        .filter(|l| l.entry_id.is_none())
        .collect();
    assert_eq!(open.len(), 3);
    let rest: BigDecimal = open.iter().map(|l| l.amount.clone()).sum();
    assert_eq!(rest, m("300.00"));
    assert_eq!(modified.modifications.len(), 1);

    // To the end: closed.
    assert_eq!(post(&pool, "2026-12-31").await.posted, 3);
    let done = repo::get(&mut conn, asset.head.id).await.unwrap();
    assert_eq!(
        (done.head.status.as_str(), done.book_value.clone()),
        ("close", m("0.00"))
    );

    // A posted depreciation entry cannot be reversed in the journal.
    let entry: Uuid = sqlx::query_scalar(
        "SELECT entry_id FROM asset_depreciation_lines WHERE entry_id IS NOT NULL LIMIT 1",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    use crate::tenant::journal_entries::repository::JournalEntriesRepository;
    let refused = pool
        .reverse(
            entry,
            d("2026-12-31"),
            Uuid::from_u128(0xf2026),
            "x".into(),
            USER,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&refused, crate::common::error::RepositoryError::VatRule(m)
            if *m == crate::tenant::journal_entries::repository::REVERSE_MODULE_ENTRY),
        "{refused}"
    );
    // And a posted line does not change.
    assert!(
        sqlx::query("DELETE FROM asset_depreciation_lines WHERE entry_id = $1")
            .bind(entry)
            .execute(&mut *conn)
            .await
            .is_err()
    );
}
