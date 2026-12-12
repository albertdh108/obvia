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

//! Address formats: which fields an address has in a country, in which
//! order, which are required, their labels (keys of the screens' language
//! files) and whether the postal code finds the place. A pack has its own
//! format (`countries/<cc>/address.json`); a country without a pack uses
//! the international one (`countries/address.json`), as before the packs.

use crate::countries::dated::Source;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// How the address is written on one line.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    /// "Kerkstraat 20 bus 3, BE-3400 Landen".
    StreetFirst,
    /// "HU1132 Budapest, Váci út 1111. A épület, ..." (upstream layout).
    Hungarian,
}

/// One field of the address form.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddressField {
    /// Column of the address (`postal_code`, `name_of_public_space`, ...).
    pub field: String,
    /// Key of the label in the screens' language files.
    pub label: String,
    /// Required for the address types it belongs to.
    pub required: bool,
    /// The address types that have this field; empty: every type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// Example shown in the empty field, as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Example shown in the empty field, as a key of the language files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder_key: Option<String>,
}

impl AddressField {
    /// Whether an address of `address_type` has this field.
    pub fn applies_to(&self, address_type: &str) -> bool {
        self.types.is_empty() || self.types.iter().any(|t| t == address_type)
    }
}

/// The address format of a country.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddressFormat {
    pub line_style: LineStyle,
    /// Address types (`full_address`, `topographic_number`, `mailbox`); the
    /// first is the default.
    pub types: Vec<String>,
    /// The place can be filled in from the postal code.
    pub postal_code_lookup: bool,
    /// The fields in the order of the form.
    pub fields: Vec<AddressField>,
    /// The column that holds the house number addition (the Dutch
    /// huisnummertoevoeging, e.g. "A" of "20 A"), written right after the
    /// house number; `None`: the country has no such field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub house_number_addition: Option<String>,
    pub source: Source,
}

impl AddressFormat {
    /// The house number with its addition, when the format has one
    /// ("20" and "A" give "20 A").
    pub fn house_number_with_addition(
        &self,
        house_number: Option<&str>,
        columns: impl Fn(&str) -> Option<String>,
    ) -> Option<String> {
        let addition = self
            .house_number_addition
            .as_deref()
            .and_then(&columns)
            .filter(|a| !a.trim().is_empty());
        let parts: Vec<String> = [house_number.map(str::to_string), addition]
            .into_iter()
            .flatten()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// The required fields of an address of `address_type`.
    pub fn required(&self, address_type: &str) -> impl Iterator<Item = &str> {
        self.fields
            .iter()
            .filter(move |f| f.required && f.applies_to(address_type))
            .map(|f| f.field.as_str())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    address_format: AddressFormat,
}

fn parse(path: &str, text: &str) -> AddressFormat {
    serde_json::from_str::<File>(text)
        .unwrap_or_else(|e| panic!("countries/{path}: {e}"))
        .address_format
}

pub static BE: LazyLock<AddressFormat> = LazyLock::new(|| {
    parse(
        "be/address.json",
        include_str!("../../../countries/be/address.json"),
    )
});
pub static HU: LazyLock<AddressFormat> = LazyLock::new(|| {
    parse(
        "hu/address.json",
        include_str!("../../../countries/hu/address.json"),
    )
});
pub static NL: LazyLock<AddressFormat> = LazyLock::new(|| {
    parse(
        "nl/address.json",
        include_str!("../../../countries/nl/address.json"),
    )
});
/// For countries without a pack.
pub static INTERNATIONAL: LazyLock<AddressFormat> = LazyLock::new(|| {
    parse(
        "address.json",
        include_str!("../../../countries/address.json"),
    )
});

/// The address format of an address in `country` (ISO code): its pack's,
/// else the international one.
pub fn format_for(country: &str) -> &'static AddressFormat {
    crate::countries::pack(country.trim())
        .address_format()
        .unwrap_or(&INTERNATIONAL)
}

/// Every column an address can have besides its type and country.
pub const FIELDS: [&str; 11] = [
    "postal_code",
    "settlement",
    "mailbox",
    "topographic_number",
    "name_of_public_space",
    "type_of_public_space",
    "house_number",
    "building",
    "stairway",
    "floor",
    "door",
];

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn all() -> Vec<(&'static str, &'static AddressFormat)> {
        let mut all: Vec<(&'static str, &'static AddressFormat)> =
            vec![("BE", &BE), ("HU", &HU), ("international", &INTERNATIONAL)];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../countries");
        // The packs that are not complete yet (each on its own branch): no
        // code reads their file yet, so the tests read it here.
        for folder in crate::countries::unfinished_pack_folders() {
            let path = format!("{folder}/address.json");
            let Ok(text) = std::fs::read_to_string(root.join(&path)) else {
                continue;
            };
            let name: &'static str = Box::leak(folder.into_boxed_str());
            all.push((name, Box::leak(Box::new(parse(&path, &text)))));
        }
        all
    }

