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

//! The EU level (`countries/eu/`): what holds in every member state,
//! written once.
//!
//! Greece: its ISO code is GR, its VAT numbers start with EL (Directive
//! 2006/112/EC art. 215). The list is keyed by ISO code and holds the VAT
//! prefix next to it. Northern Ireland (XI) is not a member state; it is a
//! separate entry because EU VAT rules apply there to goods only.

use crate::countries::dated::DatedList;
use chrono::NaiveDate;
use regex::Regex;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// A member state, or another area with EU VAT rules (XI).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VatArea {
    pub name: String,
    /// The prefix of its VAT numbers (EL for Greece).
    pub vat_prefix: String,
    /// The characters after the prefix (regular expression, whole match).
    pub vat_format: String,
    /// EU VAT rules for goods only (Northern Ireland).
    #[serde(default)]
    pub goods_only: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberStatesFile {
    member_states: serde_json::Value,
    other_vat_areas: serde_json::Value,
}

fn list<T: serde::de::DeserializeOwned>(file: &str, value: &serde_json::Value) -> DatedList<T> {
    DatedList::parse(&value.to_string()).unwrap_or_else(|e| panic!("countries/eu/{file}: {e:?}"))
}

static AREAS: LazyLock<(DatedList<VatArea>, DatedList<VatArea>)> = LazyLock::new(|| {
    let file: MemberStatesFile =
        serde_json::from_str(include_str!("../../../countries/eu/member_states.json"))
            .expect("countries/eu/member_states.json");
    (
        list("member_states.json", &file.member_states),
        list("member_states.json", &file.other_vat_areas),
    )
});

static FORMATS: LazyLock<HashMap<String, Regex>> = LazyLock::new(|| {
    let (members, others) = &*AREAS;
    members
        .entries()
        .iter()
        .chain(others.entries())
        .map(|e| {
            let regex = Regex::new(&format!("^(?:{})$", e.value.vat_format))
                .unwrap_or_else(|err| panic!("vat_format of {}: {err}", e.key));
            (format!("{}@{}", e.key, e.valid_from), regex)
        })
        .collect()
});

/// The date to use where a caller has no document date yet: today. For the
/// member states of today this gives what the code did before the list was
/// data.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// The member states on a date (ISO code as key).
pub fn member_states(on: NaiveDate) -> impl Iterator<Item = (&'static str, &'static VatArea)> {
    AREAS.0.on(on).map(|e| (e.key.as_str(), &e.value))
}

/// Whether `prefix` is the VAT prefix of a member state on `on` (EL, not
/// GR; not XI).
pub fn is_member_vat_prefix(prefix: &str, on: NaiveDate) -> bool {
    member_states(on).any(|(_, m)| m.vat_prefix == prefix)
}

/// Whether `prefix` is the VAT prefix of a member state or of another area
/// with EU VAT rules (XI) on `on`.
pub fn is_eu_vat_prefix(prefix: &str, on: NaiveDate) -> bool {
    is_member_vat_prefix(prefix, on) || AREAS.1.on(on).any(|e| e.value.vat_prefix == prefix)
}

/// Whether `prefix` is the VAT prefix of an area with EU VAT rules for
/// goods only on `on` (XI, Northern Ireland): its numbers are not valid for
/// services.
pub fn is_goods_only_vat_prefix(prefix: &str, on: NaiveDate) -> bool {
    let (members, others) = &*AREAS;
    members
        .on(on)
        .chain(others.on(on))
        .any(|e| e.value.vat_prefix == prefix && e.value.goods_only)
}

/// Whether `prefix` is the VAT prefix or the ISO code of a member state
/// (EL and GR both count for Greece; not XI). For VAT numbers typed with the
/// ISO code.
pub fn is_member_prefix_or_code(prefix: &str, on: NaiveDate) -> bool {
    member_states(on).any(|(code, m)| m.vat_prefix == prefix || code == prefix)
}

/// Whether a VAT number has the format of its area (prefix and the
/// characters after it). Format only: whether the number exists is for
/// VIES.
pub fn vat_number_format_ok(vat_number: &str, on: NaiveDate) -> bool {
    let compact: String = vat_number
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '*')
        .collect::<String>()
        .to_uppercase();
    let (Some(prefix), Some(rest)) = (compact.get(..2), compact.get(2..)) else {
        return false;
    };
    let (members, others) = &*AREAS;
    members
        .on(on)
        .chain(others.on(on))
        .filter(|e| e.value.vat_prefix == prefix)
        .any(|e| FORMATS[&format!("{}@{}", e.key, e.valid_from)].is_match(rest))
}

