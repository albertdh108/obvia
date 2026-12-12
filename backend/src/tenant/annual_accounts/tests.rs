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

//! Annual accounts: the pack data, the figures from a sample ledger (the
//! balance sheet balances, 9904 is the result of the books), the inputs,
//! the XBRL file (and Arelle with the taxonomy), the API with a mocked
//! repository, and the queries on a real database.
//!
//! The Arelle test needs the taxonomy and the `obvia-arelle` container (see
//! backend/testing/nbb/README.md); without the folder it checks nothing:
//!
//!   OBVIA_NBB_TAXONOMY_DIR=~/nbb-taxonomie cargo test annual_accounts::tests::xbrl
//!
//! The database test needs a scratch database with all tenant migrations
//! and nothing else (never a real tenant). It commits; recreate the scratch
//! database before running it again:
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_9d \
//!     cargo test annual_accounts_on_a_database -- --ignored

use crate::common::config::tests::test_app_config_builder;
use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
use crate::common::tests::MockAppState;
use crate::tenant::annual_accounts::dto::{
    AMOUNT_NOT_NEGATIVE, CELL_NOT_EDITABLE, CompanyInput, ENTERPRISE_NUMBER_INVALID,
    FUNCTION_INVALID, OFFICER_DUPLICATE, OfficerInput, PREVIOUS_DATES_INVALID, REQUIRED, SaveInput,
    check_value,
};
use crate::tenant::annual_accounts::figures::{
    AccountTotal, AssetPart, Books, asset_part, balances, book_codes, fixed_assets, from_books,
    rubric, unmapped,
};
use crate::tenant::annual_accounts::model::{FiscalYearRef, PreviousYear, StoredAccount, YearData};
use crate::tenant::annual_accounts::pack::{MAPPING, Model, Period};
use crate::tenant::annual_accounts::repository::{
    AnnualAccountsRepository, MockAnnualAccountsRepository, year_data_on,
};
use crate::tenant::annual_accounts::service::{assemble, facts, view, view_as, xbrl_file};
use crate::tenant::annual_accounts::xbrl::{CompanyData, Officer, PreviousFiling, read_previous};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use bigdecimal::BigDecimal;
use chrono::{NaiveDate, Utc};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use sqlx::types::Json;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap().with_scale(2)
}

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

