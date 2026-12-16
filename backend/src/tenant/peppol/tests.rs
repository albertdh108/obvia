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

//! Writer, checks and reader on fictitious documents.

use super::checks::{self, check};
use super::ubl_read::read;
use super::ubl_write::*;
use bigdecimal::BigDecimal;
use pretty_assertions::assert_eq;
use roxmltree::Document;
use std::str::FromStr;

fn d(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap()
}

pub fn seller() -> UblParty {
    UblParty {
        name: "Voorbeeld BV".into(),
        endpoint: Some(("0208".into(), "0123456749".into())),
        vat_number: Some("BE0123456749".into()),
        legal_id: Some(("0208".into(), "0123456749".into())),
        registration_number: None,
        street: Some("Voorbeeldstraat 1".into()),
        additional_street: None,
        city: Some("Gent".into()),
        postal_code: Some("9000".into()),
        country: "BE".into(),
        email: Some("info@voorbeeld.example".into()),
        phone: None,
    }
}

fn buyer() -> UblParty {
    UblParty {
        name: "Klant & Co NV".into(),
        endpoint: Some(("0208".into(), "0876543270".into())),
        vat_number: Some("BE0876543270".into()),
        legal_id: Some(("0208".into(), "0876543270".into())),
        registration_number: None,
        street: Some("Havenlaan 5".into()),
        additional_street: Some("bus 2".into()),
        city: Some("Antwerpen".into()),
        postal_code: Some("2000".into()),
        country: "BE".into(),
        email: None,
        phone: None,
    }
}

fn line(
    id: &str,
    qty: &str,
    price: &str,
    net: &str,
    category: &str,
    rate: Option<&str>,
) -> UblLine {
    UblLine {
        id: id.into(),
        description: format!("Item {id}"),
        quantity: d(qty),
        unit_price: d(price),
        net: d(net),
        category: category.into(),
        rate: rate.map(d),
    }
}

/// Domestic invoice: 21 % with a discount line and 6 %.
pub fn domestic() -> UblDocument {
    UblDocument {
        kind: UblKind::Invoice,
        number: "2027/00012".into(),
        issue_date: "2027-03-01".parse().unwrap(),
        due_date: Some("2027-03-31".parse().unwrap()),
        currency: "EUR".into(),
        note: Some("Thank you".into()),
        buyer_reference: "2027/00012".into(),
        preceding_invoice: None,
        seller: seller(),
        buyer: buyer(),
        iban: Some("BE68539007547034".into()),
        bic: Some("GKCCBEBB".into()),
        payment_reference: Some("+++202/7000/01214+++".into()),
        lines: vec![
            line("1", "3", "33.3333", "90.00", "S", Some("21")),
            line("2", "2", "50", "100.00", "S", Some("21")),
            line("3", "1", "40", "40.00", "S", Some("6")),
        ],
        vat: vec![
            UblVat {
                category: "S".into(),
                rate: Some(d("21")),
                base: d("190.00"),
                vat: d("39.90"),
                exemption_code: None,
                exemption_reason: None,
            },
            UblVat {
                category: "S".into(),
                rate: Some(d("6")),
                base: d("40.00"),
                vat: d("2.40"),
                exemption_code: None,
                exemption_reason: None,
            },
        ],
        total_net: d("230.00"),
        total_vat: d("42.30"),
        total: d("272.30"),
        pdf: Some(("2027-00012.pdf".into(), b"%PDF-1.4 test".to_vec())),
    }
}

fn reverse_charge(category: &str, code: &str) -> UblDocument {
    let mut doc = domestic();
    doc.buyer.country = "DE".into();
    doc.buyer.vat_number = Some("DE123456789".into());
    doc.buyer.endpoint = Some(("9930".into(), "DE123456789".into()));
    doc.buyer.legal_id = None;
    doc.lines = vec![line("1", "2", "50", "100.00", category, Some("0"))];
    doc.vat = vec![UblVat {
        category: category.into(),
        rate: Some(d("0")),
        base: d("100.00"),
        vat: d("0.00"),
        exemption_code: Some(code.into()),
        exemption_reason: Some("Exempt".into()),
    }];
    doc.total_net = d("100.00");
    doc.total_vat = d("0.00");
    doc.total = d("100.00");
    doc
}

/// Everything outside the scope of VAT (O): no VAT identifiers.
fn outside_scope() -> UblDocument {
    let mut doc = reverse_charge("O", "VATEX-EU-O");
    doc.lines[0].rate = None;
    doc.vat[0].rate = None;
    doc.seller.vat_number = None;
    doc.buyer.vat_number = None;
    doc
}

/// Text of the first element with this local name.
fn first(xml: &str, name: &str) -> Option<String> {
    let doc = Document::parse(xml).unwrap();
    doc.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == name)
        .and_then(|n| n.text().map(str::to_string))
}

fn count(xml: &str, name: &str) -> usize {
    let doc = Document::parse(xml).unwrap();
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == name)
        .count()
}