// ------------------------------------------------------------ VAT categories

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VatCategory {
    pub name: String,
    /// For every member state; false: only for a named territory (L, M).
    pub general: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CategoriesFile {
    vat_categories: serde_json::Value,
}

static CATEGORIES: LazyLock<DatedList<VatCategory>> = LazyLock::new(|| {
    let file: CategoriesFile =
        serde_json::from_str(include_str!("../../../countries/eu/vat_categories.json"))
            .expect("countries/eu/vat_categories.json");
    list("vat_categories.json", &file.vat_categories)
});

/// Whether `code` is one of the general VAT categories of EN 16931 (S, Z,
/// E, AE, K, G, O), the ones Obvia offers outside Hungary.
pub fn is_general_vat_category(code: &str) -> bool {
    CATEGORIES
        .value_at(code, today())
        .is_some_and(|c| c.general)
}

// ------------------------------------------------------- identifier schemes

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IdentifierScheme {
    /// Peppol EAS code.
    pub eas: String,
    /// ISO code of the country.
    pub country: String,
    /// "vat" (VAT number) or "register" (company register).
    pub kind: String,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SchemesFile {
    identifier_schemes: serde_json::Value,
}

static SCHEMES: LazyLock<DatedList<IdentifierScheme>> = LazyLock::new(|| {
    let file: SchemesFile = serde_json::from_str(include_str!(
        "../../../countries/eu/identifier_schemes.json"
    ))
    .expect("countries/eu/identifier_schemes.json");
    list("identifier_schemes.json", &file.identifier_schemes)
});

/// The EAS scheme of the VAT numbers of a country, by ISO code or VAT
/// prefix (GR and EL both give Greece's).
pub fn vat_scheme(country: &str, on: NaiveDate) -> Option<&'static str> {
    let iso = if country == "EL" { "GR" } else { country };
    SCHEMES
        .on(on)
        .find(|e| e.value.kind == "vat" && e.value.country == iso)
        .map(|e| e.value.eas.as_str())
}

/// The EAS scheme of the company register of a country (0208 in Belgium).
pub fn register_scheme(country: &str, on: NaiveDate) -> Option<&'static str> {
    SCHEMES
        .on(on)
        .find(|e| e.value.kind == "register" && e.value.country == country)
        .map(|e| e.value.eas.as_str())
}

// --------------------------------------------------------------------- IBAN

/// Whether a compact IBAN (no spaces, upper case) has the shape and check
/// digits of ISO 13616: two letters, two digits, up to 30 characters, the
/// rearranged number modulo 97 equal to 1.
pub fn iban_valid(iban: &str) -> bool {
    // ASCII first: the slices below are byte positions.
    let shape = iban.is_ascii()
        && iban.len() >= 15
        && iban.len() <= 34
        && iban[..2].bytes().all(|b| b.is_ascii_uppercase())
        && iban[2..4].bytes().all(|b| b.is_ascii_digit())
        && iban.bytes().all(|b| b.is_ascii_alphanumeric());
    shape && mod97(&format!("{}{}", &iban[4..], &iban[..4])) == Some(1)
}

/// The number written with A = 10 ... Z = 35, modulo 97.
fn mod97(text: &str) -> Option<u32> {
    let mut rest: u32 = 0;
    for c in text.chars() {
        let value = c.to_digit(36)?;
        for digit in value.to_string().chars() {
            rest = (rest * 10 + digit.to_digit(10)?) % 97;
        }
    }
    Some(rest)
}

// ------------------------------------------------------------- RF reference

/// The RF creditor reference (ISO 11649) of a reference of 1 to 21 letters
/// and digits: "RF", two check digits, the reference.
pub fn rf_reference(reference: &str) -> Option<String> {
    let reference = reference.trim().to_uppercase();
    if reference.is_empty()
        || reference.len() > 21
        || !reference.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return None;
    }
    let check = 98 - mod97(&format!("{reference}RF00"))?;
    Some(format!("RF{check:02}{reference}"))
}

