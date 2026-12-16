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

//! Golden-file tests of the Belgian and Hungarian output (phase A step A0,
//! `docs/country-pack.md`): the country-pack refactor must leave every file
//! below byte for byte the same. Fixed inputs, no database.
//!
//! Files: `backend/testing/golden/` (README there). Write them again on
//! purpose with `OBVIA_UPDATE_GOLDEN=1 cargo test golden`.

// The whole file is test code (declared under `#[cfg(test)]` in `tenant/mod.rs`);
// the marker below also tells the translation check to skip its texts.
#[cfg(test)]
use crate::common::TEST_TIME;
use crate::common::golden::assert_golden_text;
use crate::common::i18n::{Lang, scope};
use crate::common::pdf::tests::extract_pdf_text;
use crate::countries::pack;
use crate::tenant::address::model::{Address, AddressResolved};
use crate::tenant::annual_accounts::pack::Model;
use crate::tenant::annual_accounts::service::xbrl_file;
use crate::tenant::annual_accounts::tests::sample_data;
use crate::tenant::fiches_28150::repository::ReportData;
use crate::tenant::fiches_28150::rules::{
    self, BeneficiaryFacts, Contact, Debtor, FicheAddress, PurchaseDoc,
};
use crate::tenant::fiches_28150::service::build;
use crate::tenant::invoices::model::InvoiceFull;
use crate::tenant::invoices::model::tests::test_invoice;
use crate::tenant::peppol::build::{Extras, TaxFacts, build_document};
use crate::tenant::peppol::checks::check;
use crate::tenant::peppol::identifiers::Participant;
use crate::tenant::peppol::ubl_write;
use crate::tenant::sales::document::address_parts;
use crate::tenant::sales::model::{SalesLineView, VatBreakdownView};
use crate::tenant::sales::print::{PrintSource, print_document, render};
use crate::tenant::vat_return::pack::{
    PurchaseFacts, PurchaseLineFacts, Region, SaleLineFacts, Supply, be_test_pack,
};
use crate::tenant::vat_return::xml::{
    IntraClient, ListedClient, Period, client_listing, intra_listing, tests::test_declarant,
    vat_return,
};
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::str::FromStr;
use uuid::Uuid;

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

const LANGS: [(Lang, &str); 4] = [
    (Lang::Nl, "nl"),
    (Lang::Fr, "fr"),
    (Lang::En, "en"),
    (Lang::Hu, "hu"),
];

// ---------------------------------------------------------------- addresses

#[allow(clippy::too_many_arguments)]
fn address(
    country: &str,
    postal_code: &str,
    settlement: &str,
    street: Option<&str>,
    street_type: Option<&str>,
    number: Option<&str>,
    door: Option<&str>,
    hu: [Option<&str>; 5],
) -> Address {
    let s = |v: Option<&str>| v.map(str::to_string);
    let [mailbox, topographic, building, stairway, floor] = hu;
    Address {
        id: id(1),
        address_type: "billing".into(),
        country_code: country.into(),
        postal_code: postal_code.into(),
        settlement: settlement.into(),
        mailbox: s(mailbox),
        topographic_number: s(topographic),
        name_of_public_space: s(street),
        type_of_public_space: s(street_type),
        house_number: s(number),
        building: s(building),
        stairway: s(stairway),
        floor: s(floor),
        door: s(door),
        created_by_id: id(2),
        created_at: *TEST_TIME,
        updated_at: *TEST_TIME,
        deleted_at: None,
    }
}

fn resolved(a: &Address, country: &str) -> AddressResolved {
    AddressResolved {
        id: a.id,
        address_type: a.address_type.clone(),
        country_code: a.country_code.clone(),
        country: country.into(),
        postal_code: a.postal_code.clone(),
        settlement: a.settlement.clone(),
        mailbox: a.mailbox.clone(),
        topographic_number: a.topographic_number.clone(),
        name_of_public_space: a.name_of_public_space.clone(),
        type_of_public_space: a.type_of_public_space.clone(),
        house_number: a.house_number.clone(),
        building: a.building.clone(),
        stairway: a.stairway.clone(),
        floor: a.floor.clone(),
        door: a.door.clone(),
        created_by_id: a.created_by_id,
        created_by: "Test User".into(),
        created_at: a.created_at,
        updated_at: a.updated_at,
        deleted_at: None,
    }
}

