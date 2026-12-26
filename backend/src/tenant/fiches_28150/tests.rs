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

//! Fiches 281.50 through the API (mocked repository), the file against the
//! Belcotax-on-web schemas, and the amounts on a real database.
//!
//! The schema test needs the pre-production schemas of the FPS Finance
//! (see backend/testing/belcotax/README.md); it does nothing without them:
//!
//!   OBVIA_BELCOTAX_SCHEMA_DIR=.../schemas cargo test fiches_28150
//!
//! The database test needs a scratch database with all tenant migrations
//! and nothing else (never a real tenant). It commits; recreate the scratch
//! database before running it again:
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_28150 \
//!     cargo test fiches_28150_on_a_database -- --ignored

use crate::common::config::tests::test_app_config_builder;
use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
use crate::common::tests::MockAppState;
use crate::tenant::bank_statements::repository::{
    AllocateOutcome, AllocationRequest, AllocationTarget, BankStatementsRepository,
    PostOutcome as BankPost,
};
use crate::tenant::fiches_28150::model::BeneficiaryData;
use crate::tenant::fiches_28150::repository::{
    Fiches28150Repository, MockFiches28150Repository, ReportData, SaveOutcome,
};
use crate::tenant::fiches_28150::rules::{
    self, Amounts, BeneficiaryFacts, Contact, Debtor, Fiche, FicheAddress, PurchaseDoc,
};
use crate::tenant::fiches_28150::service::{NOT_A_SUPPLIER, build};
use crate::tenant::invoices::repository::FinalizeOutcome;
use crate::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap()
}

/// A valid national register number of someone born on 30 July 1985.
fn national_number() -> String {
    let base = 850730033_u64;
    format!("{base:09}{:02}", 97 - base % 97)
}

fn belgian(street: &str, postal_code: &str, city: &str) -> Option<FicheAddress> {
    Some(FicheAddress {
        street: street.into(),
        number: "1".into(),
        postal_code: postal_code.into(),
        city: city.into(),
        country_code: "BE".into(),
        ..FicheAddress::default()
    })
}

const JAN: Uuid = Uuid::from_u128(0xc0003);
const BV: Uuid = Uuid::from_u128(0xc0004);

/// Two beneficiaries paid in 2026: a person (fiche) and a company (below
/// the threshold).
fn report_data() -> ReportData {
    let doc = |n: u128, supplier: Uuid, amount: &str| PurchaseDoc {
        id: Uuid::from_u128(n),
        group_id: Uuid::from_u128(n),
        supplier_id: supplier,
        is_credit_note: false,
        amount: d(amount),
        vat_number: None,
        under_vat_rules: false,
    };
    ReportData {
        debtor: Debtor {
            name: "Voorbeeld BV".into(),
            vat_number: Some("BE0123456749".into()),
            address: belgian("Voorbeeldstraat", "9000", "Gent"),
        },
        contact: Contact {
            first_name: "Eva".into(),
            last_name: "Janssens".into(),
            email: "boekhouding@example.com".into(),
            phone: String::new(),
            language: String::new(),
        },
        beneficiaries: vec![
            BeneficiaryFacts {
                customer_id: BV,
                name: "Advies BV".into(),
                customer_type: "legal".into(),
                vat_number: Some("BE0987654321".into()),
                address: belgian("Markt", "3000", "Leuven"),
                ..BeneficiaryFacts::default()
            },
            BeneficiaryFacts {
                customer_id: JAN,
                name: "Jan Peeters".into(),
                customer_type: "natural".into(),
                first_name: "Jan".into(),
                last_name: "Peeters".into(),
                national_number: Some(national_number()),
                birth_date: NaiveDate::from_ymd_opt(1985, 7, 30),
                birth_place: "Leuven".into(),
                profession: "Spreker".into(),
                address: belgian("Kerkstraat", "3400", "Landen"),
                ..BeneficiaryFacts::default()
            },
        ],
        docs: vec![doc(1, JAN, "1000.00"), doc(2, BV, "200.00")],
        box_nets: HashMap::from([
            (Uuid::from_u128(1), vec![("2061".to_string(), d("1000.00"))]),
            (Uuid::from_u128(2), vec![("2060".to_string(), d("200.00"))]),
        ]),
        paid: HashMap::from([
            (Uuid::from_u128(1), d("-600.00")),
            (Uuid::from_u128(2), d("-200.00")),
        ]),
    }
}