#[test]
fn test_domestic_invoice_is_consistent_and_complete() {
    let doc = domestic();
    assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    let xml = write(&doc);
    // Well-formed, the right root and the BIS identifiers.
    let parsed = Document::parse(&xml).unwrap();
    assert_eq!(parsed.root_element().tag_name().name(), "Invoice");
    assert_eq!(first(&xml, "CustomizationID").unwrap(), CUSTOMIZATION_ID);
    assert_eq!(first(&xml, "ProfileID").unwrap(), PROFILE_ID);
    assert_eq!(first(&xml, "InvoiceTypeCode").unwrap(), "380");
    // PEPPOL-EN16931-R003: buyer reference.
    assert_eq!(first(&xml, "BuyerReference").unwrap(), "2027/00012");
    // R010/R020: both endpoints.
    assert_eq!(count(&xml, "EndpointID"), 2);
    // Escaping.
    assert!(xml.contains("Klant &amp; Co NV"));
    // BR-LIN-04: 3 × 33.3333 = 100.00 gross, 10.00 allowance, 90.00 net.
    assert!(xml.contains("<cbc:ChargeIndicator>false</cbc:ChargeIndicator>"));
    assert!(xml.contains("<cbc:Amount currencyID=\"EUR\">10.00</cbc:Amount>"));
    // One subtotal per rate, money with two decimals.
    assert_eq!(count(&xml, "TaxSubtotal"), 2);
    assert!(xml.contains("<cbc:TaxAmount currencyID=\"EUR\">42.30</cbc:TaxAmount>"));
    assert!(xml.contains("<cbc:PayableAmount currencyID=\"EUR\">272.30</cbc:PayableAmount>"));
    // Embedded PDF and the payment reference.
    assert_eq!(count(&xml, "EmbeddedDocumentBinaryObject"), 1);
    assert_eq!(first(&xml, "PaymentID").unwrap(), "+++202/7000/01214+++");
    // Element order of BIS 3: the supplier before the customer, totals
    // before the lines.
    let supplier = xml.find("AccountingSupplierParty").unwrap();
    let customer = xml.find("AccountingCustomerParty").unwrap();
    let totals = xml.find("LegalMonetaryTotal").unwrap();
    let first_line = xml.find("cac:InvoiceLine").unwrap();
    assert!(supplier < customer && customer < totals && totals < first_line);
}

#[test]
fn test_round_trip_through_the_reader() {
    let doc = domestic();
    let back = read(&write(&doc)).unwrap();
    assert_eq!(back.kind, UblKind::Invoice);
    assert_eq!(back.number, "2027/00012");
    assert_eq!(back.seller.vat_number.as_deref(), Some("BE0123456749"));
    assert_eq!(
        back.seller.endpoint,
        Some(("0208".into(), "0123456749".into()))
    );
    assert_eq!(back.iban.as_deref(), Some("BE68539007547034"));
    assert_eq!(back.lines.len(), 3);
    // The discounted line gets the net price.
    assert_eq!(back.lines[0].unit_price, d("30.0000"));
    assert_eq!(back.lines[0].net, d("90.00"));
    assert_eq!(back.total_net, d("230.00"));
    assert_eq!(back.total_vat, d("42.30"));
    assert_eq!(back.payable, d("272.30"));
    assert_eq!(back.attachments[0].data, b"%PDF-1.4 test".to_vec());
    assert_eq!(back.vat.len(), 2);
}

#[test]
fn test_intra_community_supply_has_delivery_and_exemption() {
    let doc = reverse_charge("K", "VATEX-EU-IC");
    assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    let xml = write(&doc);
    assert_eq!(
        first(&xml, "TaxExemptionReasonCode").unwrap(),
        "VATEX-EU-IC"
    );
    assert_eq!(first(&xml, "ActualDeliveryDate").unwrap(), "2027-03-01");
    assert_eq!(count(&xml, "Delivery"), 1);
    assert_eq!(first(&xml, "EndpointID").unwrap(), "0123456749");
}

#[test]
fn test_reverse_charge_needs_buyer_vat_and_reason() {
    let mut doc = reverse_charge("AE", "VATEX-EU-AE");
    assert!(check(&doc).is_empty());
    doc.buyer.vat_number = None;
    doc.vat[0].exemption_code = None;
    doc.vat[0].exemption_reason = None;
    let errors = check(&doc);
    assert_eq!(errors["buyer_vat_number"], checks::BUYER_VAT_REQUIRED);
    assert_eq!(errors["exemption_reason"], checks::EXEMPTION_REASON_MISSING);
}

#[test]
fn test_export_outside_the_eu() {
    let mut doc = reverse_charge("G", "VATEX-EU-G");
    doc.buyer.country = "US".into();
    doc.buyer.vat_number = None;
    assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    assert_eq!(count(&write(&doc), "Delivery"), 0);
}

