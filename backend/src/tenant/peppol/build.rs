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

//! From the stored documents to UBL and back: a final invoice with its
//! copies becomes a [`UblDocument`]; a received [`ReadDocument`] becomes
//! the lines of a draft purchase invoice. No database access here.

use crate::tenant::invoices::model::InvoiceFull;
use crate::tenant::peppol::identifiers::{
    Participant, PartyIds, legal_registration, normalize_vat, participant_for, vat_country,
};
use crate::tenant::peppol::ubl_read::{ReadDocument, ReadLine};
use crate::tenant::peppol::ubl_write::{UblDocument, UblKind, UblLine, UblParty, UblVat};
use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::NaiveDate;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

pub const IMPORT_NOT_EUR: &str = "Csak euróban kiállított számla vehető át automatikusan";
pub const IMPORT_NO_LINES: &str = "A dokumentumnak nincs tétele";
pub const IMPORT_LINE_NOT_POSITIVE: &str =
    "Nulla vagy negatív tétel nem vehető át automatikusan; rögzítse kézzel";
pub const IMPORT_MIXED_REVERSE: &str =
    "Fordított adózású és más ÁFA-jú tételek egy számlán: rögzítse kézzel";
pub const IMPORT_DOCUMENT_ALLOWANCE: &str =
    "A dokumentum egészére adott kedvezmény nem vehető át automatikusan; rögzítse kézzel";
pub const IMPORT_TOO_LARGE: &str = "Túl nagy mennyiség vagy összeg egy tételen; rögzítse kézzel";
pub const IMPORT_NO_TAX: &str = "Nincs ilyen aktív adókulcs: {0}";

/// What the Peppol documents need to know about a tax rate.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct TaxFacts {
    pub id: Uuid,
    pub category: Option<String>,
    /// The rate when it applies (None: no rate, e.g. exempt).
    pub rate: Option<BigDecimal>,
    pub exemption_reason_code: Option<String>,
    pub legal_text: Option<String>,
    pub country_code: Option<String>,
    pub is_default: bool,
    /// Active and not deleted.
    pub usable: bool,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A seller or buyer from the copy kept in a final invoice. `fallback` is
/// the current address (`address_parts`) for copies made before the parts
/// were kept.
pub fn party_from_copy(
    copy: &Value,
    fallback: Option<&Value>,
    endpoint: Option<&Participant>,
) -> UblParty {
    let parts = copy
        .get("address_parts")
        .filter(|p| p.is_object())
        .or(fallback.filter(|p| p.is_object()));
    let part = |key: &str| parts.and_then(|p| text(p, key));
    let raw_vat = text(copy, "vat_number");
    let country = part("country_code")
        .or_else(|| raw_vat.as_deref().and_then(vat_country))
        .unwrap_or_default()
        .to_uppercase();
    // With the country code in front; left as typed (and refused by the
    // checks) when the country is not known.
    let vat_number = raw_vat.map(|v| {
        normalize_vat(&v, &country).unwrap_or_else(|| {
            v.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_uppercase()
        })
    });
    let registration_number = text(copy, "registration_number");
    let ids = PartyIds::new(vat_number.as_deref(), registration_number.as_deref());
    UblParty {
        name: text(copy, "name").unwrap_or_default(),
        endpoint: endpoint.map(|p| (p.scheme.clone(), p.value.clone())),
        legal_id: legal_registration(&country, ids).map(|p| (p.scheme, p.value)),
        registration_number: registration_number.clone(),
        vat_number,
        street: part("street"),
        additional_street: part("additional"),
        city: part("city"),
        postal_code: part("postal_code"),
        country,
        email: text(copy, "email"),
        phone: text(copy, "phone_number"),
    }
}

/// The own Peppol identifier from the seller copy (or the current profile).
pub fn own_participant(seller: &Value, fallback: Option<&Value>) -> Option<Participant> {
    let party = party_from_copy(seller, fallback, None);
    participant_for(&party.country, party.ids())
}

fn tax(taxes: &[TaxFacts], id: Uuid) -> Option<&TaxFacts> {
    taxes.iter().find(|t| t.id == id)
}

/// Everything besides the invoice itself that the UBL needs.
pub struct Extras<'a> {
    pub taxes: &'a [TaxFacts],
    /// Date of the credited invoice (credit notes).
    pub credited_date: Option<NaiveDate>,
    /// Current addresses, for copies without parts.
    pub seller_parts: Option<&'a Value>,
    pub buyer_parts: Option<&'a Value>,
    /// The recipient's identifier on Peppol.
    pub recipient: Option<&'a Participant>,
    pub pdf: Option<(String, Vec<u8>)>,
}