type Line = (&'static str, &'static str, &'static str);

/// Account totals from entries: (in this year, lines of code, debit, credit).
fn books_from(entries: &[(bool, Vec<Line>)], closed: bool) -> Books {
    let mut totals: BTreeMap<&str, AccountTotal> = BTreeMap::new();
    for (in_year, lines) in entries {
        let debit: BigDecimal = lines.iter().map(|l| d(l.1)).sum();
        let credit: BigDecimal = lines.iter().map(|l| d(l.2)).sum();
        assert_eq!(debit, credit, "entry does not balance: {lines:?}");
        for (code, debit, credit) in lines {
            let t = totals.entry(code).or_insert_with(|| AccountTotal {
                code: code.to_string(),
                name: format!("Account {code}"),
                before: d("0"),
                debit: d("0"),
                credit: d("0"),
            });
            if *in_year {
                t.debit += d(debit);
                t.credit += d(credit);
            } else {
                t.before += d(debit) - d(credit);
            }
        }
    }
    Books {
        accounts: totals.into_values().collect(),
        closed,
    }
}

/// A BV in its second year: a contribution, an installation, sales and
/// purchases, depreciation, tax. Last year's profit (3000) was carried
/// forward; this year's profit is 13600.
fn sample_entries(closed: bool) -> Vec<(bool, Vec<Line>)> {
    sample_entries_with(closed, "110000")
}

/// `contribution`: 110000 (BV, no capital) or 100000 (NV, capital).
fn sample_entries_with(closed: bool, contribution: &'static str) -> Vec<(bool, Vec<Line>)> {
    let mut entries = vec![
        (
            false,
            vec![("550000", "18600", "0"), (contribution, "0", "18600")],
        ),
        (
            false,
            vec![("230000", "10000", "0"), ("550000", "0", "10000")],
        ),
        (
            false,
            vec![
                ("400000", "12100", "0"),
                ("700000", "0", "10000"),
                ("451000", "0", "2100"),
            ],
        ),
        (
            false,
            vec![
                ("604000", "5000", "0"),
                ("411000", "1050", "0"),
                ("440000", "0", "6050"),
            ],
        ),
        (
            false,
            vec![("630200", "2000", "0"), ("230900", "0", "2000")],
        ),
        (
            false,
            vec![("693000", "3000", "0"), ("140000", "0", "3000")],
        ),
        (
            true,
            vec![
                ("400000", "36300", "0"),
                ("700000", "0", "30000"),
                ("451000", "0", "6300"),
            ],
        ),
        (
            true,
            vec![
                ("604000", "12000", "0"),
                ("411000", "2520", "0"),
                ("440000", "0", "14520"),
            ],
        ),
        (
            true,
            vec![("550000", "30000", "0"), ("400000", "0", "30000")],
        ),
        (
            true,
            vec![("440000", "15000", "0"), ("550000", "0", "15000")],
        ),
        (true, vec![("230000", "4000", "0"), ("550000", "0", "4000")]),
        (true, vec![("630200", "2800", "0"), ("230900", "0", "2800")]),
        (true, vec![("670200", "2000", "0"), ("450000", "0", "2000")]),
        (true, vec![("650000", "100", "0"), ("550000", "0", "100")]),
        (true, vec![("400000", "500", "0"), ("764000", "0", "500")]),
    ];
    if closed {
        entries.push((true, vec![("140000", "3000", "0"), ("790000", "0", "3000")]));
        entries.push((
            true,
            vec![("693000", "16600", "0"), ("140000", "0", "16600")],
        ));
    }
    entries
}

fn figure(model: Model, books: &Books, code: &str) -> BigDecimal {
    from_books(model, books)
        .get(code)
        .cloned()
        .unwrap_or_else(|| d("0"))
}

// --- Pack data ---

#[test]
fn every_model_parses_with_unique_cells() {
    for model in Model::ALL {
        let pack = model.pack();
        assert_eq!(pack.model, model.code());
        assert!(pack.note.contains("source: National Bank of Belgium"));
        assert!(pack.cells.len() > 300, "{}", model.code());
        let mut seen = BTreeSet::new();
        for c in &pack.cells {
            assert!(
                seen.insert((c.code.clone(), c.period)),
                "{} twice in {}",
                c.code,
                model.code()
            );
            assert!(
                pack.tables
                    .iter()
                    .any(|t| t.section == c.section && t.id == c.table)
            );
        }
    }
}

#[test]
fn the_mapping_covers_balance_sheet_income_statement_and_allocation() {
    for model in [Model::M87, Model::M81] {
        let pack = model.pack();
        for c in pack.cells_in(Period::Current) {
            if ["s.03", "s.04", "s.05"].contains(&&c.section[..4]) {
                assert!(
                    MAPPING.spec(model, &c.code).is_some(),
                    "{} has no mapping in {}",
                    c.code,
                    model.code()
                );
            }
        }
    }
    // Every rubric a total refers to exists.
    for spec in MAPPING.rubrics.values() {
        for code in spec.sum.iter().chain(&spec.minus) {
            assert!(MAPPING.rubrics.contains_key(code), "{code}");
        }
    }
}

// --- Figures ---

#[test]
fn the_balance_sheet_balances_and_9904_is_the_result_of_the_books() {
    for closed in [false, true] {
        let books = books_from(&sample_entries(closed), closed);
        for model in [Model::M87, Model::M81] {
            let f = |code| figure(model, &books, code);
            assert_eq!(f("20/58"), d("51170"), "closed {closed}");
            assert_eq!(f("10/49"), d("51170"), "closed {closed}");
            assert_eq!(f("22/27"), d("9200"));
            assert_eq!(f("40/41"), d("22470"));
            assert_eq!(f("54/58"), d("19500"));
            assert_eq!(f("110"), d("18600"));
            assert_eq!(f("14"), d("16600"));
            assert_eq!(f("440/4"), d("5570"));
            assert_eq!(f("450/3"), d("10400"));
            // Result of the books: classes 6 and 7 without 69/79.
            let result: BigDecimal = books
                .accounts
                .iter()
                .filter(|a| matches!(&a.code[..1], "6" | "7"))
                .filter(|a| !a.code.starts_with("69") && !a.code.starts_with("79"))
                .map(|a| &a.credit - &a.debit)
                .sum();
            assert_eq!(f("9904"), result);
            assert_eq!(f("9904"), d("13600"));
            assert_eq!(f("9900"), d("18500"));
            assert_eq!(f("76A"), d("500"));
            assert_eq!(f("9901"), d("15700"));
            assert_eq!(f("9903"), d("15600"));
            assert_eq!(f("67/77"), d("2000"));
            assert_eq!(f("9905"), d("13600"));
            assert_eq!(f("14P"), d("3000"));
            assert_eq!(f("9906"), d("16600"));
            assert_eq!(f("(14)"), d("16600"));
            assert!(unmapped(model, &books).is_empty());
        }
    }
}

#[test]
fn the_equity_of_a_company_with_capital_follows_the_26_0_models() {
    let entries = vec![(
        true,
        vec![
            ("550000", "19000", "0"),
            ("101000", "5000", "0"),
            ("100000", "0", "20000"),
            ("110000", "0", "1000"),
            ("110900", "0", "500"),
            ("130000", "0", "2000"),
            ("131200", "0", "300"),
            ("131900", "0", "200"),
        ],
    )];
    let books = books_from(&entries, true);
    for model in [Model::M07, Model::M01] {
        let f = |code| figure(model, &books, code);
        assert_eq!(f("100"), d("20000"), "{}", model.code());
        assert_eq!(f("101"), d("5000"));
        assert_eq!(f("10"), d("15000"));
        assert_eq!(f("1100/10"), d("1000"));
        assert_eq!(f("1109/19"), d("500"));
        assert_eq!(f("11"), d("1500"));
        assert_eq!(f("10/11"), d("16500"));
        assert_eq!(f("130"), d("2000"));
        assert_eq!(f("1312"), d("300"));
        assert_eq!(f("1319"), d("200"));
        assert_eq!(f("130/1"), d("2500"));
        assert_eq!(f("13"), d("2500"));
        assert_eq!(f("10/15"), d("19000"));
        assert_eq!(f("10/49"), f("20/58"));
        assert!(unmapped(model, &books).is_empty());
    }
}

#[test]
fn a_loss_is_carried_forward_negative_while_the_year_is_open() {
    let entries = vec![
        (
            false,
            vec![("550000", "1000", "0"), ("110000", "0", "1000")],
        ),
        (true, vec![("612000", "1500", "0"), ("550000", "0", "1500")]),
    ];
    let books = books_from(&entries, false);
    let bal = balances(&books);
    assert_eq!(bal.get("793"), Some(&d("-1500")));
    assert_eq!(rubric(Model::M87, "14", &bal), Some(d("-1500")));
    assert_eq!(rubric(Model::M87, "(14)", &bal), Some(d("-1500")));
    assert_eq!(rubric(Model::M87, "9904", &bal), Some(d("-1500")));
    // The bank in overdraft is a debt, not a negative asset.
    assert_eq!(rubric(Model::M87, "54/58", &bal), Some(d("0")));
    assert_eq!(rubric(Model::M87, "430/8", &bal), Some(d("500")));
    assert_eq!(
        rubric(Model::M87, "20/58", &bal),
        rubric(Model::M87, "10/49", &bal)
    );
}

#[test]
fn each_bank_keeps_its_sign_with_its_cheques() {
    // Bank A (5500) with issued cheques (5501) and a write-down (5509):
    // one balance. Bank B (5510) in overdraft: a debt, not netted with A.
    // Sub-accounts 550001 and 550002 stay apart as well.
    let entries = vec![
        (
            true,
            vec![
                ("5500", "1000", "0"),
                ("550001", "600", "0"),
                ("100000", "0", "1600"),
            ],
        ),
        (true, vec![("612000", "300", "0"), ("5501", "0", "300")]),
        (true, vec![("650000", "50", "0"), ("5509", "0", "50")]),
        (true, vec![("612000", "400", "0"), ("5510", "0", "400")]),
        (true, vec![("612000", "200", "0"), ("550002", "0", "200")]),
    ];
    let books = books_from(&entries, false);
    let bal = balances(&books);
    assert_eq!(bal.get("5500"), Some(&d("650")));
    assert_eq!(bal.get("5501"), None);
    assert_eq!(bal.get("5510"), Some(&d("-400")));
    // Assets: 650 (A) + 600 (550001); debts: 400 (B) + 200 (550002).
    assert_eq!(rubric(Model::M87, "54/58", &bal), Some(d("1250")));
    assert_eq!(rubric(Model::M87, "430/8", &bal), Some(d("600")));
    assert_eq!(
        rubric(Model::M87, "20/58", &bal),
        rubric(Model::M87, "10/49", &bal)
    );
    assert!(unmapped(Model::M87, &books).is_empty());
}

#[test]
fn the_fixed_asset_note_follows_the_accounts() {
    let books = books_from(&sample_entries(false), false);
    let note = fixed_assets(&books);
    assert_eq!(note["8199P"], d("10000"));
    assert_eq!(note["8169"], d("4000"));
    assert_eq!(note["8179"], d("0"));
    assert_eq!(note["8199"], d("14000"));
    assert_eq!(note["8329P"], d("2000"));
    assert_eq!(note["8279"], d("2800"));
    assert_eq!(note["8329"], d("4800"));
    let figures = from_books(Model::M81, &books);
    assert_eq!(figures["(22/27)"], &note["8199"] - &note["8329"]);
    assert_eq!(asset_part("2109"), Some(("21", AssetPart::Depreciation)));
    assert_eq!(asset_part("2100"), Some(("21", AssetPart::Acquisition)));
    assert_eq!(asset_part("2218"), Some(("22/27", AssetPart::Revaluation)));
    assert_eq!(asset_part("239"), Some(("22/27", AssetPart::Depreciation)));
    assert_eq!(
        asset_part("241000"),
        Some(("22/27", AssetPart::Acquisition))
    );
    assert_eq!(asset_part("2801"), Some(("28", AssetPart::Uncalled)));
    assert_eq!(asset_part("2851"), Some(("28", AssetPart::Acquisition)));
    assert_eq!(asset_part("2859"), Some(("28", AssetPart::Depreciation)));
    assert_eq!(asset_part("400000"), None);
}

#[test]
fn accounts_outside_every_rubric_are_reported() {
    let mut entries = sample_entries(false);
    entries.push((true, vec![("180000", "0", "250"), ("550000", "250", "0")]));
    let books = books_from(&entries, false);
    let missing = unmapped(Model::M87, &books);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "180000");
    assert_eq!(missing[0].amount, "-250.00");
}