#[test]
fn test_credit_note() {
    let mut doc = domestic();
    doc.kind = UblKind::CreditNote;
    doc.number = "2027/00013".into();
    assert_eq!(
        check(&doc)["credited_invoice"],
        checks::CREDITED_INVOICE_MISSING
    );
    doc.preceding_invoice = Some(("2027/00012".into(), Some("2027-03-01".parse().unwrap())));
    assert!(check(&doc).is_empty());
    let xml = write(&doc);
    let parsed = Document::parse(&xml).unwrap();
    assert_eq!(parsed.root_element().tag_name().name(), "CreditNote");
    assert_eq!(first(&xml, "CreditNoteTypeCode").unwrap(), "381");
    assert_eq!(count(&xml, "DueDate"), 0);
    assert_eq!(count(&xml, "CreditNoteLine"), 3);
    assert_eq!(count(&xml, "CreditedQuantity"), 3);
    let back = read(&xml).unwrap();
    assert_eq!(back.kind, UblKind::CreditNote);
    assert_eq!(back.preceding_invoice.as_deref(), Some("2027/00012"));
}

#[test]
fn test_negative_price_moves_its_sign_to_the_quantity() {
    let mut doc = domestic();
    doc.lines
        .push(line("4", "1", "-10", "-10.00", "S", Some("21")));
    doc.vat[0].base = d("180.00");
    doc.vat[0].vat = d("37.80");
    doc.total_net = d("220.00");
    doc.total_vat = d("40.20");
    doc.total = d("260.20");
    assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    let xml = write(&doc);
    assert!(xml.contains("<cbc:InvoicedQuantity unitCode=\"C62\">-1</cbc:InvoicedQuantity>"));
    assert!(xml.contains("<cbc:PriceAmount currencyID=\"EUR\">10</cbc:PriceAmount>"));
    assert!(!xml.contains("PriceAmount currencyID=\"EUR\">-"));
}

#[test]
fn test_checks_find_missing_and_inconsistent_data() {
    let mut doc = domestic();
    doc.seller.street = None;
    doc.seller.vat_number = None;
    doc.buyer.endpoint = None;
    doc.lines[0].category = String::new();
    doc.total = d("999.00");
    let errors = check(&doc);
    assert_eq!(errors["seller_address"], checks::SELLER_ADDRESS_MISSING);
    assert_eq!(errors["seller_vat_number"], checks::SELLER_VAT_MISSING);
    assert_eq!(errors["buyer_peppol_id"], checks::BUYER_ID_MISSING);
    assert_eq!(errors["tax_category"], checks::TAX_CATEGORY_MISSING);
    assert_eq!(errors["totals"], checks::TOTALS_MISMATCH);

    // VAT not equal to base × rate (BR-CO-17).
    let mut doc = domestic();
    doc.vat[1].vat = d("3.40");
    doc.total_vat = d("43.30");
    doc.total = d("273.30");
    assert_eq!(check(&doc)["totals"], checks::TOTALS_MISMATCH);

    // O is not mixed with other categories.
    let mut doc = domestic();
    doc.lines[2].category = "O".into();
    doc.lines[2].rate = None;
    doc.vat[1] = UblVat {
        category: "O".into(),
        rate: None,
        base: d("40.00"),
        vat: d("0.00"),
        exemption_code: Some("VATEX-EU-O".into()),
        exemption_reason: None,
    };
    doc.total_vat = d("39.90");
    doc.total = d("269.90");
    assert_eq!(check(&doc)["tax_category"], checks::NOT_ONLY_O);
}