fn addresses(country: &str) -> Vec<(&'static str, Address, &'static str)> {
    const NONE: [Option<&str>; 5] = [None; 5];
    match country {
        "BE" => vec![
            (
                "street, number, box",
                address(
                    "BE",
                    "3400",
                    "Landen",
                    Some("Kerkstraat"),
                    None,
                    Some("20"),
                    Some("3"),
                    NONE,
                ),
                "België",
            ),
            (
                "street and number",
                address(
                    "BE",
                    "9000",
                    "Gent",
                    Some("Voorbeeldstraat"),
                    None,
                    Some("1"),
                    None,
                    NONE,
                ),
                "België",
            ),
            (
                "place only",
                address("BE", "1000", "Brussel", None, None, None, None, NONE),
                "België",
            ),
            (
                "customer abroad",
                address(
                    "NL",
                    "1011 AB",
                    "Amsterdam",
                    Some("Damrak"),
                    None,
                    Some("1"),
                    None,
                    NONE,
                ),
                "Nederland",
            ),
        ],
        _ => vec![
            (
                "full",
                address(
                    "HU",
                    "1132",
                    "Budapest",
                    Some("Váci"),
                    Some("út"),
                    Some("1111"),
                    Some("2"),
                    [None, None, Some("A"), Some("B"), Some("1")],
                ),
                "Magyarország",
            ),
            (
                "street, type, number",
                address(
                    "HU",
                    "6720",
                    "Szeged",
                    Some("Kossuth Lajos"),
                    Some("sugárút"),
                    Some("12"),
                    None,
                    NONE,
                ),
                "Magyarország",
            ),
            (
                "mailbox",
                address(
                    "HU",
                    "1132",
                    "Budapest",
                    None,
                    None,
                    None,
                    None,
                    [Some("123"), None, None, None, None],
                ),
                "Magyarország",
            ),
            (
                "topographic number",
                address(
                    "HU",
                    "2000",
                    "Szentendre",
                    None,
                    None,
                    None,
                    None,
                    [None, Some("4521/3"), None, None, None],
                ),
                "Magyarország",
            ),
        ],
    }
}

async fn address_lines(country: &str) -> String {
    let mut out = String::new();
    for (name, a, country_name) in addresses(country) {
        writeln!(out, "## {name}").unwrap();
        for (lang, code) in LANGS {
            let (plain, full) = scope(lang, async {
                (a.to_string(), resolved(&a, country_name).to_string())
            })
            .await;
            writeln!(out, "{code} address:  {plain}").unwrap();
            writeln!(out, "{code} resolved: {full}").unwrap();
        }
        writeln!(out, "parts: {}", address_parts(&a)).unwrap();
        writeln!(out).unwrap();
    }
    out
}

#[tokio::test]
async fn golden_addresses_be() {
    assert_golden_text("be/addresses.txt", &address_lines("BE").await);
}

#[tokio::test]
async fn golden_addresses_hu() {
    assert_golden_text("hu/addresses.txt", &address_lines("HU").await);
}

// ----------------------------------------------------- invoices: print, PDF

fn tax(
    n: u128,
    category: &str,
    rate: Option<&str>,
    code: Option<&str>,
    legal: &str,
    country: &str,
) -> TaxFacts {
    TaxFacts {
        id: id(n),
        category: Some(category.into()),
        rate: rate.map(d),
        exemption_reason_code: code.map(str::to_string),
        legal_text: (!legal.is_empty()).then(|| legal.to_string()),
        country_code: Some(country.into()),
        is_default: false,
        usable: true,
    }
}

fn line(
    no: i32,
    tax: &TaxFacts,
    description: &str,
    qty: &str,
    price: &str,
    net: &str,
) -> SalesLineView {
    SalesLineView {
        id: id(1000 + no as u128),
        line_no: no,
        product_id: None,
        service_id: None,
        description: description.into(),
        quantity: d(qty),
        unit_price: d(price),
        discount_type: "none".into(),
        discount_value: d("0"),
        tax_id: tax.id,
        tax_label: format!(
            "{} {}",
            tax.category.clone().unwrap_or_default(),
            tax.rate.clone().map(|r| r.to_string()).unwrap_or_default()
        ),
        vat_rate: tax.rate.clone(),
        net: d(net),
        unit_price_incl: d(price),
        discount_value_incl: d("0"),
        net_incl: d(net),
    }
}

