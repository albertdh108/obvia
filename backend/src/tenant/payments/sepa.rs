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

//! The rules of a SEPA credit transfer that need no database: the Latin
//! character set, identifiers, the communication of a payment and its
//! remittance information. The character set and the identifier rules are
//! those of the EPC (SCT Customer-to-PSP implementation guidelines,
//! EPC132-08 2025 v1.0, section 1.4); the communication follows the OCA
//! module account_payment_order (bank-payment, AGPL-3.0): the payment
//! reference of a bill, else its number, the numbers of credit notes added
//! with a space, those of grouped bills joined with " - ".

use crate::countries::CountryPack;
use bigdecimal::BigDecimal;

/// The longest unstructured remittance information (`Ustrd`).
pub const MAX_USTRD: usize = 140;
/// The longest identifier (`MsgId`, `PmtInfId`, `EndToEndId`) and name.
pub const MAX_ID: usize = 35;
/// The longest name of a party (`Nm`).
pub const MAX_NAME: usize = 70;

/// Whether `c` is in the Latin character set every bank must accept:
/// a-z, A-Z, 0-9, `/ - ? : ( ) . , ' +` and space.
pub fn latin(c: char) -> bool {
    c.is_ascii_alphanumeric() || "/-?:().,'+ ".contains(c)
}

/// The nearest Latin text of one character: letters with accents lose
/// them, ligatures and special letters are spelt out, other signs become
/// a space (or a sign of the set that means the same).
fn transliterate(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'æ' => "ae",
        'Æ' => "AE",
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => "c",
        'Ç' | 'Ć' | 'Č' | 'Ĉ' | 'Ċ' => "C",
        'ď' | 'đ' | 'ð' => "d",
        'Ď' | 'Đ' | 'Ð' => "D",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
        'ğ' | 'ĝ' | 'ġ' | 'ģ' => "g",
        'Ğ' | 'Ĝ' | 'Ġ' | 'Ģ' => "G",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => "I",
        'ķ' => "k",
        'Ķ' => "K",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => "L",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => "O",
        'œ' => "oe",
        'Œ' => "OE",
        'ŕ' | 'ř' | 'ŗ' => "r",
        'Ŕ' | 'Ř' | 'Ŗ' => "R",
        'ś' | 'š' | 'ş' | 'ŝ' | 'ș' => "s",
        'Ś' | 'Š' | 'Ş' | 'Ŝ' | 'Ș' => "S",
        'ß' => "ss",
        'ť' | 'ţ' | 'ț' => "t",
        'Ť' | 'Ţ' | 'Ț' => "T",
        'þ' => "th",
        'Þ' => "TH",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' | 'Ÿ' => "Y",
        'ź' | 'ż' | 'ž' => "z",
        'Ź' | 'Ż' | 'Ž' => "Z",
        '&' => "+",
        '’' | '‘' | '`' | '´' => "'",
        '–' | '—' | '_' => "-",
        '[' | '{' => "(",
        ']' | '}' => ")",
        ';' => ",",
        '#' | '°' => ".",
        _ => " ",
    }
}

/// A text in the Latin character set, spaces collapsed, at most `max`
/// characters.
pub fn latin_text(text: &str, max: usize) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if latin(c) {
            out.push(c);
        } else {
            out.push_str(transliterate(c));
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Whether an identifier may go in the file as it is: Latin characters,
/// 1 to 35 long, no `/` at the start or the end, no `//`.
pub fn identifier_ok(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_ID
        && id.chars().all(latin)
        && !id.starts_with('/')
        && !id.ends_with('/')
        && !id.contains("//")
}

/// The remittance information of a transfer: one creditor reference, or
/// free text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remittance {
    /// `Strd/CdtrRefInf`: type SCOR, issuer (`ISO` for RF, `BBA` for the
    /// Belgian structured communication) and reference.
    Structured {
        issuer: &'static str,
        reference: String,
    },
    /// `Ustrd`, already in the Latin set and at most 140 characters.
    Unstructured(String),
}

/// The remittance of a communication: the creditor reference the country
/// pack recognises, else the text unstructured.
pub fn remittance(pack: &dyn CountryPack, communication: &str) -> Remittance {
    match pack.creditor_reference(communication) {
        Some((issuer, reference)) => Remittance::Structured { issuer, reference },
        None => Remittance::Unstructured(latin_text(communication, MAX_USTRD)),
    }
}

/// The communication of one bill: its payment reference when it has one,
/// else the supplier's number; the references of the credit notes that
/// credit it follow, each after a space (OCA `test_supplier_refund`).
pub fn bill_communication(own: &str, credit_notes: &[String]) -> String {
    let mut parts = vec![own.trim().to_string()];
    parts.extend(
        credit_notes
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty()),
    );
    parts.join(" ").trim().to_string()
}

/// The communication of a payment that pays several documents of one
/// supplier: their communications joined with " - " (OCA
/// `test_sct`: "F1341 - F1342 - A1301").
pub fn grouped_communication(parts: &[String]) -> String {
    let text = parts
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" - ");
    text.chars().take(MAX_USTRD).collect()
}

/// An amount with two decimals and a dot, as the file has it.
pub fn amount_text(amount: &BigDecimal) -> String {
    amount
        .with_scale_round(2, bigdecimal::RoundingMode::HalfUp)
        .to_string()
}