/// An invoice in the style another access point would deliver: other
/// prefixes, a base quantity, a line allowance, two notes.
pub(super) const FOREIGN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ubl:Invoice xmlns:ubl="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
  xmlns:a="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
  xmlns:b="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <b:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0</b:CustomizationID>
  <b:ProfileID>urn:fdc:peppol.eu:2017:poacc:billing:01:1.0</b:ProfileID>
  <b:ID>INV-778</b:ID>
  <b:IssueDate>2027-02-10</b:IssueDate>
  <b:DueDate>2027-03-12</b:DueDate>
  <b:InvoiceTypeCode>380</b:InvoiceTypeCode>
  <b:Note>Order 55</b:Note>
  <b:Note>Delivered in two parts</b:Note>
  <b:DocumentCurrencyCode>EUR</b:DocumentCurrencyCode>
  <b:BuyerReference>REF-1</b:BuyerReference>
  <a:AdditionalDocumentReference>
    <b:ID>INV-778</b:ID>
    <a:Attachment><b:EmbeddedDocumentBinaryObject mimeCode="application/pdf" filename="INV-778.pdf">JVBERi0xLjQ=</b:EmbeddedDocumentBinaryObject></a:Attachment>
  </a:AdditionalDocumentReference>
  <a:AccountingSupplierParty><a:Party>
    <b:EndpointID schemeID="0208">0987654321</b:EndpointID>
    <a:PartyName><b:Name>Leverancier Voorbeeld</b:Name></a:PartyName>
    <a:PostalAddress><b:StreetName>Kaai 7</b:StreetName><b:CityName>Brugge</b:CityName><b:PostalZone>8000</b:PostalZone><a:Country><b:IdentificationCode>BE</b:IdentificationCode></a:Country></a:PostalAddress>
    <a:PartyTaxScheme><b:CompanyID>BE0987654321</b:CompanyID><a:TaxScheme><b:ID>VAT</b:ID></a:TaxScheme></a:PartyTaxScheme>
    <a:PartyLegalEntity><b:RegistrationName>Leverancier Voorbeeld BV</b:RegistrationName><b:CompanyID schemeID="0208">0987654321</b:CompanyID></a:PartyLegalEntity>
    <a:Contact><b:ElectronicMail>facturen@leverancier.example</b:ElectronicMail></a:Contact>
  </a:Party></a:AccountingSupplierParty>
  <a:AccountingCustomerParty><a:Party>
    <b:EndpointID schemeID="0208">0123456749</b:EndpointID>
    <a:PostalAddress><a:Country><b:IdentificationCode>BE</b:IdentificationCode></a:Country></a:PostalAddress>
    <a:PartyLegalEntity><b:RegistrationName>Voorbeeld BV</b:RegistrationName></a:PartyLegalEntity>
  </a:Party></a:AccountingCustomerParty>
  <a:PaymentMeans>
    <b:PaymentMeansCode>58</b:PaymentMeansCode>
    <b:PaymentID>+++090/9337/55493+++</b:PaymentID>
    <a:PayeeFinancialAccount><b:ID>BE62510007547061</b:ID></a:PayeeFinancialAccount>
  </a:PaymentMeans>
  <a:TaxTotal>
    <b:TaxAmount currencyID="EUR">25.20</b:TaxAmount>
    <a:TaxSubtotal>
      <b:TaxableAmount currencyID="EUR">120.00</b:TaxableAmount>
      <b:TaxAmount currencyID="EUR">25.20</b:TaxAmount>
      <a:TaxCategory><b:ID>S</b:ID><b:Percent>21</b:Percent><a:TaxScheme><b:ID>VAT</b:ID></a:TaxScheme></a:TaxCategory>
    </a:TaxSubtotal>
  </a:TaxTotal>
  <a:LegalMonetaryTotal>
    <b:LineExtensionAmount currencyID="EUR">120.00</b:LineExtensionAmount>
    <b:TaxExclusiveAmount currencyID="EUR">120.00</b:TaxExclusiveAmount>
    <b:TaxInclusiveAmount currencyID="EUR">145.20</b:TaxInclusiveAmount>
    <b:PayableAmount currencyID="EUR">145.20</b:PayableAmount>
  </a:LegalMonetaryTotal>
  <a:InvoiceLine>
    <b:ID>1</b:ID>
    <b:InvoicedQuantity unitCode="H87">10</b:InvoicedQuantity>
    <b:LineExtensionAmount currencyID="EUR">100.00</b:LineExtensionAmount>
    <a:Item><b:Name>Filters</b:Name><a:ClassifiedTaxCategory><b:ID>S</b:ID><b:Percent>21</b:Percent><a:TaxScheme><b:ID>VAT</b:ID></a:TaxScheme></a:ClassifiedTaxCategory></a:Item>
    <a:Price><b:PriceAmount currencyID="EUR">100</b:PriceAmount><b:BaseQuantity unitCode="H87">10</b:BaseQuantity></a:Price>
  </a:InvoiceLine>
  <a:InvoiceLine>
    <b:ID>2</b:ID>
    <b:InvoicedQuantity unitCode="C62">1</b:InvoicedQuantity>
    <b:LineExtensionAmount currencyID="EUR">20.00</b:LineExtensionAmount>
    <a:AllowanceCharge><b:ChargeIndicator>false</b:ChargeIndicator><b:Amount currencyID="EUR">5.00</b:Amount></a:AllowanceCharge>
    <a:Item><b:Name>Transport</b:Name><a:ClassifiedTaxCategory><b:ID>S</b:ID><b:Percent>21</b:Percent><a:TaxScheme><b:ID>VAT</b:ID></a:TaxScheme></a:ClassifiedTaxCategory></a:Item>
    <a:Price><b:PriceAmount currencyID="EUR">25.00</b:PriceAmount></a:Price>
  </a:InvoiceLine>
</ubl:Invoice>"#;

#[test]
fn test_reads_a_foreign_invoice() {
    let doc = read(FOREIGN).unwrap();
    assert_eq!(doc.number, "INV-778");
    assert_eq!(doc.due_date, Some("2027-03-12".parse().unwrap()));
    assert_eq!(
        doc.note.as_deref(),
        Some("Order 55\nDelivered in two parts")
    );
    assert_eq!(doc.seller.name, "Leverancier Voorbeeld BV");
    assert_eq!(doc.seller.street.as_deref(), Some("Kaai 7"));
    assert_eq!(
        doc.seller.legal_id,
        Some(("0208".into(), "0987654321".into()))
    );
    assert_eq!(doc.iban.as_deref(), Some("BE62510007547061"));
    assert_eq!(
        doc.payment_reference.as_deref(),
        Some("+++090/9337/55493+++")
    );
    // Base quantity: 100 per 10 = 10 each; allowance: 20 net for 1.
    assert_eq!(doc.lines[0].unit_price, d("10"));
    assert_eq!(doc.lines[1].unit_price, d("20.0000"));
    assert_eq!(doc.lines[1].rate, Some(d("21")));
    assert_eq!(doc.vat[0].vat, d("25.20"));
    assert_eq!(doc.payable, d("145.20"));
    assert_eq!(doc.attachments[0].file_name, "INV-778.pdf");
    assert_eq!(doc.attachments[0].data, b"%PDF-1.4".to_vec());
}