fn breakdown(tax: &TaxFacts, description: &str, base: &str, vat: &str) -> VatBreakdownView {
    VatBreakdownView {
        tax_id: tax.id,
        description: description.into(),
        rate: tax.rate.clone(),
        base: d(base),
        vat: d(vat),
        legal_text: tax.legal_text.clone().unwrap_or_default(),
    }
}

fn fixed_ids(full: &mut InvoiceFull) {
    full.invoice.id = id(10);
    full.invoice.customer_id = id(11);
    full.invoice.credited_invoice_id = full.invoice.credited_invoice_id.map(|_| id(12));
    full.invoice.journal_entry_id = full.invoice.journal_entry_id.map(|_| id(13));
}

fn be_seller() -> Value {
    json!({
        "name": "Voorbeeld BV", "vat_number": "BE 0123.456.749",
        "email": "info@voorbeeld.example", "phone_number": "+32 9 123 45 67",
        "website": "https://voorbeeld.example", "iban": "BE68539007547034", "bic": "GKCCBEBB",
        "address": "Voorbeeldstraat 1, BE-9000 Gent",
        "address_parts": {"street": "Voorbeeldstraat 1", "additional": "", "postal_code": "9000",
            "city": "Gent", "country_code": "BE"},
    })
}

fn be_customer() -> Value {
    json!({"name": "Klant & Co NV", "customer_type": "legal", "contact_name": "Marie Dupont",
        "vat_number": "BE0876543270", "address": "Havenlaan 5 bus 2, BE-2000 Antwerpen",
        "address_parts": {"street": "Havenlaan 5", "additional": "bus 2", "postal_code": "2000",
            "city": "Antwerpen", "country_code": "BE"}})
}

/// A Belgian invoice: two rates, OGM.
fn be_invoice() -> (InvoiceFull, Vec<TaxFacts>) {
    let s21 = tax(21, "S", Some("21"), None, "", "BE");
    let s6 = tax(6, "S", Some("6"), None, "", "BE");
    let mut full = test_invoice("invoice", "final");
    fixed_ids(&mut full);
    full.invoice.structured_reference = pack("BE").payment_reference(2027, 1);
    full.invoice.notes = "Levering op de werf.".into();
    full.lines = vec![
        line(1, &s21, "Advies", "2", "50", "100.00"),
        line(2, &s21, "Verplaatsing", "1", "10", "10.00"),
        line(3, &s6, "Renovatiewerk", "4", "2.5", "10.00"),
    ];
    full.vat_breakdown = vec![
        breakdown(&s21, "Btw 21%", "110.00", "23.10"),
        breakdown(&s6, "Btw 6%", "10.00", "0.60"),
    ];
    full.invoice.total_net = d("120.00");
    full.invoice.total_vat = d("23.70");
    full.invoice.total = d("143.70");
    full.seller_copy = Some(be_seller());
    full.customer_copy = Some(be_customer());
    (full, vec![s21, s6])
}

/// A Belgian credit note: intra-Community supply with its legal mention.
fn be_credit_note() -> (InvoiceFull, Vec<TaxFacts>) {
    let k = tax(
        9,
        "K",
        Some("0"),
        Some("VATEX-EU-IC"),
        "Vrijgestelde intracommunautaire levering, art. 39bis W.btw",
        "BE",
    );
    let mut full = test_invoice("credit_note", "final");
    fixed_ids(&mut full);
    full.invoice.display_number = Some("2027/00002".into());
    full.invoice.number = Some(2);
    full.invoice.structured_reference = pack("BE").payment_reference(2027, 2);
    full.invoice.credited_invoice_display_number = Some("2027/00001".into());
    full.invoice.language = "fr".into();
    full.lines = vec![line(1, &k, "Pièces détachées", "1", "100", "100.00")];
    full.vat_breakdown = vec![breakdown(
        &k,
        "Livraison intracommunautaire",
        "100.00",
        "0.00",
    )];
    full.invoice.total_net = d("100.00");
    full.invoice.total_vat = d("0.00");
    full.invoice.total = d("100.00");
    full.seller_copy = Some(be_seller());
    let mut customer = be_customer();
    customer["vat_number"] = json!("FR12345678901");
    customer["address"] = json!("Rue de la Paix 5, FR-75002 Paris");
    customer["address_parts"] = json!({"street": "Rue de la Paix 5", "additional": "",
        "postal_code": "75002", "city": "Paris", "country_code": "FR"});
    full.customer_copy = Some(customer);
    (full, vec![k])
}

