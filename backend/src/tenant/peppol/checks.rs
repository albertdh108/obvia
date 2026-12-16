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

//! Own checks before a document is sent, after the main EN 16931 and
//! Peppol BIS rules. The provider validates again; these checks give the
//! user a clear message in their language before anything leaves.

use crate::tenant::peppol::ubl_write::{UblDocument, UblKind, only_o};
use bigdecimal::{BigDecimal, RoundingMode, Zero};
use serde_json::{Map, Value};

pub const SELLER_NAME_MISSING: &str = "Hiányzik a saját cég neve (Peppol)";
pub const SELLER_ADDRESS_MISSING: &str =
    "Hiányos a saját cég címe: utca, irányítószám, település és ország kell (Peppol)";
pub const SELLER_VAT_MISSING: &str = "Hiányzik a saját cég adószáma (Peppol)";
pub const SELLER_ID_MISSING: &str =
    "A saját cégnek nincs Peppol-azonosítója; ellenőrizze az adószámot";
pub const BUYER_NAME_MISSING: &str = "Hiányzik a vevő neve (Peppol)";
pub const BUYER_COUNTRY_MISSING: &str = "Hiányzik a vevő országa (Peppol)";
pub const BUYER_ID_MISSING: &str =
    "A vevőnek nincs Peppol-azonosítója; adja meg az adószámát vagy cégjegyzékszámát";
pub const BUYER_VAT_REQUIRED: &str =
    "Fordított adózásnál vagy Közösségen belüli értékesítésnél a vevő adószáma kötelező (Peppol)";
pub const NO_LINES: &str = "A dokumentumnak nincs tétele (Peppol)";
pub const LINE_NAME_MISSING: &str = "Minden tételnek kell megnevezés (Peppol)";
pub const TAX_CATEGORY_MISSING: &str =
    "A tétel adókulcsához nincs európai ÁFA-kategória rendelve (Peppol)";
pub const EXEMPTION_REASON_MISSING: &str =
    "Mentes, fordított vagy Közösségen belüli ÁFA-nál kötelező a mentesség oka (Peppol)";
pub const NOT_ONLY_O: &str =
    "Az ÁFA hatályán kívüli (O) tétel nem keverhető más ÁFA-kategóriával (Peppol)";
pub const TOTALS_MISMATCH: &str = "A dokumentum végösszegei nem egyeznek a tételekkel (Peppol)";
pub const CREDITED_INVOICE_MISSING: &str =
    "A jóváírásnak hivatkoznia kell a jóváírt számlára (Peppol)";
pub const SELLER_IBAN_MISSING: &str =
    "Hiányzik a saját IBAN-szám (Beállítások / Számlázás) (Peppol)";
pub const VAT_NO_COUNTRY: &str = "Az adószám országa nem állapítható meg: írja elé az ország kódját (pl. BE) vagy adja meg a címben az országot (Peppol)";
pub const SELLER_REGISTRATION_MISSING: &str =
    "Hiányzik a saját cég cégjegyzékszáma (KvK vagy OIN) (Peppol)";
pub const BUYER_ADDRESS_MISSING: &str =
    "Hiányos a vevő címe: utca, irányítószám és település kell (Peppol)";
pub const CURRENCY_NOT_EUR: &str = "Peppolon egyelőre csak euróban lehet számlázni";

const EXEMPT: [&str; 5] = ["E", "AE", "K", "G", "O"];
const CATEGORIES: [&str; 7] = ["S", "Z", "E", "AE", "K", "G", "O"];

fn put(errors: &mut Map<String, Value>, field: &str, message: &str) {
    errors
        .entry(field.to_string())
        .or_insert_with(|| Value::String(message.to_string()));
}