#[test]
fn test_reader_refuses_other_documents() {
    assert!(read("<Order/>").is_err());
    assert!(read("not xml").is_err());
    assert!(
        read(&FOREIGN.replace("<b:ID>INV-778</b:ID>\n  <b:IssueDate>", "<b:IssueDate>")).is_err()
    );
}

// ---- From a stored invoice to UBL, and from a received document to a draft.

use super::build::{Extras, TaxFacts, build_document, import_lines, match_tax};
use super::engine::import_draft;
use super::identifiers::Participant;
use super::model::PeppolDocument;
use crate::tenant::invoices::model::tests::test_invoice;
use crate::tenant::sales::model::{SalesLineView, VatBreakdownView};
use serde_json::json;
use uuid::Uuid;

fn tax(category: &str, rate: Option<&str>, code: Option<&str>) -> TaxFacts {
    TaxFacts {
        id: Uuid::now_v7(),
        category: Some(category.into()),
        rate: rate.map(d),
        exemption_reason_code: code.map(str::to_string),
        legal_text: code.map(|_| "Vrijgesteld, art. 39bis W.btw".to_string()),
        country_code: Some("BE".into()),
        is_default: false,
        usable: true,
    }
}

fn sales_line(no: i32, tax: &TaxFacts, qty: &str, price: &str, net: &str) -> SalesLineView {
    SalesLineView {
        id: Uuid::now_v7(),
        line_no: no,
        product_id: None,
        service_id: None,
        description: format!("Item {no}"),
        quantity: d(qty),
        unit_price: d(price),
        discount_type: "none".into(),
        discount_value: d("0"),
        tax_id: tax.id,
        tax_label: "tax".into(),
        vat_rate: tax.rate.clone(),
        net: d(net),
        unit_price_incl: d(price),
        discount_value_incl: d("0"),
        net_incl: d(net),
    }
}

fn breakdown(tax: &TaxFacts, base: &str, vat: &str) -> VatBreakdownView {
    VatBreakdownView {
        tax_id: tax.id,
        description: "tax".into(),
        rate: tax.rate.clone(),
        base: d(base),
        vat: d(vat),
        legal_text: tax.legal_text.clone().unwrap_or_default(),
    }
}

fn seller_copy(with_parts: bool) -> serde_json::Value {
    let mut copy = json!({
        "name": "Voorbeeld BV", "vat_number": "BE 0123.456.749",
        "email": "info@voorbeeld.example", "iban": "BE68539007547034", "bic": "GKCCBEBB",
        "address": "Voorbeeldstraat 1, BE-9000 Gent",
    });
    if with_parts {
        copy["address_parts"] = json!({"street": "Voorbeeldstraat 1", "additional": "",
            "postal_code": "9000", "city": "Gent", "country_code": "BE"});
    }
    copy
}

fn customer_copy() -> serde_json::Value {
    json!({"name": "Klant & Co NV", "customer_type": "legal", "vat_number": "BE0876543270",
        "address": "Havenlaan 5, BE-2000 Antwerpen",
        "address_parts": {"street": "Havenlaan 5", "additional": "bus 2", "postal_code": "2000",
            "city": "Antwerpen", "country_code": "BE"}})
}

#[test]
fn test_invoice_becomes_a_complete_ubl_document() {
    let s21 = tax("S", Some("21"), None);
    let s6 = tax("S", Some("6"), None);
    let mut full = test_invoice("invoice", "final");
    full.lines = vec![
        sales_line(1, &s21, "2", "50", "90.00"),
        sales_line(2, &s21, "1", "10", "10.00"),
        sales_line(3, &s6, "4", "2.5", "10.00"),
    ];
    full.vat_breakdown = vec![
        breakdown(&s21, "100.00", "21.00"),
        breakdown(&s6, "10.00", "0.60"),
    ];
    full.invoice.total_net = d("110.00");
    full.invoice.total_vat = d("21.60");
    full.invoice.total = d("131.60");
    full.seller_copy = Some(seller_copy(false));
    full.customer_copy = Some(customer_copy());
    let current = json!({"street": "Voorbeeldstraat 1", "postal_code": "9000", "city": "Gent",
        "country_code": "BE"});
    let recipient = Participant::parse("0208:0876543270").unwrap();
    let taxes = vec![s21, s6];
    let doc = build_document(
        &full,
        Extras {
            taxes: &taxes,
            credited_date: None,
            seller_parts: Some(&current),
            buyer_parts: None,
            recipient: Some(&recipient),
            pdf: Some(("invoice-2027-00001.pdf".into(), b"%PDF-1.4".to_vec())),
        },
    );
    assert_eq!(check(&doc), serde_json::Map::new());
    // The old copy without parts takes the current address.
    assert_eq!(doc.seller.street.as_deref(), Some("Voorbeeldstraat 1"));
    assert_eq!(
        doc.seller.endpoint,
        Some(("0208".into(), "0123456749".into()))
    );
    assert_eq!(doc.seller.vat_number.as_deref(), Some("BE0123456749"));
    assert_eq!(doc.buyer.additional_street.as_deref(), Some("bus 2"));
    assert_eq!(doc.vat.len(), 2);
    assert_eq!(
        doc.payment_reference.as_deref(),
        Some("+++202/7000/00122+++")
    );
    let xml = write(&doc);
    let back = read(&xml).unwrap();
    assert_eq!(back.number, "2027/00001");
    assert_eq!(back.payable, d("131.60"));
    assert_eq!(back.attachments.len(), 1);
}