fn nl_seller() -> Value {
    json!({
        "name": "Voorbeeld Nederland BV", "vat_number": "NL123456789B01",
        "registration_number": "12345678",
        "email": "info@voorbeeld.example", "phone_number": "+31 20 123 4567",
        "website": "https://voorbeeld.example", "iban": "NL91ABNA0417164300", "bic": "ABNANL2A",
        "address": "Voorbeeldstraat 1, 1011 AB Amsterdam",
        "address_parts": {"street": "Voorbeeldstraat 1", "additional": "", "postal_code": "1011 AB",
            "city": "Amsterdam", "country_code": "NL"},
    })
}

fn nl_customer() -> Value {
    json!({"name": "Klant Nederland BV", "customer_type": "legal", "contact_name": "Jan Jansen",
        "vat_number": "NL987654321B02", "registration_number": "87654321",
        "address": "Havenweg 5, 3011 AA Rotterdam",
        "address_parts": {"street": "Havenweg 5", "additional": "", "postal_code": "3011 AA",
            "city": "Rotterdam", "country_code": "NL"}})
}

/// A Dutch invoice: 21 % and 9 %, RF reference, KvK on both sides. Built
/// with the unfinished packs on, as long as NL is not complete.
fn nl_invoice() -> (InvoiceFull, Vec<TaxFacts>) {
    let s21 = tax(21, "S", Some("21"), None, "", "NL");
    let s9 = tax(9, "S", Some("9"), None, "", "NL");
    let mut full = test_invoice("invoice", "final");
    fixed_ids(&mut full);
    full.invoice.structured_reference = pack("NL").payment_reference(2027, 1);
    full.lines = vec![
        line(1, &s21, "Advies", "2", "50", "100.00"),
        line(2, &s9, "Boeken", "4", "2.5", "10.00"),
    ];
    full.vat_breakdown = vec![
        breakdown(&s21, "Btw 21%", "100.00", "21.00"),
        breakdown(&s9, "Btw 9%", "10.00", "0.90"),
    ];
    full.invoice.total_net = d("110.00");
    full.invoice.total_vat = d("21.90");
    full.invoice.total = d("131.90");
    full.seller_copy = Some(nl_seller());
    full.customer_copy = Some(nl_customer());
    (full, vec![s21, s9])
}

/// A Dutch credit note to a public body, known by its OIN (B2G).
fn nl_credit_note() -> (InvoiceFull, Vec<TaxFacts>) {
    let s21 = tax(21, "S", Some("21"), None, "", "NL");
    let mut full = test_invoice("credit_note", "final");
    fixed_ids(&mut full);
    full.invoice.display_number = Some("2027/00002".into());
    full.invoice.number = Some(2);
    full.invoice.structured_reference = pack("NL").payment_reference(2027, 2);
    full.invoice.credited_invoice_display_number = Some("2027/00001".into());
    full.lines = vec![line(1, &s21, "Advies", "1", "50", "50.00")];
    full.vat_breakdown = vec![breakdown(&s21, "Btw 21%", "50.00", "10.50")];
    full.invoice.total_net = d("50.00");
    full.invoice.total_vat = d("10.50");
    full.invoice.total = d("60.50");
    full.seller_copy = Some(nl_seller());
    full.customer_copy = Some(
        json!({"name": "Gemeente Voorbeeld", "customer_type": "legal",
        "vat_number": "NL001234567B01", "registration_number": "00000001001234567000",
        "address": "Stadhuisplein 1, 9711 AA Groningen",
        "address_parts": {"street": "Stadhuisplein 1", "additional": "", "postal_code": "9711 AA",
            "city": "Groningen", "country_code": "NL"}}),
    );
    (full, vec![s21])
}