// --- Inputs ---

#[test]
fn typed_values_follow_their_metric() {
    assert_eq!(check_value("met:am1", "1234,5"), Ok(Some("1234.50".into())));
    assert_eq!(check_value("met:am1", "-1"), Err(AMOUNT_NOT_NEGATIVE));
    assert_eq!(check_value("met:am2", "-1.25"), Ok(Some("-1.25".into())));
    assert!(check_value("met:am1", "1.234").is_err());
    assert!(check_value("met:am3", "5").is_err());
    assert_eq!(check_value("met:int3", "3"), Ok(Some("3".into())));
    assert!(check_value("met:int3", "3.5").is_err());
    assert_eq!(check_value("met:dec1", "2.5"), Ok(Some("2.5".into())));
    assert!(check_value("met:dec1", "2.55").is_err());
    assert_eq!(check_value("met:am1", " "), Ok(None));
}

#[test]
fn only_rubrics_outside_the_books_can_be_typed_in() {
    let input = SaveInput {
        fiscal_year_id: Uuid::now_v7().to_string(),
        model: "m81-f".into(),
        meeting_date: "2027-06-15".into(),
        no_employees: true,
        current: [
            ("8912".to_string(), "1000".to_string()),
            ("20/58".to_string(), "5".to_string()),
        ]
        .into(),
        previous: [("9087".to_string(), "2,5".to_string())].into(),
        ..SaveInput::default()
    };
    let start = date("2026-01-01");
    let errors = input.check(true, start).unwrap_err();
    assert_eq!(errors, json!({"current.20/58": CELL_NOT_EDITABLE}));
    let mut ok = input.clone();
    ok.current.remove("20/58");
    let checked = ok.check(true, start).unwrap();
    assert_eq!(checked.current["8912"], "1000.00");
    assert_eq!(checked.previous["9087"], "2.5");
    // Last year's book figures only without last year in Obvia.
    let mut prev = ok.clone();
    prev.previous.insert("20/58".into(), "10".into());
    assert!(prev.check(true, start).is_ok());
    assert_eq!(
        prev.check(false, start).unwrap_err(),
        json!({"previous.20/58": CELL_NOT_EDITABLE})
    );
    assert!(book_codes(Model::M81).contains("8199P"));
    // Last year's dates: both, before this year.
    let mut dates = ok.clone();
    dates.previous_start = "2025-01-01".into();
    dates.previous_end = "2025-12-31".into();
    let checked = dates.check(true, start).unwrap();
    assert_eq!(checked.previous_end, Some(date("2025-12-31")));
    dates.previous_end = "2026-01-01".into();
    assert_eq!(
        dates.check(true, start).unwrap_err(),
        json!({"previous_end": PREVIOUS_DATES_INVALID})
    );
    dates.previous_end = String::new();
    assert_eq!(
        dates.check(true, start).unwrap_err(),
        json!({"previous_end": REQUIRED})
    );
}