#[test]
fn test_credit_note_with_exemption_and_missing_category() {
    let k = tax("K", Some("0"), Some("VATEX-EU-IC"));
    let mut full = test_invoice("credit_note", "final");
    full.invoice.credited_invoice_display_number = Some("2027/00001".into());
    full.lines = vec![sales_line(1, &k, "1", "100", "100.00")];
    full.vat_breakdown = vec![breakdown(&k, "100.00", "0.00")];
    full.invoice.total_vat = d("0");
    full.invoice.total = d("100");
    full.seller_copy = Some(seller_copy(true));
    full.customer_copy = Some(customer_copy());
    let recipient = Participant::parse("0208:0876543270").unwrap();
    let taxes = vec![k.clone()];
    let doc = build_document(
        &full,
        Extras {
            taxes: &taxes,
            credited_date: Some("2027-01-10".parse().unwrap()),
            seller_parts: None,
            buyer_parts: None,
            recipient: Some(&recipient),
            pdf: None,
        },
    );
    assert_eq!(doc.kind, UblKind::CreditNote);
    assert_eq!(doc.vat[0].exemption_code.as_deref(), Some("VATEX-EU-IC"));
    assert_eq!(check(&doc), serde_json::Map::new());
    // A tax without a category is refused before sending.
    let doc = build_document(
        &full,
        Extras {
            taxes: &[],
            credited_date: None,
            seller_parts: None,
            buyer_parts: None,
            recipient: None,
            pdf: None,
        },
    );
    let errors = check(&doc);
    assert_eq!(errors["tax_category"], checks::TAX_CATEGORY_MISSING);
    assert_eq!(errors["buyer_peppol_id"], checks::BUYER_ID_MISSING);
}

#[test]
fn test_received_invoice_becomes_draft_lines() {
    let doc = read(FOREIGN).unwrap();
    let mut s21 = tax("S", Some("21"), None);
    let other = tax("S", Some("21.00"), None);
    s21.is_default = true;
    let taxes = vec![other, s21.clone(), tax("S", Some("6"), None)];
    assert_eq!(match_tax(&taxes, "S", Some(&d("21")), "BE"), Some(s21.id));
    assert_eq!(match_tax(&taxes, "S", Some(&d("12")), "BE"), None);
    let lines = import_lines(&doc, &taxes, "BE").unwrap();
    assert_eq!(lines.len(), doc.lines.len());
    assert!(lines.iter().all(|l| l.tax_id == s21.id));
    assert_eq!(lines[1].unit_price, d("20.0000"));
    // No 21 % rate: the reason names it.
    let reason = import_lines(&doc, &taxes[2..], "BE").unwrap_err();
    assert_eq!(reason, super::build::IMPORT_NO_TAX.replace("{0}", "S 21%"));
    // The draft: supplier identified by its Peppol id and its VAT number.
    let stored = PeppolDocument {
        id: Uuid::now_v7(),
        direction: "in".into(),
        document_type: "invoice".into(),
        invoice_id: None,
        purchase_invoice_id: None,
        provider: "local".into(),
        provider_document_id: Some("doc-1".into()),
        counterparty_id: Some("0208:0987654321".into()),
        status: "received".into(),
        errors: json!([]),
        import_error: None,
        xml: FOREIGN.into(),
        created_at: *crate::common::TEST_TIME,
    };
    let draft = import_draft(&doc, &stored, lines);
    assert_eq!(draft.supplier.peppol_id.as_deref(), Some("0208:0987654321"));
    assert_eq!(draft.supplier.vat_numbers, vec!["BE0987654321".to_string()]);
    assert_eq!(draft.supplier_number, "INV-778");
    assert!(!draft.reverse_charge);
    assert_eq!(draft.due_date, "2027-03-12".parse().unwrap());
    let names: Vec<&str> = draft
        .files
        .iter()
        .map(|f| f.content_type.as_str())
        .collect();
    assert_eq!(names, vec!["application/pdf", "application/xml"]);
    assert!(draft.notes.contains("Order 55"));
}