#[test]
fn the_report_of_a_year() {
    let (report, fiches) = build(2026, &report_data());
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(report.fiche_count, 1);
    assert!(report.can_download);
    let rows: Vec<(String, String, String, Option<usize>)> = report
        .rows
        .iter()
        .map(|r| {
            (
                r.name.clone(),
                format!("{:.2}", r.total),
                r.status.clone(),
                r.sequence,
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Advies BV".into(),
                "200.00".into(),
                "below_threshold".into(),
                None
            ),
            (
                "Jan Peeters".into(),
                "600.00".into(),
                "fiche".into(),
                Some(1)
            ),
        ]
    );
    assert_eq!(
        report.rows[1].identification,
        rules::mask_national_number(&national_number())
    );
    assert_eq!(report.rows[0].identification, "0987654321");
    assert_eq!(fiches[0].beneficiary.customer_id, JAN);

    // Before 2026 there is no JSON file; a debtor without number blocks it.
    let mut data = report_data();
    data.debtor.vat_number = None;
    let (report, _) = build(2025, &data);
    assert_eq!(
        report.problems,
        vec![
            crate::tenant::fiches_28150::dto::YEAR_TOO_EARLY.to_string(),
            rules::DEBTOR_ENTERPRISE_NUMBER.to_string()
        ]
    );
    assert!(!report.can_download);
    // 2025 still has the 250 euro rule: the amounts count.
    assert_eq!(report.rows.len(), build(2026, &report_data()).0.rows.len());
    assert!(report.rows.iter().any(|r| r.status == "fiche"));

    // A year before the rules Obvia has: no fiches, and the report says why.
    let (report, fiches) = build(2009, &report_data());
    assert!(
        report
            .problems
            .contains(&rules::NO_RULES_FOR_YEAR.to_string())
    );
    assert!(fiches.is_empty());
    assert!(!report.rows.iter().any(|r| r.status == "fiche"));
}

fn app(repo: MockFiches28150Repository) -> Router {
    app_in(repo, Some("BE"))
}

