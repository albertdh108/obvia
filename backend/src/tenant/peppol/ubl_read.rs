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

//! Reader for received UBL invoices and credit notes (Peppol BIS Billing
//! 3.0). Elements are found by their local names, so prefixes do not
//! matter. Only what a purchase invoice needs is read.

use crate::tenant::peppol::ubl_write::{UblKind, UblParty};
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use roxmltree::{Document, Node};
use std::str::FromStr;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Error)]
pub enum ReadError {
    #[error("not well-formed XML: {0}")]
    Xml(String),
    #[error("not a UBL invoice or credit note")]
    NotAnInvoice,
    #[error("missing or invalid {0}")]
    Missing(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadLine {
    pub description: String,
    pub quantity: BigDecimal,
    /// Net unit price: line net / quantity when an allowance or charge
    /// makes the price differ from the net.
    pub unit_price: BigDecimal,
    pub net: BigDecimal,
    pub category: String,
    pub rate: Option<BigDecimal>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadVat {
    pub category: String,
    pub rate: Option<BigDecimal>,
    pub base: BigDecimal,
    pub vat: BigDecimal,
}

/// A discount (allowance) or surcharge (charge) on the whole document.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadCharge {
    /// True for a charge, false for an allowance.
    pub charge: bool,
    pub reason: Option<String>,
    pub amount: BigDecimal,
    pub category: String,
    pub rate: Option<BigDecimal>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadAttachment {
    pub file_name: String,
    pub mime_code: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadDocument {
    pub kind: UblKind,
    pub number: String,
    pub issue_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub currency: String,
    pub note: Option<String>,
    pub preceding_invoice: Option<String>,
    pub seller: UblParty,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub payment_reference: Option<String>,
    pub lines: Vec<ReadLine>,
    pub vat: Vec<ReadVat>,
    pub total_net: BigDecimal,
    pub total_vat: BigDecimal,
    pub payable: BigDecimal,
    pub attachments: Vec<ReadAttachment>,
    /// Document-level allowances and charges (BG-20, BG-21).
    pub charges: Vec<ReadCharge>,
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'i>(node: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// The node at a path of local names.
fn path<'a, 'i>(node: Node<'a, 'i>, names: &[&str]) -> Option<Node<'a, 'i>> {
    names.iter().try_fold(node, |n, name| child(n, name))
}

fn text(node: Node, names: &[&str]) -> Option<String> {
    path(node, names)
        .and_then(|n| n.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn decimal(node: Node, names: &[&str]) -> Option<BigDecimal> {
    text(node, names).and_then(|t| BigDecimal::from_str(&t).ok())
}

fn date(node: Node, names: &[&str]) -> Option<NaiveDate> {
    text(node, names).and_then(|t| NaiveDate::parse_from_str(&t, "%Y-%m-%d").ok())
}

fn party(node: Node) -> UblParty {
    let endpoint = path(node, &["EndpointID"]).and_then(|n| {
        Some((
            n.attribute("schemeID")?.trim().to_string(),
            n.text()?.trim().to_string(),
        ))
    });
    let vat_number = children(node, "PartyTaxScheme")
        .find(|t| text(*t, &["TaxScheme", "ID"]).as_deref() == Some("VAT"))
        .and_then(|t| text(t, &["CompanyID"]));
    let legal = path(node, &["PartyLegalEntity", "CompanyID"]);
    let legal_id = legal.and_then(|n| {
        Some((
            n.attribute("schemeID")
                .unwrap_or_default()
                .trim()
                .to_string(),
            n.text()?.trim().to_string(),
        ))
    });
    let name = text(node, &["PartyLegalEntity", "RegistrationName"])
        .or_else(|| text(node, &["PartyName", "Name"]))
        .unwrap_or_default();
    let address = child(node, "PostalAddress");
    let get = |names: &[&str]| address.and_then(|a| text(a, names));
    UblParty {
        name,
        endpoint,
        vat_number,
        legal_id,
        // Not kept from a received document (the legal id is above).
        registration_number: None,
        street: get(&["StreetName"]),
        additional_street: get(&["AdditionalStreetName"]),
        city: get(&["CityName"]),
        postal_code: get(&["PostalZone"]),
        country: get(&["Country", "IdentificationCode"]).unwrap_or_default(),
        email: text(node, &["Contact", "ElectronicMail"]),
        phone: text(node, &["Contact", "Telephone"]),
    }
}

fn category(node: Node) -> (String, Option<BigDecimal>) {
    let id = text(node, &["ID"]).unwrap_or_default();
    let rate = decimal(node, &["Percent"]);
    (id, rate)
}

/// Reads a UBL invoice or credit note.
pub fn read(xml: &str) -> Result<ReadDocument, ReadError> {
    let doc = Document::parse(xml).map_err(|e| ReadError::Xml(e.to_string()))?;
    let root = doc.root_element();
    let (kind, line_name, quantity_name) = match root.tag_name().name() {
        "Invoice" => (UblKind::Invoice, "InvoiceLine", "InvoicedQuantity"),
        "CreditNote" => (UblKind::CreditNote, "CreditNoteLine", "CreditedQuantity"),
        _ => return Err(ReadError::NotAnInvoice),
    };
    let number = text(root, &["ID"]).ok_or(ReadError::Missing("ID"))?;
    let issue_date = date(root, &["IssueDate"]).ok_or(ReadError::Missing("IssueDate"))?;
    let due_date =
        date(root, &["DueDate"]).or_else(|| date(root, &["PaymentMeans", "PaymentDueDate"]));
    let currency = text(root, &["DocumentCurrencyCode"]).unwrap_or_else(|| "EUR".into());
    let notes: Vec<String> = children(root, "Note")
        .filter_map(|n| n.text().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .collect();
    let seller = path(root, &["AccountingSupplierParty", "Party"])
        .map(party)
        .ok_or(ReadError::Missing("AccountingSupplierParty"))?;
    let means = child(root, "PaymentMeans");
    let iban = means.and_then(|m| text(m, &["PayeeFinancialAccount", "ID"]));
    let bic = means.and_then(|m| {
        text(
            m,
            &["PayeeFinancialAccount", "FinancialInstitutionBranch", "ID"],
        )
    });
    let payment_reference = means.and_then(|m| text(m, &["PaymentID"]));
    // The tax total in the document currency holds the subtotals.
    let tax_total = children(root, "TaxTotal")
        .find(|t| child(*t, "TaxSubtotal").is_some())
        .or_else(|| child(root, "TaxTotal"));
    let vat = tax_total
        .into_iter()
        .flat_map(|t| children(t, "TaxSubtotal"))
        .map(|s| {
            let (category, rate) = child(s, "TaxCategory").map(category).unwrap_or_default();
            ReadVat {
                category,
                rate,
                base: decimal(s, &["TaxableAmount"]).unwrap_or_default(),
                vat: decimal(s, &["TaxAmount"]).unwrap_or_default(),
            }
        })
        .collect();
    let total_vat = tax_total
        .and_then(|t| decimal(t, &["TaxAmount"]))
        .unwrap_or_else(BigDecimal::zero);
    let monetary =
        child(root, "LegalMonetaryTotal").ok_or(ReadError::Missing("LegalMonetaryTotal"))?;
    let total_net = decimal(monetary, &["TaxExclusiveAmount"])
        .ok_or(ReadError::Missing("TaxExclusiveAmount"))?;
    let payable =
        decimal(monetary, &["PayableAmount"]).ok_or(ReadError::Missing("PayableAmount"))?;
    let mut lines = Vec::new();
    for line in children(root, line_name) {
        let quantity = decimal(line, &[quantity_name]).ok_or(ReadError::Missing("quantity"))?;
        let net = decimal(line, &["LineExtensionAmount"])
            .ok_or(ReadError::Missing("LineExtensionAmount"))?;
        let price = decimal(line, &["Price", "PriceAmount"]).unwrap_or_else(BigDecimal::zero);
        let base_quantity = decimal(line, &["Price", "BaseQuantity"])
            .filter(|q| !q.is_zero())
            .unwrap_or_else(|| BigDecimal::from(1));
        let mut unit_price = price / base_quantity;
        // Allowances or charges on the line: use the net price so that
        // quantity × price gives the net.
        if (&quantity * &unit_price).with_scale_round(2, bigdecimal::RoundingMode::HalfUp) != net
            && !quantity.is_zero()
        {
            unit_price = (&net / &quantity).with_scale_round(4, bigdecimal::RoundingMode::HalfUp);
        }
        let (category, rate) = path(line, &["Item", "ClassifiedTaxCategory"])
            .map(category)
            .unwrap_or_default();
        let description = text(line, &["Item", "Name"])
            .or_else(|| text(line, &["Item", "Description"]))
            .unwrap_or_default();
        lines.push(ReadLine {
            description,
            quantity,
            unit_price,
            net,
            category,
            rate,
        });
    }
    if lines.is_empty() {
        return Err(ReadError::Missing("lines"));
    }
    let charges = children(root, "AllowanceCharge")
        .map(|c| ReadCharge {
            charge: text(c, &["ChargeIndicator"]).is_some_and(|t| t.eq_ignore_ascii_case("true")),
            reason: text(c, &["AllowanceChargeReason"])
                .or_else(|| text(c, &["AllowanceChargeReasonCode"])),
            amount: decimal(c, &["Amount"]).unwrap_or_default(),
            category: text(c, &["TaxCategory", "ID"]).unwrap_or_default(),
            rate: decimal(c, &["TaxCategory", "Percent"]),
        })
        .collect();
    let attachments = children(root, "AdditionalDocumentReference")
        .filter_map(|r| path(r, &["Attachment", "EmbeddedDocumentBinaryObject"]))
        .filter_map(|o| {
            use base64::Engine;
            let data: String = o.text()?.chars().filter(|c| !c.is_whitespace()).collect();
            let data = base64::engine::general_purpose::STANDARD
                .decode(data)
                .ok()?;
            Some(ReadAttachment {
                file_name: o.attribute("filename").unwrap_or("attachment").to_string(),
                mime_code: o
                    .attribute("mimeCode")
                    .unwrap_or("application/octet-stream")
                    .to_string(),
                data,
            })
        })
        .collect();
    Ok(ReadDocument {
        kind,
        number,
        issue_date,
        due_date,
        currency,
        note: (!notes.is_empty()).then(|| notes.join("\n")),
        preceding_invoice: text(
            root,
            &["BillingReference", "InvoiceDocumentReference", "ID"],
        ),
        seller,
        iban,
        bic,
        payment_reference,
        lines,
        vat,
        total_net,
        total_vat,
        payable,
        attachments,
        charges,
    })
}