#[test]
fn test_received_reverse_charge_uses_the_standard_rate() {
    // An intra-Community supply received from a German supplier: K at 0 %
    // on one line, a stray 21 % on the other; both get the standard rate.
    let mut doc = read(&write(&reverse_charge("K", "VATEX-EU-IC"))).unwrap();
    let mut second = doc.lines[0].clone();
    second.rate = Some(d("21"));
    second.category = "AE".into();
    doc.lines.push(second);
    let s6 = tax("S", Some("6"), None);
    let mut s21 = tax("S", Some("21"), None);
    s21.is_default = true;
    let k0 = tax("K", Some("0"), Some("VATEX-EU-IC"));
    let taxes = vec![s6.clone(), k0, s21.clone()];
    let lines = import_lines(&doc, &taxes, "BE").unwrap();
    assert!(lines.iter().all(|l| l.tax_id == s21.id));
    assert!(super::build::is_reverse_charge(&doc));
    // Without a default: the highest S rate of the own country.
    let mut s21_plain = s21.clone();
    s21_plain.is_default = false;
    let taxes = vec![s6.clone(), s21_plain.clone()];
    assert_eq!(super::build::standard_tax(&taxes, "BE"), Some(s21_plain.id));
    // No S rate at all: waits in the inbox with the reason.
    let reason = import_lines(&doc, &[], "BE").unwrap_err();
    assert_eq!(reason, super::build::IMPORT_NO_TAX.replace("{0}", "S"));
}