#[test]
fn officers_with_the_same_name_are_refused() {
    let person = |name: &str, first: &str| OfficerInput {
        kind: "person".into(),
        name: name.into(),
        first_name: first.into(),
        function: "m30".into(),
        ..OfficerInput::default()
    };
    let input = CompanyInput {
        officers: vec![
            person("Peeters", "Jan"),
            person("Peeters", "An"),
            person("peeters", "jan"),
        ],
        ..CompanyInput::default()
    };
    assert_eq!(
        input.check().unwrap_err(),
        json!({"officers.2.name": OFFICER_DUPLICATE})
    );
}

#[test]
fn officers_are_checked() {
    let input = CompanyInput {
        legal_form: "m610".into(),
        court: "m09".into(),
        last_deed_date: "2024-01-10".into(),
        officers: vec![
            OfficerInput {
                kind: "company".into(),
                name: "Beheer BV".into(),
                enterprise_number: "123".into(),
                function: "m30".into(),
                ..OfficerInput::default()
            },
            OfficerInput {
                kind: "person".into(),
                name: "Peeters".into(),
                first_name: "Jan".into(),
                function: "m99".into(),
                ..OfficerInput::default()
            },
        ],
    };
    let errors = input.check().unwrap_err();
    assert_eq!(
        errors,
        json!({"officers.0.enterprise_number": ENTERPRISE_NUMBER_INVALID,
               "officers.1.function": FUNCTION_INVALID})
    );
}

// --- The annual account and its files ---

