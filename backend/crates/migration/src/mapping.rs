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

//! Columns to fields (Odoo: the column mapping of base_import). A mapping
//! is a field key per column index; the screen shows the suggestion, the
//! user changes it, and a template keeps it for the next file.

use crate::messages::{FIELD_NOT_MAPPED, SEPARATOR_INVALID, UNKNOWN_COLUMN, UNKNOWN_FIELD};
use crate::targets::{Problem, Row, Target, fill};
use crate::values::{DateOrder, normalize};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;

/// Field key to the index of its column (0 = the first column).
pub type Mapping = BTreeMap<String, usize>;

/// How a file is read (kept per job and in templates).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct Options {
    /// `;`, `,`, `\t` or `|`.
    pub separator: String,
    /// The first line holds the column names.
    pub header: bool,
    /// `,` or `.`.
    pub decimal: String,
    pub dates: DateOrder,
    /// Match records without an external id by VAT number, reference or
    /// name (Odoo always creates a new record).
    pub match_existing: bool,
    /// Accounts: create an account missing from the Obvia chart.
    pub create_accounts: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            separator: ";".into(),
            header: true,
            decimal: ",".into(),
            dates: DateOrder::Dmy,
            match_existing: true,
            create_accounts: true,
        }
    }
}

impl Options {
    pub fn separator_byte(&self) -> Result<u8, Problem> {
        match self.separator.as_str() {
            ";" => Ok(b';'),
            "," => Ok(b','),
            "\t" | "\\t" | "tab" => Ok(b'\t'),
            "|" => Ok(b'|'),
            _ => Err(Problem::error(Some("separator"), SEPARATOR_INVALID)),
        }
    }

    pub fn decimal_char(&self) -> char {
        if self.decimal == "." { '.' } else { ',' }
    }
}

/// The field a column name suggests: its key or one of its synonyms,
/// compared without case, accents, spaces or punctuation.
fn field_for(target: Target, column: &str) -> Option<&'static str> {
    let name = normalize(column);
    if name.is_empty() {
        return None;
    }
    // Odoo exports a relation as `field/id` (its external id) or
    // `field/name`: the part before the slash names the field.
    let base = column.split('/').next().map(normalize).unwrap_or_default();
    let fields = target.fields();
    fields
        .iter()
        .find(|f| normalize(f.key) == name || f.synonyms.contains(&name.as_str()))
        .or_else(|| {
            fields
                .iter()
                .find(|f| normalize(f.key) == base || f.synonyms.contains(&base.as_str()))
        })
        .map(|f| f.key)
}

/// The suggested mapping: each column to the field its name suggests,
/// each field once (the first column wins).
pub fn suggest(target: Target, columns: &[String]) -> Mapping {
    let mut mapping = Mapping::new();
    for (index, column) in columns.iter().enumerate() {
        if let Some(field) = field_for(target, column) {
            mapping.entry(field.to_string()).or_insert(index);
        }
    }
    mapping
}

/// The problems of a mapping: unknown fields or columns, and required
/// fields without a column.
pub fn check(target: Target, columns: usize, mapping: &Mapping) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (field, column) in mapping {
        if !target.fields().iter().any(|f| f.key == field) {
            problems.push(Problem::error(None, fill(UNKNOWN_FIELD, &[field])));
        }
        if *column >= columns {
            problems.push(Problem::error(
                Some(field),
                fill(UNKNOWN_COLUMN, &[&(column + 1).to_string()]),
            ));
        }
    }
    for field in target.fields().iter().filter(|f| f.required) {
        if !mapping.contains_key(field.key) {
            problems.push(Problem::error(
                Some(field.key),
                fill(FIELD_NOT_MAPPED, &[field.key]),
            ));
        }
    }
    problems
}

