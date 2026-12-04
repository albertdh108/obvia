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

//! Peppol participant identifiers (`scheme:value`, schemes from the EAS
//! code list) per country. This is the first piece of the country packs of
//! docs/european-standard.md: each country says which identifier its
//! companies use on Peppol; the VAT number scheme is the fallback.

use std::fmt::Display;

/// A participant identifier such as `0208:0123456749`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    pub scheme: String,
    pub value: String,
}

impl Display for Participant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.scheme, self.value)
    }
}

impl Participant {
    pub fn parse(text: &str) -> Option<Participant> {
        let (scheme, value) = text.trim().split_once(':')?;
        (scheme.len() == 4 && scheme.chars().all(|c| c.is_ascii_digit()) && !value.is_empty()).then(
            || Participant {
                scheme: scheme.to_string(),
                value: value.to_string(),
            },
        )
    }
}

/// The EAS scheme of the VAT number of a country (`9925` for BE:VAT).
pub fn vat_scheme(country: &str) -> Option<&'static str> {
    Some(match country {
        "AT" => "9914",
        "BE" => "9925",
        "BG" => "9926",
        "CY" => "9928",
        "CZ" => "9929",
        "DE" => "9930",
        "EE" => "9931",
        "GR" | "EL" => "9933",
        "HR" => "9934",
        "IE" => "9935",
        "LT" => "9937",
        "LU" => "9938",
        "LV" => "9939",
        "MT" => "9943",
        "NL" => "9944",
        "PL" => "9945",
        "PT" => "9946",
        "RO" => "9947",
        "SI" => "9949",
        "SK" => "9950",
        "ES" => "9920",
        "FR" => "9957",
        "HU" => "9910",
        "IT" => "0211",
        _ => return None,
    })
}

/// A Belgian enterprise number (10 digits, starting with 0 or 1) from a
/// VAT number such as `BE0123456749`, or from a bare number.
pub fn belgian_enterprise_number(text: &str) -> Option<String> {
    let compact: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    let digits = compact.strip_prefix("BE").unwrap_or(&compact);
    (digits.len() == 10
        && digits.starts_with(['0', '1'])
        && digits.chars().all(|c| c.is_ascii_digit()))
    .then(|| digits.to_string())
}

/// The country of a VAT number from its prefix (`BE0123456749` -> `BE`).
pub fn vat_country(vat_number: &str) -> Option<String> {
    let prefix: String = vat_number
        .trim()
        .chars()
        .take(2)
        .collect::<String>()
        .to_uppercase();
    (prefix.len() == 2 && prefix.chars().all(|c| c.is_ascii_uppercase())).then_some(prefix)
}

/// The legal registration (BT-30 / BT-47) of a party: scheme and number.
pub fn legal_registration(country: &str, vat_number: Option<&str>) -> Option<Participant> {
    match country {
        "BE" => vat_number
            .and_then(belgian_enterprise_number)
            .map(|value| Participant {
                scheme: "0208".into(),
                value,
            }),
        _ => None,
    }
}

/// The Peppol identifier of a party of `country` with this VAT number:
/// the country's own registration where it has one, else its VAT scheme.
pub fn participant_for(country: &str, vat_number: Option<&str>) -> Option<Participant> {
    let vat_number = vat_number.map(str::trim).filter(|v| !v.is_empty());
    if let Some(registration) = legal_registration(country, vat_number) {
        return Some(registration);
    }
    by_vat_scheme(country, vat_number?)
}

/// The identifier under the VAT scheme of the number's country, with the
/// country code in front of the number (`9925:BE0123456749`).
fn by_vat_scheme(country: &str, vat_number: &str) -> Option<Participant> {
    let value = normalize_vat(vat_number, country)?;
    let scheme = vat_scheme(&vat_country(&value)?)?;
    Some(Participant {
        scheme: scheme.into(),
        value,
    })
}

/// A VAT number with the country code in front, compact and capitalised:
/// `0123.456.749` of a Belgian party becomes `BE0123456749`, a Greek one
/// gets `EL`. None when it has no prefix and the country is unknown.
pub fn normalize_vat(vat_number: &str, country: &str) -> Option<String> {
    let compact: String = vat_number
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    if compact.is_empty() {
        return None;
    }
    if vat_country(&compact).is_some() {
        return Some(compact);
    }
    let country = country.trim().to_uppercase();
    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let prefix = if country == "GR" {
        "EL".to_string()
    } else {
        country
    };
    Some(format!("{prefix}{compact}"))
}