fn company() -> CompanyData {
    CompanyData {
        name: "Voorbeeld BV".into(),
        enterprise_number: "0123456749".into(),
        legal_form: "m610".into(),
        court: "m09".into(),
        street: "Kerkstraat".into(),
        number: "1".into(),
        r#box: String::new(),
        postal_code: "9000".into(),
        city: "Gent".into(),
        country: "BE".into(),
        email: "info@example.com".into(),
        website: String::new(),
        last_deed_date: Some(date("2024-01-10")),
    }
}

fn officers() -> Vec<Officer> {
    vec![
        Officer {
            kind: "person".into(),
            name: "Peeters".into(),
            first_name: "Jan".into(),
            function: "m30".into(),
            mandate_start: Some(date("2024-01-01")),
            street: "Molenstraat".into(),
            number: "7".into(),
            postal_code: "3400".into(),
            city: "Landen".into(),
            country: "BE".into(),
            ..Officer::default()
        },
        Officer {
            kind: "company".into(),
            name: "Beheer BV".into(),
            enterprise_number: "0987654394".into(),
            function: "m30".into(),
            mandate_start: Some(date("2024-01-01")),
            street: "Stationsstraat".into(),
            number: "2".into(),
            r#box: "B".into(),
            postal_code: "1000".into(),
            city: "Brussel".into(),
            country: "BE".into(),
            ..Officer::default()
        },
    ]
}

fn year(id: Uuid, start: &str, end: &str, closed: bool) -> FiscalYearRef {
    FiscalYearRef {
        id,
        name: end[..4].into(),
        start_date: date(start),
        end_date: date(end),
        status: if closed { "closed" } else { "open" }.into(),
    }
}

pub(crate) fn sample_data(model: Model, closed: bool) -> YearData {
    let contribution = if model.with_capital() {
        "100000"
    } else {
        "110000"
    };
    let previous_entries: Vec<(bool, Vec<Line>)> = sample_entries_with(false, contribution)
        .into_iter()
        .filter(|(in_year, _)| !in_year)
        .map(|(_, lines)| (true, lines))
        .collect();
    YearData {
        year: year(Uuid::now_v7(), "2026-01-01", "2026-12-31", closed),
        books: books_from(&sample_entries_with(closed, contribution), closed),
        previous: Some(PreviousYear {
            year: year(Uuid::now_v7(), "2025-01-01", "2025-12-31", true),
            books: books_from(&previous_entries, true),
            manual: BTreeMap::new(),
        }),
        stored: Some(StoredAccount {
            id: Uuid::now_v7(),
            model: model.code().into(),
            meeting_date: Some(date("2027-06-15")),
            no_employees: true,
            manual_current: Json(if model.is_micro() {
                BTreeMap::new()
            } else {
                [("9500".to_string(), "250.00".to_string())].into()
            }),
            manual_previous: Json(BTreeMap::new()),
            previous_filing: None,
            previous_filing_name: None,
            previous_start: None,
            previous_end: None,
            previous_identical: None,
            company: Json(company()),
            officers: Json(officers()),
            updated_at: Utc::now(),
        }),
        company: company(),
        officers: officers(),
    }
}

#[test]
fn last_years_figures_come_from_last_years_books() {
    let data = sample_data(Model::M87, true);
    let a = assemble(&data, Model::M87);
    let value = |code: &str, p| a.values.get(&(code.to_string(), p)).map(|v| v.0.clone());
    assert_eq!(value("20/58", Period::Current), Some("51170.00".into()));
    // Last year: 18600 + 12100 + 1050 + 10000 - 2000 - 10000 = 29750.
    assert_eq!(value("20/58", Period::Previous), Some("29750.00".into()));
    assert_eq!(value("9904", Period::Previous), Some("3000.00".into()));
    assert!(
        !a.checks.iter().any(|c| c.level == "error"),
        "{:?}",
        a.checks
    );
    assert!(!a.checks.iter().any(|c| c.code == "provisional"));
    let open = assemble(&sample_data(Model::M87, false), Model::M87);
    assert!(open.checks.iter().any(|c| c.code == "provisional"));
}

#[test]
fn the_xbrl_file_reads_back_as_last_years_figures() {
    for model in Model::ALL {
        let data = sample_data(model, true);
        let file = xbrl_file(&data);
        let xml = String::from_utf8(file.content).unwrap();
        assert!(xml.contains(model.pack().schema_ref.as_str()));
        assert!(xml.contains("lgf:m610"));
        assert!(xml.contains("<open:str>Peeters</open:str>"));
        let read = read_previous(model, &xml).unwrap();
        assert_eq!(read.start_date, Some(date("2026-01-01")));
        assert_eq!(read.end_date, Some(date("2026-12-31")));
        assert_eq!(read.values["20/58"], "51170.00", "{}", model.code());
        assert_eq!(read.values["9904"], "13600.00");
        let a = assemble(&data, model);
        let current = facts(&a)
            .into_iter()
            .filter(|(c, _)| c.period == Period::Current)
            .count();
        assert_eq!(read.values.len(), current, "{}", model.code());
    }
    assert!(read_previous(Model::M87, "<html/>").is_err());
}