/// A Hungarian invoice as upstream prints it: Hungarian categories, 27 %,
/// no payment reference.
fn hu_invoice() -> InvoiceFull {
    let ak = tax(27, "AK", Some("27"), None, "", "HU");
    let aam = tax(28, "AAM", None, None, "Alanyi adómentes", "HU");
    let mut full = test_invoice("invoice", "final");
    fixed_ids(&mut full);
    full.invoice.language = "hu".into();
    // No Belgian structured reference in Hungary (decision 12).
    full.invoice.structured_reference = pack("HU").payment_reference(2027, 1);
    full.lines = vec![
        line(1, &ak, "Tanácsadás", "3", "10000", "30000.00"),
        line(2, &aam, "Oktatás", "1", "5000", "5000.00"),
    ];
    full.vat_breakdown = vec![
        breakdown(&ak, "ÁFA 27%", "30000.00", "8100.00"),
        breakdown(&aam, "AAM", "5000.00", "0.00"),
    ];
    full.invoice.total_net = d("35000.00");
    full.invoice.total_vat = d("8100.00");
    full.invoice.total = d("43100.00");
    full.seller_copy = Some(json!({
        "name": "Példa Kft.", "vat_number": "12345678-2-41", "email": "info@pelda.example",
        "iban": "HU42117730161111101800000000", "bic": "OTPVHUHB",
        "address": "HU1132 Budapest, Váci út 1111. A épület, B lépcsőház, 1. emelet, 2. ajtó",
    }));
    full.customer_copy = Some(json!({"name": "Vevő Bt.", "customer_type": "legal",
        "vat_number": "87654321-1-42", "address": "HU6720 Szeged, Kossuth Lajos sugárút 12."}));
    full
}

fn lang_of(code: &str) -> Lang {
    match code {
        "fr" => Lang::Fr,
        "en" => Lang::En,
        "hu" => Lang::Hu,
        _ => Lang::Nl,
    }
}

/// The input of the PDF template (JSON) and the text of the PDF itself.
async fn print(full: &InvoiceFull) -> (String, String) {
    let i = &full.invoice;
    let lang = lang_of(&i.language);
    let document = print_document(
        PrintSource {
            kind: &i.kind,
            number: i.display_number.as_deref(),
            date: i.invoice_date,
            second_date: i.due_date,
            seller: full.seller_copy.clone().unwrap(),
            customer: full.customer_copy.clone().unwrap(),
            customer_type: &i.customer_type,
            lines: &full.lines,
            vat_breakdown: &full.vat_breakdown,
            total_net: &i.total_net,
            total_vat: &i.total_vat,
            total: &i.total,
            structured_reference: i.structured_reference.as_deref(),
            credited_number: i.credited_invoice_display_number.as_deref(),
            notes: &i.notes,
        },
        lang,
    );
    let input = serde_json::to_string_pretty(&document).unwrap() + "\n";
    let pdf = scope(lang, async { render(document) }).await.unwrap();
    (input, extract_pdf_text(&pdf).unwrap())
}

#[tokio::test]
async fn golden_invoice_pdf_be() {
    let (input, text) = print(&be_invoice().0).await;
    assert_golden_text("be/invoice.print.json", &input);
    assert_golden_text("be/invoice.pdf.txt", &text);
    let (input, text) = print(&be_credit_note().0).await;
    assert_golden_text("be/credit_note.print.json", &input);
    assert_golden_text("be/credit_note.pdf.txt", &text);
}

#[tokio::test]
async fn golden_invoice_pdf_hu() {
    let (input, text) = print(&hu_invoice()).await;
    assert_golden_text("hu/invoice.print.json", &input);
    assert_golden_text("hu/invoice.pdf.txt", &text);
}

// ------------------------------------------------------------------- Peppol

#[test]
fn golden_peppol_ubl_be() {
    let recipient = Participant::parse("0208:0876543270").unwrap();
    let (full, taxes) = be_invoice();
    let doc = build_document(
        &full,
        Extras {
            taxes: &taxes,
            credited_date: None,
            seller_parts: None,
            buyer_parts: None,
            recipient: Some(&recipient),
            pdf: Some(("invoice-2027-00001.pdf".into(), b"%PDF-1.4 golden".to_vec())),
        },
    );
    assert_golden_text("be/invoice.ubl.xml", &ubl_write::write(&doc));
    let (full, taxes) = be_credit_note();
    let doc = build_document(
        &full,
        Extras {
            taxes: &taxes,
            credited_date: Some(NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()),
            seller_parts: None,
            buyer_parts: None,
            recipient: None,
            pdf: None,
        },
    );
    assert_golden_text("be/credit_note.ubl.xml", &ubl_write::write(&doc));
}