    #[test]
    fn formats_are_consistent() {
        for (name, format) in all() {
            assert!(!format.types.is_empty(), "{name}");
            for field in &format.fields {
                assert!(
                    FIELDS.contains(&field.field.as_str()),
                    "{name} {}",
                    field.field
                );
                for t in &field.types {
                    assert!(format.types.contains(t), "{name} {t}");
                }
            }
            // The addition is in `building`, a field of the form, and only
            // in a street-first format (the Hungarian line has its own).
            if let Some(column) = &format.house_number_addition {
                assert_eq!(column, "building", "{name}");
                assert_eq!(format.line_style, LineStyle::StreetFirst, "{name}");
                assert!(
                    format.fields.iter().any(|f| &f.field == column),
                    "{name} {column}"
                );
            }
            // The database requires these two in every country.
            for always in ["postal_code", "settlement"] {
                for t in &format.types {
                    assert!(format.required(t).any(|f| f == always), "{name} {always}");
                }
            }
        }
    }

    #[test]
    fn the_house_number_addition() {
        let column = |c: &str| (c == "building").then(|| "A".to_string());
        assert_eq!(
            NL.house_number_with_addition(Some("20"), column),
            Some("20 A".into())
        );
        assert_eq!(
            NL.house_number_with_addition(Some("20"), |_| None),
            Some("20".into())
        );
        assert_eq!(
            NL.house_number_with_addition(Some(" 20 "), |_| Some("  ".into())),
            Some("20".into())
        );
        assert_eq!(NL.house_number_with_addition(None, |_| None), None);
        // Belgium and the international format have none.
        assert_eq!(BE.house_number_addition, None);
        assert_eq!(INTERNATIONAL.house_number_addition, None);
    }

    #[test]
    fn the_format_follows_the_country() {
        assert_eq!(format_for("BE"), &*BE);
        assert_eq!(format_for("HU"), &*HU);
        // Without a pack (or unknown): international.
        assert_eq!(format_for("NL"), &*INTERNATIONAL);
        assert_eq!(format_for("US"), &*INTERNATIONAL);
        assert_eq!(format_for(""), &*INTERNATIONAL);
    }

    #[test]
    fn required_parts_as_before_the_packs() {
        fn req(f: &AddressFormat, t: &str) -> Vec<String> {
            f.required(t).map(str::to_string).collect()
        }
        assert_eq!(
            req(&HU, "full_address"),
            [
                "postal_code",
                "settlement",
                "name_of_public_space",
                "type_of_public_space",
                "house_number"
            ]
        );
        assert_eq!(
            req(&BE, "full_address"),
            [
                "postal_code",
                "settlement",
                "name_of_public_space",
                "house_number"
            ]
        );
        assert_eq!(
            req(&HU, "mailbox"),
            ["postal_code", "settlement", "mailbox"]
        );
    }

    /// The address form of the screens has a copy of the international
    /// format, used until the formats are loaded: the same fields, labels,
    /// types and examples.
    #[test]
    fn the_screens_have_the_international_format() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../frontend/src/components/modules/countries/lib/use_countries.ts");
        let text = std::fs::read_to_string(path).unwrap();
        let start = text
            .find("BUILT_IN_INTERNATIONAL_FORMAT: AddressFormat = {")
            .unwrap();
        let block = &text[start..start + text[start..].find("\n};").unwrap()];
        let quoted = |key: &str| -> Vec<String> {
            block
                .split(&format!("{key}: "))
                .skip(1)
                .map(|rest| rest.split('"').nth(1).unwrap_or_default().to_string())
                .collect()
        };
        let fields: Vec<&str> = INTERNATIONAL
            .fields
            .iter()
            .map(|f| f.field.as_str())
            .collect();
        assert_eq!(quoted("field"), fields);
        let labels: Vec<&str> = INTERNATIONAL
            .fields
            .iter()
            .map(|f| f.label.as_str())
            .collect();
        assert_eq!(quoted("label"), labels);
        let examples: Vec<&str> = INTERNATIONAL
            .fields
            .iter()
            .filter_map(|f| f.placeholder_key.as_deref())
            .collect();
        assert_eq!(quoted("placeholder_key"), examples);
        assert!(INTERNATIONAL.fields.iter().all(|f| f.placeholder.is_none()));
        let with_types = INTERNATIONAL
            .fields
            .iter()
            .filter(|f| !f.types.is_empty())
            .count();
        // The format's own types, then those of the fields.
        assert_eq!(
            block.matches("types: [\"full_address\"]").count(),
            1 + with_types
        );
        assert_eq!(INTERNATIONAL.types, ["full_address"]);
        assert!(!INTERNATIONAL.postal_code_lookup);
        let required: Vec<bool> = INTERNATIONAL.fields.iter().map(|f| f.required).collect();
        let shown: Vec<bool> = block
            .split("required: ")
            .skip(1)
            .map(|rest| rest.starts_with("true"))
            .collect();
        assert_eq!(shown, required);
    }

    /// Every label of a format is in the four language files of the screens.
    #[test]
    fn labels_are_in_the_language_files() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend/src/i18n/locales");
        for lang in ["en", "fr", "hu", "nl"] {
            let text = std::fs::read_to_string(root.join(format!("{lang}.ts"))).unwrap();
            let start = text.find("\n    address: {").expect("address block");
            let block = &text[start..start + text[start..].find("\n    },").unwrap()];
            for (name, format) in all() {
                for field in &format.fields {
                    for key in [Some(&field.label), field.placeholder_key.as_ref()]
                        .into_iter()
                        .flatten()
                    {
                        let tail = key.strip_prefix("address.").expect("address.*");
                        assert!(
                            block.contains(&format!("\n        {tail}:")),
                            "{lang}: {key} ({name})"
                        );
                    }
                }
            }
        }
    }
}