/// Runs the obvia-arelle container on a file; the error and warning lines.
fn arelle(dir: &std::path::Path, xml: &str, name: &str) -> (Vec<String>, Vec<String>) {
    let work = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join(name), xml).unwrap();
    let status = std::process::Command::new("docker")
        .args(["run", "--rm", "-v"])
        .arg(format!(
            "{}:/root/.config/arelle/cache",
            cache.path().display()
        ))
        .arg("-v")
        .arg(format!("{}:/tax:ro", dir.display()))
        .arg("-v")
        .arg(format!("{}:/data", work.path().display()))
        .args([
            "obvia-arelle",
            "--internetConnectivity",
            "offline",
            "--packages",
            "/tax/nbb-cbso-26.0.15.zip",
            "--file",
        ])
        .arg(format!("/data/{name}"))
        .args(["--validate", "--formula", "run", "--logFormat"])
        .arg("[%(levelname)s] [%(messageCode)s] %(message)s")
        .args(["--logFile", "/data/arelle.log"])
        .stdout(std::process::Stdio::null())
        .status()
        .expect("docker runs");
    assert!(status.success());
    let log = std::fs::read_to_string(work.path().join("arelle.log")).unwrap();
    if let Ok(keep) = std::env::var("OBVIA_NBB_KEEP_DIR") {
        let _ = std::fs::write(format!("{keep}/{name}"), xml);
        let _ = std::fs::write(format!("{keep}/{name}.log"), &log);
    }
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for line in log.lines() {
        if line.starts_with("[ERROR]") || line.starts_with("[CRITICAL]") {
            errors.push(line.to_string());
        } else if line.starts_with("[WARNING]") {
            warnings.push(line.to_string());
        }
    }
    (errors, warnings)
}