#[test]
fn golden_peppol_ubl_nl() {
    crate::countries::WITH_UNFINISHED.sync_scope(true, || {
        let recipient = Participant::parse("0106:87654321").unwrap();
        let (full, taxes) = nl_invoice();
        let doc = build_document(
            &full,
            Extras {
                taxes: &taxes,
                credited_date: None,
                seller_parts: None,
                buyer_parts: None,
                recipient: Some(&recipient),
                pdf: Some(("invoice-2027-00001.pdf".into(), b"%PDF-1.4 golden".to_vec())),
            },
        );
        assert!(check(&doc).is_empty(), "{:?}", check(&doc));
        assert_golden_text("nl/invoice.ubl.xml", &ubl_write::write(&doc));
        let recipient = Participant::parse("0190:00000001001234567000").unwrap();
        let (full, taxes) = nl_credit_note();
        let doc = build_document(
            &full,
            Extras {
                taxes: &taxes,
                credited_date: Some(NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()),
                seller_parts: None,
                buyer_parts: None,
                recipient: Some(&recipient),
                pdf: None,
            },
        );
        assert!(check(&doc).is_empty(), "{:?}", check(&doc));
        assert_golden_text("nl/credit_note.ubl.xml", &ubl_write::write(&doc));
    });
}

// ------------------------------------------------------ VAT return, listings

fn sale(
    n: u128,
    category: &str,
    rate: Option<&str>,
    supply: Option<Supply>,
    net: &str,
) -> SaleLineFacts {
    SaleLineFacts {
        tax_id: id(n),
        category: category.into(),
        rate: rate.map(d),
        supply,
        net: d(net),
    }
}