/// The countries of the European Economic Area (EU, Iceland,
/// Liechtenstein, Norway). A SEPA account outside it (Switzerland, the
/// United Kingdom, Monaco, ...) needs the creditor's address in the file
/// (EPC132-08 2025, AT-E005 / the non-EEA rule).
const EEA: [&str; 30] = [
    "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GR", "HR", "HU", "IE", "IT",
    "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK", "IS", "LI", "NO",
];

/// Whether a transfer to this (compact) IBAN needs the creditor's address.
pub fn address_required(iban: &str) -> bool {
    let country = iban.get(..2).unwrap_or_default().to_ascii_uppercase();
    !EEA.contains(&country.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::{be, hu};
    use pretty_assertions::assert_eq;

    #[test]
    fn transliterates_to_the_latin_set() {
        assert_eq!(
            latin_text("Société Générale & Fils", 70),
            "Societe Generale + Fils"
        );
        assert_eq!(
            latin_text("Müller GmbH – Straße 5", 70),
            "Muller GmbH - Strasse 5"
        );
        assert_eq!(latin_text("Łódź; Ørsted Œuvre", 70), "Lodz, Orsted OEuvre");
        assert_eq!(
            latin_text("Árvíztűrő tükörfúrógép", 70),
            "Arvizturo tukorfurogep"
        );
        assert_eq!(latin_text("a  \t b €", 70), "a b");
        assert_eq!(latin_text("abcdef", 3), "abc");
        assert!(latin_text("ÿ@!*\"<>|", 70).chars().all(latin));
    }

    #[test]
    fn identifiers_follow_the_epc_rules() {
        assert!(identifier_ok("BATCH/2026/0001"));
        assert!(identifier_ok("P/2026/00012"));
        assert!(!identifier_ok("/P1"));
        assert!(!identifier_ok("P1/"));
        assert!(!identifier_ok("P//1"));
        assert!(!identifier_ok("P_1"));
        assert!(!identifier_ok(""));
        assert!(!identifier_ok(&"1".repeat(36)));
    }

    #[test]
    fn belgian_structured_communication_and_rf() {
        let be: &dyn CountryPack = &be::Belgium;
        assert_eq!(
            remittance(be, "+++090/9337/55493+++"),
            Remittance::Structured {
                issuer: "BBA",
                reference: "090933755493".into()
            }
        );
        assert_eq!(
            remittance(be, "***090/9337/55493***"),
            Remittance::Structured {
                issuer: "BBA",
                reference: "090933755493".into()
            }
        );
        assert_eq!(
            remittance(be, "RF18 5390 0754 7034"),
            Remittance::Structured {
                issuer: "ISO",
                reference: "RF18539007547034".into()
            }
        );
        // A wrong check digit, text around the digits, or OCA's "+++F1234+++":
        // free text.
        assert_eq!(
            remittance(be, "+++090/9337/55494+++"),
            Remittance::Unstructured("+++090/9337/55494+++".into())
        );
        assert_eq!(
            remittance(be, "Factuur 090933755493"),
            Remittance::Unstructured("Factuur 090933755493".into())
        );
        assert_eq!(
            remittance(be, "+++F1234+++"),
            Remittance::Unstructured("+++F1234+++".into())
        );
        // Hungary has no national reference: the OGM is free text there,
        // RF is structured everywhere.
        let hu: &dyn CountryPack = &hu::Hungary;
        assert_eq!(
            remittance(hu, "+++090/9337/55493+++"),
            Remittance::Unstructured("+++090/9337/55493+++".into())
        );
        assert!(matches!(
            remittance(hu, "RF18539007547034"),
            Remittance::Structured { issuer: "ISO", .. }
        ));
        assert!(matches!(
            remittance(crate::countries::UNSUPPORTED, "RF18539007547034"),
            Remittance::Structured { issuer: "ISO", .. }
        ));
    }

    /// OCA account_payment_order: test_invoice_communication_01/02,
    /// test_supplier_refund, test_supplier_refund_reference; test_sct.
    #[test]
    fn communications_as_in_oca() {
        assert_eq!(bill_communication("F1242", &[]), "F1242");
        assert_eq!(bill_communication("R1234", &[]), "R1234");
        assert_eq!(
            bill_communication("F1242", &["R1234".into()]),
            "F1242 R1234"
        );
        assert_eq!(
            bill_communication("F/1234", &["FR/1234".into()]),
            "F/1234 FR/1234"
        );
        assert_eq!(bill_communication("", &[]), "");
        assert_eq!(
            grouped_communication(&["F1341".into(), "F1342".into(), "A1301".into()]),
            "F1341 - F1342 - A1301"
        );
        assert_eq!(grouped_communication(&["x".repeat(200)]).len(), MAX_USTRD);
    }

    #[test]
    fn non_eea_accounts_need_an_address() {
        assert!(!address_required("BE68539007547034"));
        assert!(!address_required("NO9386011117947"));
        assert!(!address_required("fr1420041010050500013m02606"));
        assert!(address_required("CH9300762011623852957"));
        assert!(address_required("GB29NWBK60161331926819"));
        assert!(address_required("MC5811222000010123456789030"));
        // A name or town in another script has no Latin letters left.
        assert_eq!(latin_text("Москва", 35), "");
    }

    #[test]
    fn amounts_have_two_decimals() {
        assert_eq!(amount_text(&"49".parse().unwrap()), "49.00");
        assert_eq!(amount_text(&"1234.5".parse().unwrap()), "1234.50");
    }
}