/// The UBL document of a final invoice or credit note.
pub fn build_document(full: &InvoiceFull, extras: Extras) -> UblDocument {
    let i = &full.invoice;
    let null = Value::Null;
    let seller_copy = full.seller_copy.as_ref().unwrap_or(&null);
    let buyer_copy = full.customer_copy.as_ref().unwrap_or(&null);
    let own = own_participant(seller_copy, extras.seller_parts);
    let seller = party_from_copy(seller_copy, extras.seller_parts, own.as_ref());
    let buyer = party_from_copy(buyer_copy, extras.buyer_parts, extras.recipient);
    let category = |tax_id: Uuid| {
        tax(extras.taxes, tax_id)
            .and_then(|t| t.category.clone())
            .unwrap_or_default()
    };
    let lines = full
        .lines
        .iter()
        .map(|l| {
            let category = category(l.tax_id);
            UblLine {
                id: l.line_no.to_string(),
                description: l.description.clone(),
                quantity: l.quantity.clone(),
                unit_price: l.unit_price.clone(),
                net: l.net.clone(),
                rate: (category != "O")
                    .then(|| l.vat_rate.clone().unwrap_or_else(BigDecimal::zero)),
                category,
            }
        })
        .collect();
    // One subtotal per category and rate (BR-S-08 and siblings).
    let mut vat: Vec<UblVat> = Vec::new();
    for b in &full.vat_breakdown {
        let facts = tax(extras.taxes, b.tax_id);
        let category = category(b.tax_id);
        let rate = (category != "O").then(|| {
            b.rate
                .clone()
                .unwrap_or_else(BigDecimal::zero)
                .with_scale_round(2, RoundingMode::HalfUp)
        });
        let reason = Some(b.legal_text.trim().to_string())
            .filter(|t| !t.is_empty())
            .or_else(|| facts.and_then(|t| t.legal_text.clone()));
        let code = facts.and_then(|t| t.exemption_reason_code.clone());
        match vat
            .iter_mut()
            .find(|v| v.category == category && v.rate == rate)
        {
            Some(v) => {
                v.base += &b.base;
                v.vat += &b.vat;
                if v.exemption_code.is_none() {
                    v.exemption_code = code;
                }
                if v.exemption_reason.is_none() {
                    v.exemption_reason = reason;
                }
            }
            None => vat.push(UblVat {
                category,
                rate,
                base: b.base.clone(),
                vat: b.vat.clone(),
                exemption_code: code,
                exemption_reason: reason,
            }),
        }
    }
    for v in &mut vat {
        // Only exempt categories carry a reason (BR-S-10, BR-Z-10).
        if v.category == "S" || v.category == "Z" {
            v.exemption_code = None;
            v.exemption_reason = None;
        }
    }
    let number = i.display_number.clone().unwrap_or_default();
    UblDocument {
        kind: if i.kind == "credit_note" {
            UblKind::CreditNote
        } else {
            UblKind::Invoice
        },
        number: number.clone(),
        issue_date: i.invoice_date,
        due_date: Some(i.due_date),
        currency: "EUR".into(),
        note: Some(i.notes.trim().to_string()).filter(|n| !n.is_empty()),
        buyer_reference: number,
        preceding_invoice: i
            .credited_invoice_display_number
            .clone()
            .map(|n| (n, extras.credited_date)),
        seller,
        buyer,
        iban: text(seller_copy, "iban"),
        bic: text(seller_copy, "bic"),
        payment_reference: i.structured_reference.clone(),
        lines,
        vat,
        total_net: i.total_net.clone(),
        total_vat: i.total_vat.clone(),
        total: i.total.clone(),
        pdf: extras.pdf,
    }
}

/// A line of the draft purchase invoice made from a received document.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportLine {
    pub description: String,
    pub quantity: BigDecimal,
    pub unit_price: BigDecimal,
    pub net: BigDecimal,
    pub tax_id: Uuid,
}

/// The usable tax rate for a category and percentage: the default first,
/// then one of the own country, then the oldest.
pub fn match_tax(
    taxes: &[TaxFacts],
    category: &str,
    rate: Option<&BigDecimal>,
    own_country: &str,
) -> Option<Uuid> {
    let wanted = rate
        .cloned()
        .unwrap_or_else(BigDecimal::zero)
        .with_scale_round(2, RoundingMode::HalfUp);
    let mut found: Vec<&TaxFacts> = taxes
        .iter()
        .filter(|t| t.usable && t.category.as_deref() == Some(category))
        .filter(|t| {
            t.rate
                .clone()
                .unwrap_or_else(BigDecimal::zero)
                .with_scale_round(2, RoundingMode::HalfUp)
                == wanted
        })
        .collect();
    found.sort_by_key(|t| {
        (
            !t.is_default,
            t.country_code.as_deref() != Some(own_country),
        )
    });
    found.first().map(|t| t.id)
}