/// The routes for a company in `country`.
fn app_in(repo: MockFiches28150Repository, country: Option<&str>) -> Router {
    let mut state = MockAppState::new();
    crate::countries::repository::tests::with_country(&mut state, country);
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let repo = Arc::new(repo);
    state
        .expect_fiches_28150_repo()
        .returning(move |_| Ok(repo.clone()));
    Router::new().nest(
        "/api",
        crate::tenant::fiches_28150::routes::routes(Arc::new(state)),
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
async fn the_belgian_report_is_refused_outside_belgium() {
    for country in [Some("HU"), Some("NL"), None] {
        let mut repo = MockFiches28150Repository::new();
        repo.expect_report_data().never();
        let response = app_in(repo, country)
            .oneshot(request(
                "GET",
                "/api/fiches_28150/report?year=2026",
                json!({}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::countries::middleware::UNAVAILABLE)
        );
    }
}

#[tokio::test]
async fn the_report_through_the_api() {
    let mut repo = MockFiches28150Repository::new();
    repo.expect_report_data()
        .withf(|year, _| *year == 2026)
        .times(1)
        .returning(|_, _| Ok(report_data()));
    let response = app(repo)
        .oneshot(request(
            "GET",
            "/api/fiches_28150/report?year=2026",
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = extract_json_response(response).await;
    let jan = &body["data"]["rows"][1];
    assert_eq!(jan["box_2061"], json!("600.00"));
    assert_eq!(jan["box_2060"], json!("0.00"));
    assert_eq!(jan["total"], json!("600.00"));
    // The full national register number never leaves in the report.
    assert!(!body.to_string().contains(&national_number()));
    assert_eq!(
        body["data"]["debtor"]["enterprise_number"],
        json!("0123456749")
    );
    assert_eq!(body["data"]["can_download"], json!(true));

    let mut repo = MockFiches28150Repository::new();
    repo.expect_report_data().never();
    let response = app(repo)
        .oneshot(request("GET", "/api/fiches_28150/report?year=x", json!({})))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_file_through_the_api() {
    let mut repo = MockFiches28150Repository::new();
    repo.expect_report_data()
        .returning(|_, _| Ok(report_data()));
    let response = app(repo)
        .oneshot(request(
            "GET",
            "/api/fiches_28150/jsonl?year=2026&email=&phone=0470%2012%2034%2056",
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_DISPOSITION],
        r#"attachment; filename="fiches-28150-2026.jsonl""#
    );
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // Contact, debtor, Jan, his fiche (the company is below the threshold).
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["p"], json!({"m": "+32470123456"}));
    assert_eq!(lines[2]["i"], json!({"ssin": national_number()}));
    assert_eq!(lines[3]["2061"].to_string(), "600.00");

    let mut repo = MockFiches28150Repository::new();
    repo.expect_report_data()
        .returning(|_, _| Ok(report_data()));
    let response = app(repo)
        .oneshot(request(
            "GET",
            "/api/fiches_28150/jsonl?year=2026&email=geen-adres&phone=12",
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = extract_json_response(response).await;
    assert_eq!(
        body["error"]["fields"],
        json!({"email": rules::CONTACT_EMAIL, "phone": crate::tenant::fiches_28150::service::PHONE_INVALID})
    );

    // A beneficiary problem blocks the file.
    let mut repo = MockFiches28150Repository::new();
    repo.expect_report_data().returning(|_, _| {
        let mut data = report_data();
        data.beneficiaries[1].national_number = None;
        data.beneficiaries[1].address = None;
        Ok(data)
    });
    let response = app(repo)
        .oneshot(request(
            "GET",
            "/api/fiches_28150/jsonl?year=2026",
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn saving_the_beneficiary_data() {
    let mut repo = MockFiches28150Repository::new();
    repo.expect_save_beneficiary()
        .withf(|id, data, _| {
            *id == JAN
                && data.as_ref().and_then(|d| d.national_number.clone()) == Some(national_number())
        })
        .times(1)
        .returning(|_, _, _| Ok(SaveOutcome::NotSupplier));
    let response = app(repo)
        .oneshot(request(
            "PUT",
            "/api/fiches_28150/beneficiary",
            json!({"customer_id": JAN.to_string(), "is_beneficiary": true,
                   "national_number": national_number(), "first_name": "Jan"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = extract_json_response(response).await;
    assert_eq!(body["error"]["message"], json!(NOT_A_SUPPLIER));

    let mut repo = MockFiches28150Repository::new();
    repo.expect_save_beneficiary().never();
    let response = app(repo)
        .oneshot(request(
            "PUT",
            "/api/fiches_28150/beneficiary",
            json!({"customer_id": JAN.to_string(), "is_beneficiary": true,
                   "national_number": "12345678901"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = extract_json_response(response).await;
    // The refused number is not sent back.
    assert!(!body.to_string().contains("12345678901"));
}

#[tokio::test]
async fn checking_before_the_contact_exists() {
    let mut repo = MockFiches28150Repository::new();
    repo.expect_save_beneficiary().never();
    let response = app(repo)
        .oneshot(request(
            "POST",
            "/api/fiches_28150/beneficiary/check",
            json!({"customer_id": "", "is_beneficiary": true,
                   "national_number": national_number()}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let mut repo = MockFiches28150Repository::new();
    repo.expect_save_beneficiary().never();
    let response = app(repo)
        .oneshot(request(
            "POST",
            "/api/fiches_28150/beneficiary/check",
            json!({"customer_id": "", "is_beneficiary": true,
                   "national_number": "12345678901"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = extract_json_response(response).await;
    assert_eq!(
        body["error"]["fields"],
        json!({"national_number": rules::NATIONAL_NUMBER_INVALID})
    );
}

#[tokio::test]
async fn the_full_number_only_on_request() {
    for (uri, full) in [
        ("/api/fiches_28150/beneficiary?customer_id=", false),
        ("/api/fiches_28150/beneficiary?full=true&customer_id=", true),
    ] {
        let mut repo = MockFiches28150Repository::new();
        repo.expect_beneficiary()
            .withf(move |id, wanted| *id == JAN && *wanted == full)
            .times(1)
            .returning(|_, _| Ok(None));
        let response = app(repo)
            .oneshot(request("GET", &format!("{uri}{JAN}"), json!({})))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[test]
fn only_invoices_with_vat_are_excluded() {
    let mut data = report_data();
    data.docs[1].vat_number = Some("BE0987654321".into());
    data.docs[1].under_vat_rules = true;
    let (report, _) = build(2026, &data);
    assert_eq!(report.rows[0].status, "excluded");
    assert_eq!(format!("{:.2}", report.rows[0].excluded), "200.00");
}

/// The schema of a line of the file, by its "$s", from the folder of the
/// pre-production schemas.
fn schema_for(dir: &std::path::Path, urn: &str) -> Value {
    let file = match urn {
        "urn:r:d:c:1" => "resources/resource_contact_nl.json".to_string(),
        "urn:r:d:o:1" => "resources/resource_organisation_nl.json".to_string(),
        "urn:r:d:p:1" => "resources/resource_person_nl.json".to_string(),
        fiche => {
            let parts: Vec<&str> = fiche.split(':').collect();
            assert_eq!(&parts[..3], ["urn", "f", "d"], "unknown $s {fiche}");
            format!(
                "fiches/fiche_{}_{}_{}_nl.json",
                parts[3], parts[4], parts[5]
            )
        }
    };
    let text = std::fs::read_to_string(dir.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut schema: Value = serde_json::from_str(&text).unwrap();
    // The schemas name their own meta-schemas (belcotax.be), which are not
    // online; the rules themselves are JSON Schema 2020-12.
    schema.as_object_mut().unwrap().remove("$schema");
    schema
}

/// Every line of a file with a person, a Belgian company and a foreign
/// company, with all boxes, against the schemas.
#[test]
fn the_file_follows_the_belcotax_schemas() {
    let Ok(dir) = std::env::var("OBVIA_BELCOTAX_SCHEMA_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let data = report_data();
    let mut person = data.beneficiaries[1].clone();
    person.address.as_mut().unwrap().box_number = "B2".into();
    let company = BeneficiaryFacts {
        customer_id: BV,
        vat_number: Some("BE0987654321".into()),
        ..data.beneficiaries[0].clone()
    };
    let foreign = BeneficiaryFacts {
        customer_id: Uuid::from_u128(0xc0009),
        name: "Conseil SARL".into(),
        customer_type: "legal".into(),
        vat_number: Some("FR12345678901".into()),
        address: Some(FicheAddress {
            street: "Rue de la Paix".into(),
            number: "5".into(),
            postal_code: "75002".into(),
            city: "Paris".into(),
            country_code: "FR".into(),
            ..FicheAddress::default()
        }),
        ..BeneficiaryFacts::default()
    };
    let no_number = BeneficiaryFacts {
        customer_id: Uuid::from_u128(0xc000a),
        national_number: None,
        birth_date: None,
        ..person.clone()
    };
    let amounts = Amounts {
        boxes: BTreeMap::from([
            ("2060", d("100.10")),
            ("2061", d("1234.56")),
            ("2062", d("0.01")),
            ("2063", d("99.99")),
        ]),
        ..Amounts::default()
    };
    let fiches: Vec<Fiche> = [person, company, foreign, no_number]
        .into_iter()
        .enumerate()
        .map(|(n, beneficiary)| Fiche {
            beneficiary,
            amounts: amounts.clone(),
            sequence: n + 1,
        })
        .collect();
    for (language, phone) in [("nl", "0470 12 34 56"), ("fr", "+32 2 123 45 67")] {
        let contact = Contact {
            phone: phone.into(),
            language: language.into(),
            ..data.contact.clone()
        };
        let text = rules::jsonl(2026, &contact, &data.debtor, &fiches).unwrap();
        let mut count = 0;
        for line in text.lines() {
            let instance: Value = serde_json::from_str(line).unwrap();
            let urn = instance["$s"].as_str().unwrap().to_string();
            let schema = schema_for(&dir, &urn);
            let validator =
                jsonschema::draft202012::new(&schema).unwrap_or_else(|e| panic!("{urn}: {e}"));
            let errors: Vec<String> = validator
                .iter_errors(&instance)
                .map(|e| format!("{} at {}", e, e.instance_path()))
                .collect();
            assert_eq!(errors, Vec::<String>::new(), "{urn}: {line}");
            count += 1;
        }
        assert_eq!(count, 2 + 2 * fiches.len());
    }
    // The check itself works: a negative box or an unknown field is refused.
    let schema = schema_for(&dir, "urn:f:d:2026:50:2");
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let fiche = json!({"$s": "urn:f:d:2026:50:2", "k": "x", "b": "y", "c": "contact",
        "d": "debtor", "2010": "1", "2061": 10.0, "2064": 10.0});
    assert!(validator.is_valid(&fiche));
    let mut negative = fiche.clone();
    negative["2061"] = json!(-1.0);
    assert!(!validator.is_valid(&negative));
    let mut unknown = fiche;
    unknown["9999"] = json!("x");
    assert!(!validator.is_valid(&unknown));
}

// --- On a database ---

const USER: &str = "00000000-0000-0000-0000-000000000001";

const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name, phone)
VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Eva', 'Janssens', '09 123 45 67');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000ad003', 'BE', '3400', 'Landen', 'Molenstraat', '7', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a440', '440000', 'Leveranciers', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a411', '411000', 'Terug te vorderen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a550', '550000', 'Bank', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a604', '604000', 'Handelsgoederen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a613', '613000', 'Erelonen', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a614', '613100', 'Commissies', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'AAN', 'Aankopen', 'purchase', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000b', 'BNK', 'Bank', 'financial', '00000000-0000-0000-0000-00000000a550',
  'BE71096123456769', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 purchase_journal_id = '00000000-0000-0000-0000-00000000000a',
 payable_account_id = '00000000-0000-0000-0000-00000000a440',
 deductible_vat_account_id = '00000000-0000-0000-0000-00000000a411',
 vat_account_id = '00000000-0000-0000-0000-00000000a451';
INSERT INTO customers (id, name, status, customer_type, vat_number, billing_address, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant', 'active', 'company', NULL, NULL, true, false, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0003', 'Jan Peeters', 'active', 'natural', NULL, '00000000-0000-0000-0000-0000000ad003', false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0004', 'Advies BV', 'active', 'legal', 'BE0987654321', NULL, false, true, '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-0000000c0005', 'Klein BV', 'active', 'legal', 'BE0222333444', NULL, false, true, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000000', 0, 'Vrijgesteld', 'BE', 'E', '00000000-0000-0000-0000-000000000001');
"#;

const TAX_21: &str = "00000000-0000-0000-0000-000000000021";
const TAX_0: &str = "00000000-0000-0000-0000-000000000000";
const FEES: &str = "00000000-0000-0000-0000-00000000a613";
const COMMISSIONS: &str = "00000000-0000-0000-0000-00000000a614";
const GOODS: &str = "00000000-0000-0000-0000-00000000a604";

async fn version(pool: &PgPool, table: &str, id: Uuid) -> DateTime<Utc> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT updated_at FROM {table} WHERE id = $1"
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A final purchase invoice (or credit note of `credits`) with lines
/// (account, tax, net).
async fn purchase(
    pool: &PgPool,
    n: u128,
    supplier: Uuid,
    date: &str,
    credits: Option<Uuid>,
    lines: &[(&str, &str, &str)],
) -> Uuid {
    let id = Uuid::from_u128(0xe000 + n);
    sqlx::query(
        "INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date,
             due_date, credited_invoice_id, created_by_id)
         VALUES ($1, $2, $3, $4, $5::date, $5::date + 30, $6, $7::uuid)",
    )
    .bind(id)
    .bind(if credits.is_some() {
        "credit_note"
    } else {
        "invoice"
    })
    .bind(supplier)
    .bind(format!("F{n}"))
    .bind(date)
    .bind(credits)
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
    for (no, (account, tax, net)) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description,
                 quantity, unit_price, tax_id, vat_rate, expense_account_id, net)
             SELECT $1, $2, 'Line', 1, $5::numeric, t.id, t.rate, $3::uuid, $5::numeric
             FROM taxes t WHERE t.id = $4::uuid",
        )
        .bind(id)
        .bind(no as i32 + 1)
        .bind(account)
        .bind(tax)
        .bind(net)
        .execute(pool)
        .await
        .unwrap();
    }
    let at = version(pool, "purchase_invoices", id).await;
    let outcome =
        PurchaseInvoicesRepository::finalize(pool, id, at, Uuid::parse_str(USER).unwrap())
            .await
            .unwrap();
    assert_eq!(outcome, FinalizeOutcome::Finalized, "purchase {n}");
    id
}

/// A bank statement with outgoing lines (date, amount), each paying the
/// purchase document next to it.
async fn statement(
    pool: &PgPool,
    sequence: i32,
    year: i32,
    old_balance: &str,
    payments: &[(&str, &str, Uuid)],
    post: bool,
) {
    let sub = Uuid::parse_str(USER).unwrap();
    let paid: BigDecimal = payments.iter().map(|(_, amount, _)| d(amount)).sum();
    let last = payments.iter().map(|(day, _, _)| *day).max().unwrap();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date,
             new_balance, new_balance_date, file_name, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000b', $1, $2, $3::numeric, $4::date,
                 $3::numeric - $5, $4::date, 'test.cod', $6::uuid) RETURNING id",
    )
    .bind(sequence)
    .bind(year)
    .bind(old_balance)
    .bind(last)
    .bind(&paid)
    .bind(USER)
    .fetch_one(pool)
    .await
    .unwrap();
    let bank: &dyn BankStatementsRepository = pool;
    for (n, (day, amount, document)) in payments.iter().enumerate() {
        let line: Uuid = sqlx::query_scalar(
            "INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount,
                 counterparty_name) VALUES ($1, $2, $3::date, -$4::numeric, 'Leverancier')
             RETURNING id",
        )
        .bind(id)
        .bind(n as i32 + 1)
        .bind(day)
        .bind(amount)
        .fetch_one(pool)
        .await
        .unwrap();
        let outcome = bank
            .allocate(
                AllocationRequest {
                    line_id: line,
                    target: AllocationTarget::PurchaseInvoice(*document),
                    amount: d(amount),
                },
                sub,
            )
            .await
            .unwrap();
        assert_eq!(outcome, AllocateOutcome::Allocated(id), "{day} {amount}");
    }
    if post {
        let at = version(pool, "bank_statements", id).await;
        assert_eq!(bank.post(id, at, sub).await.unwrap(), BankPost::Posted);
    }
}

/// (name, 2060, 2061, total, excluded, status) per row.
fn rows(report: &crate::tenant::fiches_28150::model::Report) -> Vec<[String; 6]> {
    report
        .rows
        .iter()
        .map(|r| {
            [
                r.name.clone(),
                format!("{:.2}", r.box_2060),
                format!("{:.2}", r.box_2061),
                format!("{:.2}", r.total),
                format!("{:.2}", r.excluded),
                r.status.clone(),
            ]
        })
        .collect()
}

fn row(
    name: &str,
    b2060: &str,
    b2061: &str,
    total: &str,
    excluded: &str,
    status: &str,
) -> [String; 6] {
    [name, b2060, b2061, total, excluded, status].map(str::to_string)
}

#[tokio::test]
#[ignore]
async fn fiches_28150_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let repo: &dyn Fiches28150Repository = &pool;
    sqlx::query(
        "UPDATE accounting_accounts SET fiche_28150_box = CASE code
             WHEN '613000' THEN '2061' WHEN '613100' THEN '2060' END
         WHERE code IN ('613000', '613100')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // --- The flag and the data of a person ---
    let jan = Uuid::from_u128(0xc0003);
    let customer = Uuid::from_u128(0xc0001);
    let data = BeneficiaryData {
        first_name: "Jan".into(),
        last_name: "Peeters".into(),
        national_number: Some(national_number()),
        birth_date: NaiveDate::from_ymd_opt(1985, 7, 30),
        birth_place: "Leuven".into(),
        profession: "Spreker".into(),
    };
    assert_eq!(
        repo.save_beneficiary(customer, Some(data.clone()), sub)
            .await
            .unwrap(),
        SaveOutcome::NotSupplier
    );
    assert_eq!(
        repo.save_beneficiary(Uuid::from_u128(0xdead), None, sub)
            .await
            .unwrap(),
        SaveOutcome::NotFound
    );
    let SaveOutcome::Saved(saved) = repo
        .save_beneficiary(jan, Some(data.clone()), sub)
        .await
        .unwrap()
    else {
        panic!("not saved");
    };
    assert!(saved.is_beneficiary);
    assert_eq!(saved.national_number, Some(national_number()));
    assert_eq!(
        saved.national_number_masked,
        Some(rules::mask_national_number(&national_number()))
    );
    // Unset and set again: the row goes and comes back.
    let SaveOutcome::Saved(off) = repo.save_beneficiary(jan, None, sub).await.unwrap() else {
        panic!("not saved");
    };
    assert!(!off.is_beneficiary);
    assert_eq!(off.national_number, None);
    repo.save_beneficiary(jan, Some(data), sub).await.unwrap();
    // A company keeps no personal data, whatever is sent.
    for supplier in [0xc0004, 0xc0005] {
        let SaveOutcome::Saved(saved) = repo
            .save_beneficiary(
                Uuid::from_u128(supplier),
                Some(BeneficiaryData {
                    national_number: Some(national_number()),
                    first_name: "X".into(),
                    profession: "Advies".into(),
                    ..BeneficiaryData::default()
                }),
                sub,
            )
            .await
            .unwrap()
        else {
            panic!("not saved");
        };
        assert_eq!(
            (
                saved.national_number,
                saved.first_name.as_str(),
                saved.profession.as_str()
            ),
            (None, "", "Advies")
        );
    }
    // The contact page gets the number masked; the edit form in full.
    let shown = repo.beneficiary(jan, false).await.unwrap().unwrap();
    assert!(shown.is_beneficiary);
    assert_eq!(shown.national_number, None);
    assert_eq!(
        shown.national_number_masked,
        Some(rules::mask_national_number(&national_number()))
    );
    let edited = repo.beneficiary(jan, true).await.unwrap().unwrap();
    assert_eq!(edited.national_number, Some(national_number()));

    // --- Purchases ---
    // Jan: fees 1000 and goods 500 without VAT (1500); half paid in 2026,
    // the rest in 2027.
    let jan_fees = purchase(
        &pool,
        1,
        jan,
        "2026-02-01",
        None,
        &[(FEES, TAX_0, "1000.00"), (GOODS, TAX_0, "500.00")],
    )
    .await;
    // Jan: commissions 300, credited 100; the 200 left paid in 2026.
    let jan_commission = purchase(
        &pool,
        2,
        jan,
        "2026-03-01",
        None,
        &[(COMMISSIONS, TAX_0, "300.00")],
    )
    .await;
    purchase(
        &pool,
        3,
        jan,
        "2026-03-05",
        Some(jan_commission),
        &[(COMMISSIONS, TAX_0, "100.00")],
    )
    .await;
    // Advies BV: fees with 21 % VAT, a Belgian VAT number: no fiche.
    let advies = purchase(
        &pool,
        4,
        Uuid::from_u128(0xc0004),
        "2026-04-01",
        None,
        &[(FEES, TAX_21, "1000.00")],
    )
    .await;
    // Klein BV: exempt (small business), 200: below the threshold.
    let klein = purchase(
        &pool,
        5,
        Uuid::from_u128(0xc0005),
        "2026-04-02",
        None,
        &[(FEES, TAX_0, "200.00")],
    )
    .await;

    // Jan: an invoice of next year paid in advance: not in this year.
    let jan_advance = purchase(
        &pool,
        6,
        jan,
        "2027-01-15",
        None,
        &[(FEES, TAX_0, "100.00")],
    )
    .await;

    // Nothing paid yet; payments on a draft statement do not count.
    statement(
        &pool,
        1,
        2026,
        "10000.00",
        &[
            ("2026-05-01", "750.00", jan_fees),
            ("2026-05-01", "200.00", jan_commission),
            ("2026-05-02", "1210.00", advies),
            ("2026-05-03", "200.00", klein),
            ("2026-05-04", "100.00", jan_advance),
        ],
        false,
    )
    .await;
    let report = build(2026, &repo.report_data(2026, sub).await.unwrap()).0;
    assert_eq!(rows(&report), Vec::<[String; 6]>::new());

    let draft: Uuid = sqlx::query_scalar("SELECT id FROM bank_statements WHERE sequence = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let bank: &dyn BankStatementsRepository = &pool;
    let at = version(&pool, "bank_statements", draft).await;
    assert_eq!(bank.post(draft, at, sub).await.unwrap(), BankPost::Posted);

    let data = repo.report_data(2026, sub).await.unwrap();
    assert_eq!(data.contact.email, "test@example.com");
    assert_eq!(data.debtor.vat_number.as_deref(), Some("BE0123456749"));
    let (report, fiches) = build(2026, &data);
    assert_eq!(
        rows(&report),
        vec![
            row("Advies BV", "0.00", "0.00", "0.00", "1000.00", "excluded"),
            row("Jan Peeters", "200.00", "500.00", "700.00", "0.00", "fiche"),
            row(
                "Klein BV",
                "0.00",
                "200.00",
                "200.00",
                "0.00",
                "below_threshold"
            ),
        ]
    );
    assert_eq!(report.problems, Vec::<String>::new());
    assert!(report.can_download);
    assert_eq!(fiches.len(), 1);
    let address = fiches[0].beneficiary.address.clone().unwrap();
    assert_eq!(
        (address.street.as_str(), address.city.as_str()),
        ("Molenstraat", "Landen")
    );

    // --- The rest of Jan's fees in 2027 ---
    statement(
        &pool,
        1,
        2027,
        "7540.00",
        &[("2027-01-10", "750.00", jan_fees)],
        true,
    )
    .await;
    let report = build(2027, &repo.report_data(2027, sub).await.unwrap()).0;
    assert_eq!(
        rows(&report),
        vec![row(
            "Jan Peeters",
            "0.00",
            "500.00",
            "500.00",
            "0.00",
            "fiche"
        )]
    );
    // 2026 stays as it was.
    let report = build(2026, &repo.report_data(2026, sub).await.unwrap()).0;
    assert_eq!(format!("{:.2}", report.rows[1].total), "700.00");
}