#[test]
fn xbrl_files_pass_arelle_with_the_taxonomy() {
    let Ok(dir) = std::env::var("OBVIA_NBB_TAXONOMY_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut failed = Vec::new();
    for model in [Model::M87, Model::M81, Model::M07, Model::M01] {
        let data = sample_data(model, true);
        let xml = String::from_utf8(xbrl_file(&data).content).unwrap();
        let (errors, warnings) = arelle(&dir, &xml, &format!("{}.xbrl", model.code()));
        println!(
            "{}: {} errors, {} warnings",
            model.code(),
            errors.len(),
            warnings.len()
        );
        for w in &warnings {
            println!("  warning {w}");
        }
        for e in &errors {
            println!("  error {e}");
        }
        if !errors.is_empty() {
            failed.push(model.code());
        }
    }
    assert!(failed.is_empty(), "Arelle errors in {failed:?}");
}

// --- The API ---

fn app(repo: MockAnnualAccountsRepository) -> Router {
    let mut state = MockAppState::new();
    crate::countries::repository::tests::with_country(&mut state, Some("BE"));
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let repo = Arc::new(repo);
    state
        .expect_annual_accounts_repo()
        .returning(move |_| Ok(repo.clone()));
    Router::new().nest(
        "/api",
        crate::tenant::annual_accounts::routes::routes(Arc::new(state)),
    )
}

fn request(method: &str, uri: &str, body: Value) -> Request<Body> {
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
async fn the_annual_account_through_the_api() {
    let mut repo = MockAnnualAccountsRepository::new();
    repo.expect_year_data()
        .returning(|_| Ok(Some(sample_data(Model::M81, false))));
    let response = app(repo)
        .oneshot(request(
            "GET",
            &format!("/api/annual_accounts/get?fiscal_year_id={}", Uuid::now_v7()),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = extract_json_response(response).await;
    let data = &body["data"];
    assert_eq!(data["model"], "m81-f");
    assert_eq!(data["provisional"], true);
    assert_eq!(data["previous_source"], "books");
    let assets = data["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["part"] == "balance_sheet")
        .unwrap();
    let total = assets["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "20/58")
        .unwrap();
    assert_eq!(total["cells"][0]["value"], "51170.00");
    assert_eq!(total["cells"][0]["source"], "books");
    assert_eq!(total["cells"][0]["editable"], false);
}

#[tokio::test]
async fn files_download_and_bad_input_is_refused() {
    let mut repo = MockAnnualAccountsRepository::new();
    repo.expect_year_data()
        .returning(|_| Ok(Some(sample_data(Model::M87, true))));
    repo.expect_save_company().never();
    let app = app(repo);
    let response = app
        .clone()
        .oneshot(request(
            "GET",
            &format!(
                "/api/annual_accounts/xbrl?fiscal_year_id={}",
                Uuid::now_v7()
            ),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "application/xml");
    let response = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/annual_accounts/get?fiscal_year_id=x",
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let response = app
        .oneshot(request(
            "PUT",
            "/api/annual_accounts/company",
            json!({"legal_form": "m999", "officers": []}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_xbrl_file_is_refused_with_errors() {
    let mut repo = MockAnnualAccountsRepository::new();
    repo.expect_year_data().returning(|_| {
        let mut data = sample_data(Model::M87, true);
        data.stored.as_mut().unwrap().company.0.legal_form = String::new();
        Ok(Some(data))
    });
    let response = app(repo)
        .oneshot(request(
            "GET",
            &format!(
                "/api/annual_accounts/xbrl?fiscal_year_id={}",
                Uuid::now_v7()
            ),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[test]
fn another_model_can_be_looked_at_before_saving() {
    let data = sample_data(Model::M87, true);
    let other = view_as(&data, Model::M01);
    assert_eq!(other.model, "m01-f");
    assert!(
        other
            .tables
            .iter()
            .any(|t| t.rows.iter().any(|r| r.code.as_deref() == Some("1100/10")))
    );
    assert_eq!(view(&data).model, "m87-f");
}

#[test]
fn tables_have_a_title_and_the_social_balance_follows_no_employees() {
    let mut data = sample_data(Model::M81, true);
    let v = view(&data);
    let assets = &v.tables[0];
    assert_eq!(assets.part, "balance_sheet");
    assert!(assets.title.is_some());
    assert!(assets.rows.iter().all(|r| !r.label.is_empty()));
    // A first row with a code stays a row (17/49 DEBTS).
    let debts = v
        .tables
        .iter()
        .find(|t| t.rows.iter().any(|r| r.code.as_deref() == Some("17/49")))
        .unwrap();
    assert_eq!(debts.rows[0].code.as_deref(), Some("17/49"));
    assert!(v.tables.iter().all(|t| t.part != "social"));
    data.stored.as_mut().unwrap().no_employees = false;
    assert!(view(&data).tables.iter().any(|t| t.part == "social"));
}

#[test]
fn last_years_filing_gives_its_dates_and_only_fitting_values() {
    let mut data = sample_data(Model::M87, true);
    data.previous = None;
    let stored = data.stored.as_mut().unwrap();
    stored.previous_filing = Some(Json(PreviousFiling {
        start_date: Some(date("2024-07-01")),
        end_date: Some(date("2025-12-31")),
        values: [
            ("20/58".to_string(), "100.00".to_string()),
            ("21".to_string(), "-3".to_string()),
        ]
        .into(),
    }));
    let a = assemble(&data, Model::M87);
    assert_eq!(
        a.previous_period,
        Some((date("2024-07-01"), date("2025-12-31")))
    );
    assert!(a.previous_identical);
    assert!(!a.values.contains_key(&("21".to_string(), Period::Previous)));
    assert!(a.checks.iter().any(|c| c.code == "previous_filing_values"));
    let xml = String::from_utf8(xbrl_file(&data).content).unwrap();
    assert!(xml.contains("2024-07-01"));

    // Typed in: the dates as typed, not identical unless said so.
    let stored = data.stored.as_mut().unwrap();
    stored.previous_filing = None;
    stored.manual_previous = Json([("20/58".to_string(), "100.00".to_string())].into());
    let a = assemble(&data, Model::M87);
    assert!(!a.previous_identical);
    assert_eq!(a.previous_period, None);
    assert!(
        a.checks
            .iter()
            .any(|c| c.code == "previous_dates" && c.level == "error")
    );
    let stored = data.stored.as_mut().unwrap();
    stored.previous_start = Some(date("2025-01-01"));
    stored.previous_end = Some(date("2025-12-31"));
    stored.previous_identical = Some(true);
    let a = assemble(&data, Model::M87);
    assert_eq!(
        a.previous_period,
        Some((date("2025-01-01"), date("2025-12-31")))
    );
    assert!(a.previous_identical);
}

#[tokio::test]
async fn an_unknown_year_is_refused() {
    let mut repo = MockAnnualAccountsRepository::new();
    repo.expect_year_data().returning(|_| Ok(None));
    let response = app(repo)
        .oneshot(request(
            "GET",
            &format!("/api/annual_accounts/get?fiscal_year_id={}", Uuid::now_v7()),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

// --- On a database ---

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name, phone)
VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Eva', 'Janssens', '09 123 45 67');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Voorbeeld BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a110', '110000', 'Inbreng', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a550', '550000', 'Bank', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a612', '612000', 'Diensten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Omzet', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2025', '2025', '2025-01-01', '2025-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000d', 'DIV', 'Diversen', 'miscellaneous', '00000000-0000-0000-0000-000000000001');
"#;

async fn post(pool: &sqlx::PgPool, year: &str, day: &str, lines: &[(&str, &str, &str)]) {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounting_entries (id, fiscal_year_id, journal_id, entry_date, description,
             status, created_by_id)
         VALUES ($1, $2, '00000000-0000-0000-0000-00000000000d', $3, 'test', 'draft',
                 '00000000-0000-0000-0000-000000000001')",
    )
    .bind(id)
    .bind(Uuid::parse_str(year).unwrap())
    .bind(date(day))
    .execute(pool)
    .await
    .unwrap();
    for (i, (account, debit, credit)) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(i as i32 + 1)
        .bind(Uuid::parse_str(account).unwrap())
        .bind(d(debit))
        .bind(d(credit))
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "UPDATE accounting_entries SET status = 'posted', posted_at = now(),
             posted_by_id = created_by_id,
             number = (SELECT coalesce(max(number), 0) + 1 FROM accounting_entries
                       WHERE fiscal_year_id = $2)
         WHERE id = $1",
    )
    .bind(id)
    .bind(Uuid::parse_str(year).unwrap())
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
#[ignore]
async fn annual_accounts_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let y2025 = "00000000-0000-0000-0000-0000000f2025";
    let y2026 = "00000000-0000-0000-0000-0000000f2026";
    let bank = "00000000-0000-0000-0000-00000000a550";
    post(
        &pool,
        y2025,
        "2025-01-02",
        &[
            (bank, "1000", "0"),
            ("00000000-0000-0000-0000-00000000a110", "0", "1000"),
        ],
    )
    .await;
    post(
        &pool,
        y2025,
        "2025-05-01",
        &[
            (bank, "400", "0"),
            ("00000000-0000-0000-0000-00000000a700", "0", "400"),
        ],
    )
    .await;
    post(
        &pool,
        y2026,
        "2026-03-01",
        &[
            ("00000000-0000-0000-0000-00000000a612", "150", "0"),
            (bank, "0", "150"),
        ],
    )
    .await;

    let repo: &dyn AnnualAccountsRepository = &pool;
    repo.save_company(crate::tenant::annual_accounts::dto::CheckedCompany {
        legal_form: "m610".into(),
        court: "m09".into(),
        last_deed_date: Some(date("2024-01-10")),
        officers: officers(),
    })
    .await
    .unwrap();
    let (company, saved) = repo.company().await.unwrap();
    assert_eq!(company.enterprise_number, "0123456749");
    assert_eq!(company.legal_form, "m610");
    assert_eq!(company.street, "Kerkstraat");
    assert_eq!(saved, officers());

    let mut conn = pool.acquire().await.unwrap();
    let data = year_data_on(&mut conn, Uuid::parse_str(y2026).unwrap())
        .await
        .unwrap()
        .unwrap();
    let previous = data.previous.as_ref().expect("2025 is in Obvia");
    assert_eq!(previous.year.name, "2025");
    let figures = from_books(Model::M87, &data.books);
    // 2025 not closed: its result (400) is carried forward; 2026 loses 150.
    assert_eq!(figures["20/58"], d("1250"));
    assert_eq!(figures["10/49"], d("1250"));
    assert_eq!(figures["14P"], d("400"));
    assert_eq!(figures["9904"], d("-150"));
    assert_eq!(figures["(14)"], d("250"));
    let last = from_books(Model::M87, &previous.books);
    assert_eq!(last["9904"], d("400"));

    let input = SaveInput {
        fiscal_year_id: y2026.into(),
        model: "m87-f".into(),
        meeting_date: "2027-06-10".into(),
        no_employees: true,
        ..SaveInput::default()
    };
    assert!(
        repo.save(
            input.check(false, date("2026-01-01")).unwrap(),
            Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap()
        )
        .await
        .unwrap()
    );
    let filing = PreviousFiling {
        start_date: Some(date("2025-01-01")),
        end_date: Some(date("2025-12-31")),
        values: [("8912".to_string(), "5.00".to_string())].into(),
    };
    assert!(
        repo.save_previous_filing(
            Uuid::parse_str(y2026).unwrap(),
            "m87-f".into(),
            Some(("x.xbrl".into(), filing)),
            Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap()
        )
        .await
        .unwrap()
    );
    let data = repo
        .year_data(Uuid::parse_str(y2026).unwrap())
        .await
        .unwrap()
        .unwrap();
    let stored = data.stored.unwrap();
    assert_eq!(stored.model, "m87-f");
    assert_eq!(stored.company.0.legal_form, "m610");
    assert_eq!(stored.officers.0.len(), 2);
    assert_eq!(stored.previous_filing_name.as_deref(), Some("x.xbrl"));
}

#[test]
fn the_pdf_shows_the_tables() {
    let _lock = crate::common::pdf::tests::PDF_GENERATOR_TEST_SYNC
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let data = sample_data(Model::M81, false);
    let pdf = crate::common::pdf::PdfGenerator::gen_pdf_temporary(
        &crate::common::pdf::PdfTemplates::AnnualAccountView,
        crate::tenant::annual_accounts::service::pdf_payload(&data),
    )
    .unwrap();
    std::fs::write(std::env::temp_dir().join("obvia-annual-account.pdf"), &pdf).unwrap();
    let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
    assert!(text.contains("Voorbeeld BV"), "{text}");
    assert!(text.contains("51.170,00"), "{text}");
    assert!(text.contains("20/58"));
    // The first row of a table with a code is printed (debts, 17/49).
    assert!(text.contains("17/49"), "{text}");
}