/// Every identifier a party may be registered under, the preferred one
/// first: the country's own registration, then the VAT scheme (a Belgian
/// company can be on Peppol as `0208:` and/or `9925:`).
pub fn candidates(country: &str, vat_number: Option<&str>) -> Vec<Participant> {
    let mut found: Vec<Participant> = participant_for(country, vat_number).into_iter().collect();
    let vat_number = vat_number.map(str::trim).filter(|v| !v.is_empty());
    if let Some(by_vat) = vat_number.and_then(|v| by_vat_scheme(country, v))
        && !found.contains(&by_vat)
    {
        found.push(by_vat);
    }
    found
}

/// The VAT numbers that identify the sender of a received document: its
/// VAT number, and for a Belgian enterprise number (`0208:`) the BE VAT
/// number made of it. Compact and capitalised.
pub fn sender_vat_numbers(vat_number: Option<&str>, sender: Option<&Participant>) -> Vec<String> {
    let compact = |v: &str| -> String {
        v.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_uppercase()
    };
    let mut found = Vec::new();
    if let Some(vat) = vat_number.map(compact).filter(|v| !v.is_empty()) {
        found.push(vat);
    }
    if let Some(p) = sender {
        let from_id = match p.scheme.as_str() {
            "0208" => belgian_enterprise_number(&p.value).map(|n| format!("BE{n}")),
            scheme
                if (scheme.starts_with("99") || scheme == "0211")
                    && vat_country(&p.value).is_some() =>
            {
                Some(compact(&p.value))
            }
            _ => None,
        };
        if let Some(v) = from_id
            && !found.contains(&v)
        {
            found.push(v);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_belgium_uses_the_enterprise_number() {
        let p = participant_for("BE", Some("BE 0123.456.749")).unwrap();
        assert_eq!(p.to_string(), "0208:0123456749");
        assert_eq!(
            participant_for("BE", Some("0123456749"))
                .unwrap()
                .to_string(),
            "0208:0123456749"
        );
    }

    #[test]
    fn test_other_countries_fall_back_to_the_vat_scheme() {
        assert_eq!(
            participant_for("NL", Some("NL123456789B01"))
                .unwrap()
                .to_string(),
            "9944:NL123456789B01"
        );
        // The VAT number's own country counts, not the address.
        assert_eq!(
            participant_for("BE", Some("DE123456789"))
                .unwrap()
                .to_string(),
            "9930:DE123456789"
        );
        assert_eq!(participant_for("US", Some("123")), None);
        assert_eq!(participant_for("NL", None), None);
    }

    #[test]
    fn test_parse() {
        assert_eq!(
            Participant::parse("0208:0123456749"),
            Some(Participant {
                scheme: "0208".into(),
                value: "0123456749".into()
            })
        );
        assert_eq!(Participant::parse("BE0123456749"), None);
        assert_eq!(Participant::parse("208:1"), None);
    }

    #[test]
    fn test_candidates_and_sender_numbers() {
        let found: Vec<String> = candidates("BE", Some("BE 0123.456.749"))
            .iter()
            .map(|p| p.to_string())
            .collect();
        assert_eq!(found, vec!["0208:0123456749", "9925:BE0123456749"]);
        let found: Vec<String> = candidates("NL", Some("NL123456789B01"))
            .iter()
            .map(|p| p.to_string())
            .collect();
        assert_eq!(found, vec!["9944:NL123456789B01"]);
        assert!(candidates("BE", None).is_empty());
        let sender = Participant::parse("0208:0123456749");
        assert_eq!(
            sender_vat_numbers(None, sender.as_ref()),
            vec!["BE0123456749".to_string()]
        );
        assert_eq!(
            sender_vat_numbers(Some("be0123456749"), sender.as_ref()),
            vec!["BE0123456749".to_string()]
        );
    }

    #[test]
    fn test_vat_without_country_prefix() {
        assert_eq!(
            normalize_vat("0123.456.749", "BE").as_deref(),
            Some("BE0123456749")
        );
        assert_eq!(
            normalize_vat("be 0123456749", "NL").as_deref(),
            Some("BE0123456749")
        );
        assert_eq!(
            normalize_vat("094259216", "GR").as_deref(),
            Some("EL094259216")
        );
        assert_eq!(normalize_vat("0123456749", ""), None);
        let found: Vec<String> = candidates("BE", Some("0123.456.749"))
            .iter()
            .map(|p| p.to_string())
            .collect();
        assert_eq!(found, vec!["0208:0123456749", "9925:BE0123456749"]);
        let found: Vec<String> = candidates("NL", Some("123456789B01"))
            .iter()
            .map(|p| p.to_string())
            .collect();
        assert_eq!(found, vec!["9944:NL123456789B01"]);
    }
}