/// The problems found, as field errors (empty when none).
pub fn check(doc: &UblDocument) -> Map<String, Value> {
    let mut errors = Map::new();
    let e = &mut errors;
    if doc.currency != "EUR" {
        put(e, "currency", CURRENCY_NOT_EUR);
    }
    // BR-06, BR-08, BR-09: seller name and postal address with country.
    let s = &doc.seller;
    if s.name.trim().is_empty() {
        put(e, "seller_name", SELLER_NAME_MISSING);
    }
    let blank = |v: &Option<String>| v.as_deref().is_none_or(|v| v.trim().is_empty());
    if s.country.len() != 2 || blank(&s.city) || blank(&s.postal_code) || blank(&s.street) {
        put(e, "seller_address", SELLER_ADDRESS_MISSING);
    }
    // BR-CO-26 and the BR-x-02 rules: the seller's VAT number (none when
    // everything is outside the scope of VAT, BR-O-02).
    if blank(&s.vat_number) && !only_o(doc) {
        put(e, "seller_vat_number", SELLER_VAT_MISSING);
    }
    // A VAT identifier starts with the country code (BR-CO-09).
    let prefixed = |v: &Option<String>| {
        v.as_deref().is_none_or(|v| {
            let v = v.trim();
            v.is_empty()
                || (v.len() > 2
                    && v.is_char_boundary(2)
                    && v[..2].chars().all(|c| c.is_ascii_uppercase()))
        })
    };
    if !prefixed(&s.vat_number) {
        put(e, "seller_vat_number", VAT_NO_COUNTRY);
    }
    if !prefixed(&doc.buyer.vat_number) {
        put(e, "buyer_vat_number", VAT_NO_COUNTRY);
    }
    // An invoice is paid by credit transfer to the seller's account.
    if doc.kind == UblKind::Invoice && blank(&doc.iban) {
        put(e, "seller_iban", SELLER_IBAN_MISSING);
    }
    // PEPPOL-EN16931-R020 / R010: electronic addresses.
    if s.endpoint.is_none() {
        put(e, "seller_peppol_id", SELLER_ID_MISSING);
    }
    let b = &doc.buyer;
    if b.name.trim().is_empty() {
        put(e, "buyer_name", BUYER_NAME_MISSING);
    }
    if b.country.len() != 2 {
        put(e, "buyer_country", BUYER_COUNTRY_MISSING);
    }
    if b.endpoint.is_none() {
        put(e, "buyer_peppol_id", BUYER_ID_MISSING);
    }
    // The national rules of the seller's country (e.g. NL-R-003, NL-R-004).
    let rules = crate::countries::pack(&s.country).peppol_rules();
    if rules.seller_legal_id && s.legal_id.is_none() {
        put(e, "seller_registration_number", SELLER_REGISTRATION_MISSING);
    }
    if rules.domestic_buyer_address
        && b.country == s.country
        && (blank(&b.city) || blank(&b.postal_code) || blank(&b.street))
    {
        put(e, "buyer_address", BUYER_ADDRESS_MISSING);
    }
    // BR-16, BR-25, categories.
    if doc.lines.is_empty() {
        put(e, "lines", NO_LINES);
    }
    for line in &doc.lines {
        if line.description.trim().is_empty() {
            put(e, "lines", LINE_NAME_MISSING);
        }
        if !CATEGORIES.contains(&line.category.as_str()) {
            put(e, "tax_category", TAX_CATEGORY_MISSING);
        }
    }
    // BR-AE-02, BR-IC-02: the buyer's VAT number.
    if doc
        .vat
        .iter()
        .any(|v| v.category == "AE" || v.category == "K")
        && blank(&b.vat_number)
    {
        put(e, "buyer_vat_number", BUYER_VAT_REQUIRED);
    }
    // BR-E-10, BR-AE-10, BR-IC-10, BR-G-10, BR-O-10.
    for vat in &doc.vat {
        if !CATEGORIES.contains(&vat.category.as_str()) {
            put(e, "tax_category", TAX_CATEGORY_MISSING);
        }
        if EXEMPT.contains(&vat.category.as_str())
            && blank(&vat.exemption_code)
            && blank(&vat.exemption_reason)
        {
            put(e, "exemption_reason", EXEMPTION_REASON_MISSING);
        }
    }
    // BR-O-11..14: O is not mixed with other categories.
    if doc.vat.iter().any(|v| v.category == "O") && doc.vat.iter().any(|v| v.category != "O") {
        put(e, "tax_category", NOT_ONLY_O);
    }
    if doc.kind == UblKind::CreditNote && doc.preceding_invoice.is_none() {
        put(e, "credited_invoice", CREDITED_INVOICE_MISSING);
    }
    if !totals_consistent(doc) {
        put(e, "totals", TOTALS_MISMATCH);
    }
    errors
}

fn cents(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

/// BR-CO-10, 13, 14, 15, 17, BR-S-08 and the line rule BR-LIN-04.
fn totals_consistent(doc: &UblDocument) -> bool {
    let one_cent = BigDecimal::new(1.into(), 2);
    let line_sum = doc.lines.iter().fold(BigDecimal::zero(), |s, l| s + &l.net);
    let vat_sum = doc.vat.iter().fold(BigDecimal::zero(), |s, v| s + &v.vat);
    let base_sum = doc.vat.iter().fold(BigDecimal::zero(), |s, v| s + &v.base);
    if cents(&line_sum) != cents(&doc.total_net)
        || cents(&base_sum) != cents(&doc.total_net)
        || cents(&vat_sum) != cents(&doc.total_vat)
        || cents(&(&doc.total_net + &doc.total_vat)) != cents(&doc.total)
    {
        return false;
    }
    for vat in &doc.vat {
        let lines: BigDecimal = doc
            .lines
            .iter()
            .filter(|l| l.category == vat.category && l.rate == vat.rate)
            .fold(BigDecimal::zero(), |s, l| s + &l.net);
        if cents(&lines) != cents(&vat.base) {
            return false;
        }
        let expected = match &vat.rate {
            Some(rate) => cents(&(&vat.base * rate / BigDecimal::from(100))),
            None => BigDecimal::zero(),
        };
        if (cents(&vat.vat) - expected).abs() > one_cent {
            return false;
        }
    }
    true
}