fn grids_text(grids: &BTreeMap<String, BigDecimal>) -> String {
    grids
        .iter()
        .map(|(g, a)| format!("{g}={a}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The grids of sales and purchases for every category, region and kind of
/// supply, as the Belgian pack decides them today.
fn vat_grids() -> String {
    let mut out = String::from("# sales: category rate supply region credit -> grids\n");
    let supplies = [
        None,
        Some(Supply::Goods),
        Some(Supply::Services),
        Some(Supply::Triangular),
        Some(Supply::ExemptOther),
    ];
    let cases: [(&str, Option<&str>); 9] = [
        ("S", Some("21")),
        ("S", Some("12")),
        ("S", Some("6")),
        ("Z", Some("0")),
        ("E", Some("0")),
        ("AE", Some("0")),
        ("K", Some("0")),
        ("G", Some("0")),
        ("O", None),
    ];
    for (category, rate) in cases {
        for supply in supplies {
            for region in [Region::Home, Region::Eu, Region::NonEu] {
                for credit in [false, true] {
                    let lines = vec![sale(1, category, rate, supply, "100.00")];
                    let vat = rate.map(|r| vec![(id(1), d(r))]).unwrap_or_default();
                    let result = match be_test_pack().sale_grids(credit, region, &lines, &vat) {
                        Ok(grids) => grids_text(&grids),
                        Err(_) => "unmapped".into(),
                    };
                    writeln!(
                        out,
                        "{category} {} {supply:?} {region:?} {credit} -> {result}",
                        rate.unwrap_or("-")
                    )
                    .unwrap();
                }
            }
        }
    }
    out.push_str("\n# purchases: account category supply region reverse_charge credit -> grids\n");
    for account in ["604000", "610000", "230000", "613000"] {
        for (category, supply) in [
            ("S", None),
            ("AE", Some(Supply::Goods)),
            ("AE", Some(Supply::Services)),
            ("K", Some(Supply::Goods)),
            ("E", None),
        ] {
            for region in [Region::Home, Region::Eu, Region::NonEu] {
                for reverse_charge in [false, true] {
                    for credit_note in [false, true] {
                        let facts = PurchaseFacts {
                            credit_note,
                            reverse_charge,
                            region,
                            costs: vec![(account.to_string(), d("100.00"))],
                            lines: vec![PurchaseLineFacts {
                                category: category.into(),
                                supply,
                                account_code: account.into(),
                                net: d("100.00"),
                            }],
                            total_vat: d("21.00"),
                            total_deductible_vat: d("21.00"),
                        };
                        writeln!(
                            out,
                            "{account} {category} {supply:?} {region:?} {reverse_charge} {credit_note} -> {}",
                            grids_text(&be_test_pack().purchase_grids(&facts))
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    out
}

#[test]
fn golden_vat_grids_be() {
    assert_golden_text("be/vat_grids.txt", &vat_grids());
}

#[test]
fn golden_intervat_xml_be() {
    let grids: BTreeMap<String, BigDecimal> = [
        ("00", "10.00"),
        ("01", "50.00"),
        ("03", "1000.00"),
        ("44", "300.00"),
        ("46", "200.00"),
        ("49", "20.00"),
        ("54", "213.00"),
        ("59", "50.00"),
        ("64", "4.20"),
        ("81", "400.00"),
        ("82", "120.00"),
        ("71", "158.80"),
    ]
    .iter()
    .map(|(g, a)| (g.to_string(), d(a)))
    .collect();
    let allowed = be_test_pack().form.xml_grids.clone();
    let declarant = test_declarant();
    let quarter = vat_return(
        &declarant,
        Period::Quarter(1, 2027),
        &grids,
        &allowed,
        false,
    )
    .unwrap();
    assert_golden_text("be/vat_return_q1.xml", &quarter);
    let month = vat_return(&declarant, Period::Month(4, 2027), &grids, &allowed, true).unwrap();
    assert_golden_text("be/vat_return_month.xml", &month);
    let clients = vec![
        ListedClient {
            vat_number: "0876543270".into(),
            turnover: d("12500.00"),
            vat: d("2625.00"),
        },
        ListedClient {
            vat_number: "0987654321".into(),
            turnover: d("300.00"),
            vat: d("18.00"),
        },
    ];
    let listing = client_listing(&declarant, 2027, &clients).unwrap();
    assert_golden_text("be/client_listing.xml", &listing);
    let intra = vec![
        IntraClient {
            country: "NL".into(),
            vat_number: "123456789B01".into(),
            code: "L".into(),
            amount: d("2000.00"),
        },
        IntraClient {
            country: "EL".into(),
            vat_number: "123456789".into(),
            code: "S".into(),
            amount: d("300.00"),
        },
        IntraClient {
            country: "DE".into(),
            vat_number: "123456789".into(),
            code: "T".into(),
            amount: d("150.00"),
        },
    ];
    let intra_xml = intra_listing(&declarant, Period::Quarter(1, 2027), &intra).unwrap();
    assert_golden_text("be/intra_listing.xml", &intra_xml);
}

// ------------------------------------------------------------- 281.50 JSONL

fn national_number() -> String {
    let base = 850730033_u64;
    format!("{base:09}{:02}", 97 - base % 97)
}

fn belgian(
    street: &str,
    number: &str,
    box_number: &str,
    postal_code: &str,
    city: &str,
) -> Option<FicheAddress> {
    Some(FicheAddress {
        street: street.into(),
        number: number.into(),
        box_number: box_number.into(),
        postal_code: postal_code.into(),
        city: city.into(),
        country_code: "BE".into(),
    })
}

fn fiche_data() -> ReportData {
    let person = id(0xc1);
    let company = id(0xc2);
    let foreign = id(0xc3);
    let small = id(0xc4);
    let doc = |n: u128, supplier: Uuid, amount: &str| PurchaseDoc {
        id: id(n),
        group_id: id(n),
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
            address: belgian("Voorbeeldstraat", "1", "", "9000", "Gent"),
        },
        contact: Contact {
            first_name: "Eva".into(),
            last_name: "Janssens".into(),
            email: "boekhouding@example.com".into(),
            phone: "0470 12 34 56".into(),
            language: "nl".into(),
        },
        beneficiaries: vec![
            BeneficiaryFacts {
                customer_id: person,
                name: "Jan Peeters".into(),
                customer_type: "natural".into(),
                first_name: "Jan".into(),
                last_name: "Peeters".into(),
                national_number: Some(national_number()),
                birth_date: NaiveDate::from_ymd_opt(1985, 7, 30),
                birth_place: "Leuven".into(),
                profession: "Spreker".into(),
                address: belgian("Kerkstraat", "20", "B2", "3400", "Landen"),
                ..BeneficiaryFacts::default()
            },
            BeneficiaryFacts {
                customer_id: company,
                name: "Advies BV".into(),
                customer_type: "legal".into(),
                address: belgian("Markt", "1", "", "3000", "Leuven"),
                ..BeneficiaryFacts::default()
            },
            BeneficiaryFacts {
                customer_id: foreign,
                name: "Conseil SARL".into(),
                customer_type: "legal".into(),
                address: Some(FicheAddress {
                    street: "Rue de la Paix".into(),
                    number: "5".into(),
                    postal_code: "75002".into(),
                    city: "Paris".into(),
                    country_code: "FR".into(),
                    ..FicheAddress::default()
                }),
                ..BeneficiaryFacts::default()
            },
            BeneficiaryFacts {
                customer_id: small,
                name: "Klein BV".into(),
                customer_type: "legal".into(),
                address: belgian("Dorp", "2", "", "2000", "Antwerpen"),
                ..BeneficiaryFacts::default()
            },
        ],
        docs: vec![
            doc(1, person, "1000.00"),
            doc(2, company, "800.00"),
            doc(3, foreign, "450.00"),
            doc(4, small, "250.00"),
        ],
        box_nets: HashMap::from([
            (
                id(1),
                vec![
                    ("2061".to_string(), d("700.00")),
                    ("2062".to_string(), d("300.00")),
                ],
            ),
            (id(2), vec![("2060".to_string(), d("800.00"))]),
            (id(3), vec![("2063".to_string(), d("450.00"))]),
            (id(4), vec![("2060".to_string(), d("250.00"))]),
        ]),
        paid: HashMap::from([
            (id(1), d("-600.00")),
            (id(2), d("-800.00")),
            (id(3), d("-450.00")),
            (id(4), d("-250.00")),
        ]),
    }
}

#[test]
fn golden_belcotax_jsonl_be() {
    let mut data = fiche_data();
    let (report, fiches) = build(2026, &data);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert!(!fiches.is_empty());
    for language in ["nl", "fr"] {
        data.contact.language = language.into();
        let text = rules::jsonl(2026, &data.contact, &data.debtor, &fiches);
        assert_golden_text(&format!("be/fiches_28150_{language}.jsonl"), &text);
    }
}

// ------------------------------------------------------------- annual account

#[test]
fn golden_annual_account_xbrl_be() {
    for model in Model::ALL {
        let file = xbrl_file(&sample_data(model, true));
        assert_golden_text(
            &format!("be/annual_account_{}.xbrl", model.code()),
            &String::from_utf8(file.content).unwrap(),
        );
    }
}

// ------------------------------------------------------------- CODA import

/// The CODA reader on the test files of `coda::tests`, field by field: the
/// Belgian import stays the same when other bank formats are added (D7).
#[test]
fn golden_coda_be() {
    use crate::tenant::bank_statements::coda::{parse, tests::sample};
    let mut out = String::new();
    for file in [sample("090933755493"), sample("")] {
        for s in parse(file.as_bytes()).unwrap() {
            out.push_str(&format!(
                "statement {} {} {}/{} old {} {} new {} {} holder {}\n",
                s.account,
                s.currency,
                s.year,
                s.sequence,
                s.old_balance,
                s.old_balance_date,
                s.new_balance,
                s.new_balance_date,
                s.holder_name
            ));
            for l in &s.lines {
                out.push_str(&format!(
                    "  {} {:?} {} | {} | {:?} {:?} | {:?} | {:?} | {} | {} | {:?}\n",
                    l.entry_date,
                    l.value_date,
                    l.amount,
                    l.counterparty_name,
                    l.counterparty_iban,
                    l.counterparty_bic,
                    l.communication,
                    l.structured_reference,
                    l.bank_reference,
                    l.transaction_code,
                    l.details
                ));
            }
        }
    }
    assert_golden_text("be/coda_import.txt", &out);
}