/// The company's standard rate (category S) for reverse-charge lines: the
/// VAT is self-assessed at the normal domestic rate (docs/purchases.md).
/// The default S rate first, then one of the own country, then the highest.
pub fn standard_tax(taxes: &[TaxFacts], own_country: &str) -> Option<Uuid> {
    let key = |t: &TaxFacts| {
        (
            !t.is_default,
            t.country_code.as_deref() != Some(own_country),
        )
    };
    let mut found: Vec<&TaxFacts> = taxes
        .iter()
        .filter(|t| t.usable && t.category.as_deref() == Some("S"))
        .collect();
    found.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| b.rate.cmp(&a.rate)));
    found.first().map(|t| t.id)
}

fn rate_label(category: &str, rate: Option<&BigDecimal>) -> String {
    match rate {
        Some(r) => format!("{category} {}%", r.normalized()),
        None => category.to_string(),
    }
}

/// The lines of the draft, or the reason (a Hungarian catalog text, with
/// `{0}` filled in) why the document cannot be taken over.
pub fn import_lines(
    doc: &ReadDocument,
    taxes: &[TaxFacts],
    own_country: &str,
) -> Result<Vec<ImportLine>, String> {
    if doc.currency != "EUR" {
        return Err(IMPORT_NOT_EUR.into());
    }
    if doc.lines.is_empty() {
        return Err(IMPORT_NO_LINES.into());
    }
    // A discount on the whole document would need a negative line, which a
    // purchase invoice does not have: entered by hand. A surcharge becomes
    // a line of its own.
    if doc.charges.iter().any(|c| !c.charge) {
        return Err(IMPORT_DOCUMENT_ALLOWANCE.into());
    }
    let charge_lines: Vec<ReadLine> = doc
        .charges
        .iter()
        .map(|c| ReadLine {
            description: c.reason.clone().unwrap_or_else(|| "Charge".into()),
            quantity: BigDecimal::from(1),
            unit_price: c.amount.clone(),
            net: c.amount.clone(),
            category: c.category.clone(),
            rate: c.rate.clone(),
        })
        .collect();
    let all: Vec<&ReadLine> = doc.lines.iter().chain(charge_lines.iter()).collect();
    // Reverse charge is a flag of the whole purchase invoice: a document
    // that mixes it with other VAT is entered by hand.
    let reverse = |c: &str| c == "AE" || c == "K";
    if all.iter().any(|l| reverse(&l.category)) && all.iter().any(|l| !reverse(&l.category)) {
        return Err(IMPORT_MIXED_REVERSE.into());
    }
    all.into_iter()
        .map(|l| {
            // Rounded to what the database keeps, then checked.
            let quantity = l.quantity.with_scale_round(3, RoundingMode::HalfUp);
            let unit_price = l.unit_price.with_scale_round(4, RoundingMode::HalfUp);
            let net = l.net.with_scale_round(2, RoundingMode::HalfUp);
            if quantity <= BigDecimal::zero()
                || net < BigDecimal::zero()
                || unit_price < BigDecimal::zero()
            {
                return Err(IMPORT_LINE_NOT_POSITIVE.to_string());
            }
            if quantity >= 1_000_000_000_000i64
                || unit_price >= 100_000_000_000i64
                || net >= 10_000_000_000_000i64
            {
                return Err(IMPORT_TOO_LARGE.to_string());
            }
            // Reverse charge (AE, K): the standard rate, whatever percentage
            // the document carries (normally 0).
            let tax_id = if reverse(&l.category) {
                standard_tax(taxes, own_country).ok_or_else(|| IMPORT_NO_TAX.replace("{0}", "S"))?
            } else {
                match_tax(taxes, &l.category, l.rate.as_ref(), own_country).ok_or_else(|| {
                    IMPORT_NO_TAX.replace("{0}", &rate_label(&l.category, l.rate.as_ref()))
                })?
            };
            Ok(ImportLine {
                description: l.description.chars().take(500).collect(),
                quantity,
                unit_price,
                net,
                tax_id,
            })
        })
        .collect()
}

/// Reverse charge when a line carries category AE or K.
pub fn is_reverse_charge(doc: &ReadDocument) -> bool {
    doc.lines
        .iter()
        .any(|l| l.category == "AE" || l.category == "K")
}

/// The notes of the draft: the document's note and the payment reference.
pub fn import_notes(doc: &ReadDocument) -> String {
    let mut notes: Vec<String> = Vec::new();
    if let Some(note) = &doc.note {
        notes.push(note.clone());
    }
    if let Some(reference) = &doc.payment_reference {
        notes.push(format!("Peppol: {reference}"));
    }
    notes.join("\n").chars().take(2000).collect()
}