/// Writes the UBL of each fixture to `$PEPPOL_FIXTURES_DIR` for an outside
/// validator (EN 16931 and Peppol schematron). Run by hand:
/// `PEPPOL_FIXTURES_DIR=/some/dir cargo test --lib write_fixtures -- --ignored`.
#[test]
#[ignore]
fn write_fixtures() {
    let dir = std::path::PathBuf::from(std::env::var("PEPPOL_FIXTURES_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut be_21 = domestic();
    be_21.lines.truncate(2);
    be_21.vat.truncate(1);
    be_21.total_net = d("190.00");
    be_21.total_vat = d("39.90");
    be_21.total = d("229.90");
    let mut export = reverse_charge("G", "VATEX-EU-G");
    export.buyer.country = "US".into();
    export.buyer.vat_number = None;
    let mut credit = domestic();
    credit.kind = UblKind::CreditNote;
    credit.number = "2027/00013".into();
    credit.preceding_invoice = Some(("2027/00012".into(), Some("2027-03-01".parse().unwrap())));
    let fixtures = [
        ("be-domestic-21", be_21),
        ("be-mixed-rates", domestic()),
        ("intra-eu-ae", reverse_charge("AE", "VATEX-EU-AE")),
        ("intra-eu-k", reverse_charge("K", "VATEX-EU-IC")),
        ("export-g", export),
        ("credit-note", credit.clone()),
        ("credit-note-no-iban", {
            let mut c = credit;
            c.iban = None;
            c.bic = None;
            c
        }),
        ("outside-scope-o", outside_scope()),
    ];
    for (name, doc) in fixtures {
        assert!(check(&doc).is_empty(), "{name}: {:?}", check(&doc));
        std::fs::write(dir.join(format!("{name}.xml")), write(&doc)).unwrap();
    }
}

#[test]
fn test_outside_scope_has_no_vat_identifiers() {
    let mut doc = outside_scope();
    assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    doc.seller.vat_number = Some("BE0123456749".into());
    doc.buyer.vat_number = Some("DE123456789".into());
    let xml = write(&doc);
    assert_eq!(count(&xml, "PartyTaxScheme"), 0);
}

#[test]
fn test_payment_means_only_with_an_iban() {
    let mut doc = domestic();
    doc.iban = None;
    assert_eq!(check(&doc)["seller_iban"], checks::SELLER_IBAN_MISSING);
    let mut credit = domestic();
    credit.kind = UblKind::CreditNote;
    credit.preceding_invoice = Some(("2027/00012".into(), None));
    credit.iban = None;
    assert!(check(&credit).is_empty(), "{:?}", check(&credit));
    let xml = write(&credit);
    assert_eq!(count(&xml, "PaymentMeans"), 0);
    assert_eq!(first(&xml, "Note").as_deref(), Some("Thank you"));
    assert_eq!(count(&xml, "PaymentTerms"), 1);
    // With an IBAN: the due date inside the payment means.
    credit.iban = Some("BE68539007547034".into());
    let xml = write(&credit);
    assert_eq!(first(&xml, "PaymentDueDate").as_deref(), Some("2027-03-31"));
    assert_eq!(count(&xml, "PaymentTerms"), 0);
    assert_eq!(
        read(&xml).unwrap().due_date,
        Some("2027-03-31".parse().unwrap())
    );
}

#[test]
fn test_vat_number_gets_its_country_prefix() {
    let s21 = tax("S", Some("21"), None);
    let mut full = test_invoice("invoice", "final");
    full.lines = vec![sales_line(1, &s21, "1", "100", "100.00")];
    full.vat_breakdown = vec![breakdown(&s21, "100.00", "21.00")];
    full.seller_copy = Some(seller_copy(true));
    let mut buyer = customer_copy();
    buyer["vat_number"] = json!("0876.543.270");
    full.customer_copy = Some(buyer.clone());
    let doc = build_document(
        &full,
        Extras {
            taxes: std::slice::from_ref(&s21),
            credited_date: None,
            seller_parts: None,
            buyer_parts: None,
            recipient: None,
            pdf: None,
        },
    );
    assert_eq!(doc.buyer.vat_number.as_deref(), Some("BE0876543270"));
    // Without a country nothing can be added: refused.
    buyer["address_parts"] = json!(null);
    full.customer_copy = Some(buyer);
    let doc = build_document(
        &full,
        Extras {
            taxes: std::slice::from_ref(&s21),
            credited_date: None,
            seller_parts: None,
            buyer_parts: None,
            recipient: None,
            pdf: None,
        },
    );
    assert_eq!(check(&doc)["buyer_vat_number"], checks::VAT_NO_COUNTRY);
}

#[test]
fn test_mixed_reverse_charge_and_tiny_quantities_wait_in_the_inbox() {
    let s21 = tax("S", Some("21"), None);
    let taxes = vec![s21];
    // S and K on one document: reverse charge is per invoice.
    let mut doc = read(&write(&reverse_charge("K", "VATEX-EU-IC"))).unwrap();
    let mut normal = doc.lines[0].clone();
    normal.category = "S".into();
    normal.rate = Some(d("21"));
    doc.lines.push(normal);
    assert_eq!(
        import_lines(&doc, &taxes, "BE").unwrap_err(),
        super::build::IMPORT_MIXED_REVERSE
    );
    // A quantity that rounds to zero is refused before the database sees it.
    let mut doc = read(FOREIGN).unwrap();
    doc.lines[0].quantity = d("0.0004");
    assert_eq!(
        import_lines(&doc, &taxes, "BE").unwrap_err(),
        super::build::IMPORT_LINE_NOT_POSITIVE
    );
}

fn with_document_charge(charge: bool) -> String {
    let element = format!(
        "<a:AllowanceCharge><b:ChargeIndicator>{charge}</b:ChargeIndicator>\
         <b:AllowanceChargeReason>Transport</b:AllowanceChargeReason>\
         <b:Amount currencyID=\"EUR\">15.00</b:Amount>\
         <a:TaxCategory><b:ID>S</b:ID><b:Percent>21</b:Percent>\
         <a:TaxScheme><b:ID>VAT</b:ID></a:TaxScheme></a:TaxCategory></a:AllowanceCharge>\n  <a:TaxTotal>"
    );
    FOREIGN.replacen("<a:TaxTotal>", &element, 1)
}

#[test]
fn test_document_charge_becomes_a_line_and_a_discount_waits() {
    let s21 = tax("S", Some("21"), None);
    let taxes = vec![s21.clone()];
    let doc = read(&with_document_charge(true)).unwrap();
    assert_eq!(doc.charges.len(), 1);
    let lines = import_lines(&doc, &taxes, "BE").unwrap();
    assert_eq!(lines.len(), doc.lines.len() + 1);
    let last = lines.last().unwrap();
    assert_eq!(
        (last.description.as_str(), last.net.clone(), last.tax_id),
        ("Transport", d("15.00"), s21.id)
    );
    let doc = read(&with_document_charge(false)).unwrap();
    assert_eq!(
        import_lines(&doc, &taxes, "BE").unwrap_err(),
        super::build::IMPORT_DOCUMENT_ALLOWANCE
    );
}

#[test]
fn test_dutch_seller_rules() {
    let mut doc = domestic();
    for party in [&mut doc.seller, &mut doc.buyer] {
        party.country = "NL".into();
        party.legal_id = None;
    }
    doc.seller.vat_number = Some("NL123456789B01".into());
    doc.buyer.vat_number = Some("NL987654321B01".into());
    doc.buyer.street = None;
    // Without the unfinished packs, NL has no national rules yet.
    assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    crate::countries::WITH_UNFINISHED.sync_scope(true, || {
        let errors = check(&doc);
        assert_eq!(
            errors["seller_registration_number"],
            checks::SELLER_REGISTRATION_MISSING
        );
        assert_eq!(errors["buyer_address"], checks::BUYER_ADDRESS_MISSING);
        let mut doc = doc.clone();
        doc.seller.legal_id = Some(("0106".into(), "12345678".into()));
        doc.buyer.street = Some("Dorpsstraat 1".into());
        assert!(check(&doc).is_empty(), "{:?}", check(&doc));
        // A foreign buyer: NL-R-004 does not apply.
        doc.buyer.street = None;
        doc.buyer.country = "BE".into();
        doc.buyer.vat_number = Some("BE0123456749".into());
        assert!(check(&doc).is_empty(), "{:?}", check(&doc));
    });
}
