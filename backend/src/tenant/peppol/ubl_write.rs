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

//! UBL 2.1 writer for Peppol BIS Billing 3.0 invoices and credit notes
//! (EN 16931). The input is plain data, built by the repository from the
//! final document and the copies of seller and customer kept with it.

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::NaiveDate;

pub const CUSTOMIZATION_ID: &str =
    "urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0";
pub const PROFILE_ID: &str = "urn:fdc:peppol.eu:2017:poacc:billing:01:1.0";

/// A seller or buyer.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct UblParty {
    pub name: String,
    /// EAS scheme and value of the electronic address (BT-34 / BT-49).
    pub endpoint: Option<(String, String)>,
    /// With country prefix, e.g. BE0123456749 (BT-31 / BT-48).
    pub vat_number: Option<String>,
    /// Legal registration, e.g. ("0208", "0123456749") (BT-30 / BT-47).
    pub legal_id: Option<(String, String)>,
    pub street: Option<String>,
    pub additional_street: Option<String>,
    pub city: Option<String>,
    pub postal_code: Option<String>,
    /// ISO 3166-1 alpha-2 (BT-40 / BT-55).
    pub country: String,
    pub email: Option<String>,
    pub phone: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UblLine {
    pub id: String,
    pub description: String,
    pub quantity: BigDecimal,
    /// Unit price excluding VAT, before the line discount.
    pub unit_price: BigDecimal,
    /// Line net amount after discount, two decimals.
    pub net: BigDecimal,
    /// S, Z, E, AE, K, G or O.
    pub category: String,
    /// Percentage; None for category O.
    pub rate: Option<BigDecimal>,
}

