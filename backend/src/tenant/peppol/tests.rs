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
        street: Some("Havenlaan 5".into()),
        additional_street: Some("bus 2".into()),
        city: Some("Antwerpen".into()),
        postal_code: Some("2000".into()),
        country: "BE".into(),
        email: None,
        phone: None,
    }
}

fn line(id: &str, qty: &str, price: &str, net: &str, category: &str, rate: Option<&str>) -> UblLine {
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
    assert_eq!(back.seller.endpoint, Some(("0208".into(), "0123456749".into())));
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
    assert_eq!(first(&xml, "TaxExemptionReasonCode").unwrap(), "VATEX-EU-IC");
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
    doc.lines.push(line("4", "1", "-10", "-10.00", "S", Some("21")));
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
const FOREIGN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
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
    assert_eq!(doc.note.as_deref(), Some("Order 55\nDelivered in two parts"));
    assert_eq!(doc.seller.name, "Leverancier Voorbeeld BV");
    assert_eq!(doc.seller.street.as_deref(), Some("Kaai 7"));
    assert_eq!(doc.seller.legal_id, Some(("0208".into(), "0987654321".into())));
    assert_eq!(doc.iban.as_deref(), Some("BE62510007547061"));
    assert_eq!(doc.payment_reference.as_deref(), Some("+++090/9337/55493+++"));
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
    assert!(read(&FOREIGN.replace("<b:ID>INV-778</b:ID>\n  <b:IssueDate>", "<b:IssueDate>")).is_err());
}