/// A data row of the file as the target reads it.
pub fn apply(target: Target, mapping: &Mapping, number: usize, record: &[String]) -> Row {
    let mut row = Row {
        number,
        ..Row::default()
    };
    for field in target.fields() {
        if let Some(index) = mapping.get(field.key) {
            row.values
                .insert(field.key, record.get(*index).cloned().unwrap_or_default());
        }
    }
    row
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn cols(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn headers_in_four_languages_and_odoo_exports_are_recognised() {
        let m = suggest(
            Target::Contacts,
            &cols(&[
                "Naam",
                "BTW-nummer",
                "E-mail",
                "Postcode",
                "Gemeente",
                "Land",
            ]),
        );
        assert_eq!(m.get("name"), Some(&0));
        assert_eq!(m.get("vat_number"), Some(&1));
        assert_eq!(m.get("email"), Some(&2));
        assert_eq!(m.get("postal_code"), Some(&3));
        let odoo = suggest(
            Target::Contacts,
            &cols(&["id", "name", "vat", "country_id/code", "is_company"]),
        );
        assert_eq!(odoo.get("external_id"), Some(&0));
        assert_eq!(odoo.get("vat_number"), Some(&2));
        assert_eq!(odoo.get("country_code"), Some(&3));
        let fr = suggest(Target::Products, &cols(&["Nom", "Prix de vente", "TVA"]));
        assert_eq!(fr.get("name"), Some(&0));
        assert_eq!(fr.get("sale_price"), Some(&1));
        assert_eq!(fr.get("vat_rate"), Some(&2));
    }

    #[test]
    fn a_field_takes_the_first_column_and_unknown_headers_stay_free() {
        let m = suggest(Target::Contacts, &cols(&["name", "Name", "remarks"]));
        assert_eq!(m.len(), 1);
        assert_eq!(m.get("name"), Some(&0));
    }

    #[test]
    fn check_reports_missing_required_and_bad_columns() {
        let mut m = Mapping::new();
        m.insert("email".into(), 5);
        m.insert("bogus".into(), 0);
        let problems = check(Target::Contacts, 2, &m);
        assert!(
            problems
                .iter()
                .any(|p| p.message == fill(FIELD_NOT_MAPPED, &["name"]))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.message == fill(UNKNOWN_FIELD, &["bogus"]))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.message == fill(UNKNOWN_COLUMN, &["6"]))
        );
    }

    #[test]
    fn apply_takes_only_mapped_fields() {
        let mut m = Mapping::new();
        m.insert("name".into(), 1);
        m.insert("email".into(), 3);
        let row = apply(
            Target::Contacts,
            &m,
            7,
            &cols(&["x", "Zonnebloem Proef BV", "y"]),
        );
        assert_eq!(row.number, 7);
        assert_eq!(row.text("name"), Some("Zonnebloem Proef BV"));
        assert!(row.has("email"));
        assert_eq!(row.text("email"), None);
        assert!(!row.has("phone"));
    }

    #[test]
    fn options_read_separators() {
        let mut o = Options::default();
        assert_eq!(o.separator_byte().unwrap(), b';');
        o.separator = "tab".into();
        assert_eq!(o.separator_byte().unwrap(), b'\t');
        o.separator = "x".into();
        assert!(o.separator_byte().is_err());
    }

    /// The example files of `docs/migration.md`, as the server reads them.
    pub(crate) const EXAMPLES: &[(Target, &str, &str)] = &[
        (
            Target::Contacts,
            "contacts.csv",
            include_str!("../../../../docs/examples/migration/contacts.csv"),
        ),
        (
            Target::Products,
            "products.csv",
            include_str!("../../../../docs/examples/migration/products.csv"),
        ),
        (
            Target::Accounts,
            "accounts.csv",
            include_str!("../../../../docs/examples/migration/accounts.csv"),
        ),
        (
            Target::OpeningBalance,
            "opening_balance.csv",
            include_str!("../../../../docs/examples/migration/opening_balance.csv"),
        ),
        (
            Target::OpenItems,
            "open_items.csv",
            include_str!("../../../../docs/examples/migration/open_items.csv"),
        ),
        (
            Target::Stock,
            "stock.csv",
            include_str!("../../../../docs/examples/migration/stock.csv"),
        ),
    ];

    #[test]
    fn every_column_of_the_example_files_is_suggested() {
        for (target, name, content) in EXAMPLES {
            let header = content.lines().next().unwrap();
            let columns: Vec<String> = header.split(';').map(str::to_string).collect();
            let m = suggest(*target, &columns);
            assert_eq!(m.len(), columns.len(), "{name}: {m:?}");
            assert!(check(*target, columns.len(), &m).is_empty(), "{name}");
        }
    }
}