/// One VAT subtotal (per category and rate).
#[derive(Clone, Debug, PartialEq)]
pub struct UblVat {
    pub category: String,
    pub rate: Option<BigDecimal>,
    pub base: BigDecimal,
    pub vat: BigDecimal,
    pub exemption_code: Option<String>,
    pub exemption_reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UblKind {
    Invoice,
    CreditNote,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UblDocument {
    pub kind: UblKind,
    pub number: String,
    pub issue_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub currency: String,
    pub note: Option<String>,
    /// BT-10; Peppol needs a buyer reference or an order reference.
    pub buyer_reference: String,
    /// Credit note: the invoice it credits (BT-25, BT-26).
    pub preceding_invoice: Option<(String, Option<NaiveDate>)>,
    pub seller: UblParty,
    pub buyer: UblParty,
    pub iban: Option<String>,
    pub bic: Option<String>,
    /// BT-83, e.g. the Belgian structured reference.
    pub payment_reference: Option<String>,
    pub lines: Vec<UblLine>,
    pub vat: Vec<UblVat>,
    pub total_net: BigDecimal,
    pub total_vat: BigDecimal,
    pub total: BigDecimal,
    /// The VAT accounting currency and the VAT total in it (BT-6,
    /// BT-111), when the document is in another currency: the VAT is
    /// declared in the company currency (VAT Directive art. 230).
    pub tax_currency: Option<(String, BigDecimal)>,
    /// The PDF of the document, embedded (BG-24).
    pub pdf: Option<(String, Vec<u8>)>,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Characters XML 1.0 does not allow.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// An amount with exactly two decimals.
pub fn money(value: &BigDecimal) -> String {
    value.with_scale_round(2, RoundingMode::HalfUp).to_string()
}

/// A quantity or price without needless trailing zeros (at least one
/// decimal place is not required).
fn number(value: &BigDecimal) -> String {
    let text = value.normalized().to_string();
    if text.contains('e') || text.contains('E') {
        value.with_scale(6).to_string()
    } else {
        text
    }
}

struct Xml(String);

impl Xml {
    fn open(&mut self, tag: &str) {
        self.0.push('<');
        self.0.push_str(tag);
        self.0.push('>');
    }
    fn close(&mut self, tag: &str) {
        self.0.push_str("</");
        self.0.push_str(tag);
        self.0.push('>');
    }
    fn leaf(&mut self, tag: &str, text: &str) {
        self.leaf_with(tag, &[], text);
    }
    fn leaf_with(&mut self, tag: &str, attributes: &[(&str, &str)], text: &str) {
        self.0.push('<');
        self.0.push_str(tag);
        for (name, value) in attributes {
            self.0.push_str(&format!(" {name}=\"{}\"", escape(value)));
        }
        self.0.push('>');
        self.0.push_str(&escape(text));
        self.close(tag);
    }
    fn amount(&mut self, tag: &str, currency: &str, value: &BigDecimal) {
        self.leaf_with(tag, &[("currencyID", currency)], &money(value));
    }
}

/// `with_vat`: false when every line is outside the scope of VAT (O): then
/// neither party carries a VAT identifier (BR-O-02..04).
fn party(x: &mut Xml, p: &UblParty, with_vat: bool) {
    x.open("cac:Party");
    if let Some((scheme, value)) = &p.endpoint {
        x.leaf_with("cbc:EndpointID", &[("schemeID", scheme)], value);
    }
    x.open("cac:PartyName");
    x.leaf("cbc:Name", &p.name);
    x.close("cac:PartyName");
    x.open("cac:PostalAddress");
    if let Some(street) = &p.street {
        x.leaf("cbc:StreetName", street);
    }
    if let Some(additional) = &p.additional_street {
        x.leaf("cbc:AdditionalStreetName", additional);
    }
    if let Some(city) = &p.city {
        x.leaf("cbc:CityName", city);
    }
    if let Some(postal_code) = &p.postal_code {
        x.leaf("cbc:PostalZone", postal_code);
    }
    x.open("cac:Country");
    x.leaf("cbc:IdentificationCode", &p.country);
    x.close("cac:Country");
    x.close("cac:PostalAddress");
    if let Some(vat) = p.vat_number.as_ref().filter(|_| with_vat) {
        x.open("cac:PartyTaxScheme");
        x.leaf("cbc:CompanyID", vat);
        x.open("cac:TaxScheme");
        x.leaf("cbc:ID", "VAT");
        x.close("cac:TaxScheme");
        x.close("cac:PartyTaxScheme");
    }
    x.open("cac:PartyLegalEntity");
    x.leaf("cbc:RegistrationName", &p.name);
    if let Some((scheme, value)) = &p.legal_id {
        x.leaf_with("cbc:CompanyID", &[("schemeID", scheme)], value);
    }
    x.close("cac:PartyLegalEntity");
    if p.email.is_some() || p.phone.is_some() {
        x.open("cac:Contact");
        if let Some(phone) = &p.phone {
            x.leaf("cbc:Telephone", phone);
        }
        if let Some(email) = &p.email {
            x.leaf("cbc:ElectronicMail", email);
        }
        x.close("cac:Contact");
    }
    x.close("cac:Party");
}

fn tax_category(x: &mut Xml, tag: &str, category: &str, rate: Option<&BigDecimal>) {
    x.open(tag);
    x.leaf("cbc:ID", category);
    if category != "O" {
        let rate = rate.cloned().unwrap_or_else(BigDecimal::zero);
        x.leaf("cbc:Percent", &number(&rate));
    }
}

/// Every VAT subtotal is outside the scope of VAT (category O).
pub fn only_o(doc: &UblDocument) -> bool {
    !doc.vat.is_empty() && doc.vat.iter().all(|v| v.category == "O")
}

/// `qty × price`, rounded to cents: the gross line amount.
pub fn gross(line: &UblLine) -> BigDecimal {
    (&line.quantity * &line.unit_price).with_scale_round(2, RoundingMode::HalfUp)
}

/// The UBL document as text.
pub fn write(doc: &UblDocument) -> String {
    let (root, namespace, line_tag, quantity_tag) = match doc.kind {
        UblKind::Invoice => (
            "Invoice",
            "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2",
            "cac:InvoiceLine",
            "cbc:InvoicedQuantity",
        ),
        UblKind::CreditNote => (
            "CreditNote",
            "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2",
            "cac:CreditNoteLine",
            "cbc:CreditedQuantity",
        ),
    };
    let cur = doc.currency.as_str();
    let mut x = Xml(String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
    x.0.push_str(&format!(
        "<{root} xmlns=\"{namespace}\" \
         xmlns:cac=\"urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2\" \
         xmlns:cbc=\"urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2\">"
    ));
    x.leaf("cbc:CustomizationID", CUSTOMIZATION_ID);
    x.leaf("cbc:ProfileID", PROFILE_ID);
    x.leaf("cbc:ID", &doc.number);
    x.leaf("cbc:IssueDate", &doc.issue_date.to_string());
    match doc.kind {
        UblKind::Invoice => {
            if let Some(due) = doc.due_date {
                x.leaf("cbc:DueDate", &due.to_string());
            }
            x.leaf("cbc:InvoiceTypeCode", "380");
        }
        UblKind::CreditNote => x.leaf("cbc:CreditNoteTypeCode", "381"),
    }
    if let Some(note) = doc.note.as_deref().filter(|n| !n.trim().is_empty()) {
        x.leaf("cbc:Note", note);
    }
    x.leaf("cbc:DocumentCurrencyCode", cur);
    // BR-53: with a tax currency, a second TaxTotal gives the VAT in it.
    let tax_currency = doc.tax_currency.as_ref().filter(|(code, _)| code != cur);
    if let Some((code, _)) = tax_currency {
        x.leaf("cbc:TaxCurrencyCode", code);
    }
    x.leaf("cbc:BuyerReference", &doc.buyer_reference);
    if let Some((number, date)) = &doc.preceding_invoice {
        x.open("cac:BillingReference");
        x.open("cac:InvoiceDocumentReference");
        x.leaf("cbc:ID", number);
        if let Some(date) = date {
            x.leaf("cbc:IssueDate", &date.to_string());
        }
        x.close("cac:InvoiceDocumentReference");
        x.close("cac:BillingReference");
    }
    if let Some((file_name, pdf)) = &doc.pdf {
        use base64::Engine;
        x.open("cac:AdditionalDocumentReference");
        x.leaf("cbc:ID", &doc.number);
        x.open("cac:Attachment");
        x.leaf_with(
            "cbc:EmbeddedDocumentBinaryObject",
            &[("mimeCode", "application/pdf"), ("filename", file_name)],
            &base64::engine::general_purpose::STANDARD.encode(pdf),
        );
        x.close("cac:Attachment");
        x.close("cac:AdditionalDocumentReference");
    }
    x.open("cac:AccountingSupplierParty");
    party(&mut x, &doc.seller, !only_o(doc));
    x.close("cac:AccountingSupplierParty");
    x.open("cac:AccountingCustomerParty");
    party(&mut x, &doc.buyer, !only_o(doc));
    x.close("cac:AccountingCustomerParty");
    // Intra-Community supply: delivery date and country (BR-IC-11/12).
    if doc.vat.iter().any(|v| v.category == "K") {
        x.open("cac:Delivery");
        x.leaf("cbc:ActualDeliveryDate", &doc.issue_date.to_string());
        x.open("cac:DeliveryLocation");
        x.open("cac:Address");
        x.open("cac:Country");
        x.leaf("cbc:IdentificationCode", &doc.buyer.country);
        x.close("cac:Country");
        x.close("cac:Address");
        x.close("cac:DeliveryLocation");
        x.close("cac:Delivery");
    }
    // Credit transfer to the seller's account; without an IBAN there are no
    // payment means (a credit note may have none).
    if let Some(iban) = &doc.iban {
        x.open("cac:PaymentMeans");
        x.leaf("cbc:PaymentMeansCode", "30");
        // A credit note has no DueDate of its own (BT-9, BR-CO-25).
        if doc.kind == UblKind::CreditNote
            && let Some(due) = doc.due_date
        {
            x.leaf("cbc:PaymentDueDate", &due.to_string());
        }
        if let Some(reference) = &doc.payment_reference {
            x.leaf("cbc:PaymentID", reference);
        }
        x.open("cac:PayeeFinancialAccount");
        x.leaf("cbc:ID", iban);
        if let Some(bic) = doc.bic.as_deref().filter(|b| !b.is_empty()) {
            x.open("cac:FinancialInstitutionBranch");
            x.leaf("cbc:ID", bic);
            x.close("cac:FinancialInstitutionBranch");
        }
        x.close("cac:PayeeFinancialAccount");
        x.close("cac:PaymentMeans");
    } else if doc.kind == UblKind::CreditNote
        && let Some(due) = doc.due_date
    {
        // BR-CO-25 without payment means: the terms as a note (BT-20).
        x.open("cac:PaymentTerms");
        x.leaf("cbc:Note", &format!("Due date: {due}"));
        x.close("cac:PaymentTerms");
    }
    x.open("cac:TaxTotal");
    x.amount("cbc:TaxAmount", cur, &doc.total_vat);
    for vat in &doc.vat {
        x.open("cac:TaxSubtotal");
        x.amount("cbc:TaxableAmount", cur, &vat.base);
        x.amount("cbc:TaxAmount", cur, &vat.vat);
        tax_category(&mut x, "cac:TaxCategory", &vat.category, vat.rate.as_ref());
        if !matches!(vat.category.as_str(), "S" | "Z") {
            if let Some(code) = &vat.exemption_code {
                x.leaf("cbc:TaxExemptionReasonCode", code);
            }
            if let Some(reason) = vat.exemption_reason.as_deref().filter(|r| !r.is_empty()) {
                x.leaf("cbc:TaxExemptionReason", reason);
            }
        }
        x.open("cac:TaxScheme");
        x.leaf("cbc:ID", "VAT");
        x.close("cac:TaxScheme");
        x.close("cac:TaxCategory");
        x.close("cac:TaxSubtotal");
    }
    x.close("cac:TaxTotal");
    if let Some((code, vat)) = tax_currency {
        x.open("cac:TaxTotal");
        x.amount("cbc:TaxAmount", code, vat);
        x.close("cac:TaxTotal");
    }
    let line_sum = doc
        .lines
        .iter()
        .fold(BigDecimal::zero(), |sum, l| sum + &l.net);
    x.open("cac:LegalMonetaryTotal");
    x.amount("cbc:LineExtensionAmount", cur, &line_sum);
    x.amount("cbc:TaxExclusiveAmount", cur, &doc.total_net);
    x.amount("cbc:TaxInclusiveAmount", cur, &doc.total);
    x.amount("cbc:PayableAmount", cur, &doc.total);
    x.close("cac:LegalMonetaryTotal");
    for line in &doc.lines {
        x.open(line_tag);
        x.leaf("cbc:ID", &line.id);
        // A negative price is not allowed (BR-27): the sign goes to the
        // quantity.
        let (quantity, price) = if line.unit_price < BigDecimal::zero() {
            (-&line.quantity, -&line.unit_price)
        } else {
            (line.quantity.clone(), line.unit_price.clone())
        };
        x.leaf_with(quantity_tag, &[("unitCode", "C62")], &number(&quantity));
        x.amount("cbc:LineExtensionAmount", cur, &line.net);
        // Net = gross - allowance + charge (BR-LIN-04). A discount on a
        // negative line comes out as a charge.
        let discount = gross(line) - &line.net;
        if !discount.is_zero() {
            let allowance = discount > BigDecimal::zero();
            x.open("cac:AllowanceCharge");
            x.leaf(
                "cbc:ChargeIndicator",
                if allowance { "false" } else { "true" },
            );
            if allowance {
                x.leaf("cbc:AllowanceChargeReasonCode", "95");
            } else {
                x.leaf("cbc:AllowanceChargeReason", "Discount");
            }
            x.amount("cbc:Amount", cur, &discount.abs());
            x.close("cac:AllowanceCharge");
        }
        x.open("cac:Item");
        x.leaf("cbc:Name", &line.description);
        tax_category(
            &mut x,
            "cac:ClassifiedTaxCategory",
            &line.category,
            line.rate.as_ref(),
        );
        x.open("cac:TaxScheme");
        x.leaf("cbc:ID", "VAT");
        x.close("cac:TaxScheme");
        x.close("cac:ClassifiedTaxCategory");
        x.close("cac:Item");
        x.open("cac:Price");
        x.amount_price(cur, &price);
        x.close("cac:Price");
        x.close(line_tag);
    }
    x.close(root);
    x.0
}

impl Xml {
    /// The unit price may have more than two decimals.
    fn amount_price(&mut self, currency: &str, value: &BigDecimal) {
        let text = number(value);
        self.leaf_with("cbc:PriceAmount", &[("currencyID", currency)], &text);
    }
}