/// Whether a text is a valid RF creditor reference (spaces allowed).
pub fn rf_valid(text: &str) -> bool {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    // Byte slices below: anything not ASCII is no reference.
    compact.is_ascii()
        && compact.len() >= 5
        && compact.len() <= 25
        && compact.starts_with("RF")
        && compact[2..4].bytes().all(|b| b.is_ascii_digit())
        && compact[4..].bytes().all(|b| b.is_ascii_alphanumeric())
        && mod97(&format!("{}{}", &compact[4..], &compact[..4])) == Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// The three lists the code had before (vat_return, purchases, 281.50),
    /// as they were.
    const OLD_VAT_RETURN: [&str; 28] = [
        "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "EL", "ES", "FI", "FR", "HR", "HU", "IE",
        "IT", "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK", "XI",
    ];
    const OLD_PURCHASES: [&str; 27] = [
        "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "EL", "ES", "FI", "FR", "HR", "HU", "IE",
        "IT", "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK",
    ];
    const OLD_FICHES: [&str; 28] = [
        "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "EL", "GR", "ES", "FI", "FR", "HR", "HU",
        "IE", "IT", "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK",
    ];

    fn all_prefixes() -> Vec<String> {
        let mut all = Vec::new();
        for a in b'A'..=b'Z' {
            for b in b'A'..=b'Z' {
                all.push(String::from_utf8(vec![a, b]).unwrap());
            }
        }
        all
    }

    #[test]
    fn today_the_one_list_answers_as_the_three_old_ones() {
        let on = today();
        for prefix in all_prefixes() {
            let p = prefix.as_str();
            assert_eq!(is_eu_vat_prefix(p, on), OLD_VAT_RETURN.contains(&p), "{p}");
            assert_eq!(
                is_member_vat_prefix(p, on),
                OLD_PURCHASES.contains(&p),
                "{p}"
            );
            assert_eq!(
                is_member_prefix_or_code(p, on),
                OLD_FICHES.contains(&p),
                "{p}"
            );
        }
        assert_eq!(member_states(on).count(), 27);
    }

    #[test]
    fn the_list_follows_the_dates() {
        assert!(is_member_vat_prefix("GB", date("2020-12-31")));
        assert!(!is_member_vat_prefix("GB", date("2021-01-01")));
        assert!(!is_eu_vat_prefix("XI", date("2020-12-31")));
        assert!(is_eu_vat_prefix("XI", date("2021-01-01")));
        assert!(!is_member_vat_prefix("HR", date("2013-06-30")));
        assert!(is_member_vat_prefix("HR", date("2013-07-01")));
        assert_eq!(member_states(date("2020-06-30")).count(), 28);
    }

    #[test]
    fn vat_number_formats() {
        let on = date("2027-01-01");
        for ok in [
            "BE0123456749",
            "BE 1123.456.789",
            "NL123456789B01",
            "nl 123456789b01",
            "DE123456789",
            "FRXX123456789",
            "EL123456789",
            "ATU12345678",
            "IE1234567T",
            "IE1234567WA",
            "XI123456789",
            "ESX1234567X",
        ] {
            assert!(vat_number_format_ok(ok, on), "{ok}");
        }
        for wrong in [
            "BE2123456789",
            "BE012345674",
            "NL123456789",
            "GR123456789",
            "DE12345678",
            "AT12345678",
            "XX123",
            "B",
            "",
        ] {
            assert!(!vat_number_format_ok(wrong, on), "{wrong}");
        }
        assert!(vat_number_format_ok("GB123456789", date("2020-12-31")));
        assert!(!vat_number_format_ok("GB123456789", on));
    }

    #[test]
    fn general_vat_categories_are_the_seven_of_before() {
        let general: Vec<&str> = CATEGORIES
            .on(today())
            .filter(|e| e.value.general)
            .map(|e| e.key.as_str())
            .collect();
        assert_eq!(general, vec!["AE", "E", "G", "K", "O", "S", "Z"]);
        assert!(!is_general_vat_category("L"));
        assert!(!is_general_vat_category("AK"));
    }

    #[test]
    fn vat_schemes_as_before() {
        let on = today();
        let old = [
            ("AT", "9914"),
            ("BE", "9925"),
            ("BG", "9926"),
            ("CY", "9928"),
            ("CZ", "9929"),
            ("DE", "9930"),
            ("EE", "9931"),
            ("GR", "9933"),
            ("EL", "9933"),
            ("HR", "9934"),
            ("IE", "9935"),
            ("LT", "9937"),
            ("LU", "9938"),
            ("LV", "9939"),
            ("MT", "9943"),
            ("NL", "9944"),
            ("PL", "9945"),
            ("PT", "9946"),
            ("RO", "9947"),
            ("SI", "9949"),
            ("SK", "9950"),
            ("ES", "9920"),
            ("FR", "9957"),
            ("HU", "9910"),
            ("IT", "0211"),
        ];
        for prefix in all_prefixes() {
            let expected = old.iter().find(|(c, _)| *c == prefix).map(|(_, s)| *s);
            assert_eq!(vat_scheme(&prefix, on), expected, "{prefix}");
        }
        assert_eq!(register_scheme("BE", on), Some("0208"));
        assert_eq!(register_scheme("NL", on), None);
    }

    #[test]
    fn iban_check() {
        assert!(iban_valid("BE68539007547034"));
        assert!(iban_valid("NL91ABNA0417164300"));
        assert!(!iban_valid("BE68539007547035"));
        assert!(!iban_valid("be68539007547034"));
        assert!(!iban_valid("BE6853900754"));
    }

    #[test]
    fn rf_reference_iso_11649() {
        // The example of the standard.
        assert_eq!(
            rf_reference("539007547034").as_deref(),
            Some("RF18539007547034")
        );
        assert!(rf_valid("RF18 5390 0754 7034"));
        assert!(rf_valid("rf18539007547034"));
        assert!(!rf_valid("RF19539007547034"));
        assert!(!rf_valid("RF18"));
        // Not ASCII: false, no panic on a cut inside a character.
        assert!(!rf_valid("RF1é…"));
        assert!(!rf_valid("RFé1234"));
        assert!(!rf_valid("RF18 5390 0754 703é"));
        for reference in ["1", "ABC", "2027000001", "A1B2C3D4E5F6G7H8I9J0K"] {
            let rf = rf_reference(reference).unwrap();
            assert!(rf_valid(&rf), "{rf}");
        }
        assert_eq!(rf_reference(""), None);
        assert_eq!(rf_reference("A1B2C3D4E5F6G7H8I9J0KL"), None);
        assert_eq!(rf_reference("12/34"), None);
    }
}
