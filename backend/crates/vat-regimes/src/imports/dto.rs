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

use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, NaiveDate, Utc};
use obvia::tenant::sales::calc::{fits_amount, parse_decimal};
use obvia::tenant::sales::lines::REQUIRED;
use obvia::tenant::vat_returns::dto::{parse_date, parse_id};
use serde::Deserialize;
use serde_json::{Map, Value};
use uuid::Uuid;

pub const DOCUMENT_NUMBER_TOO_LONG: &str = "A vámokmány száma legfeljebb 100 karakter lehet";

/// A customs declaration as the client sends it; every amount as text.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct ImportDeclarationInput {
    /// Empty on create.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// Required on update: the version that was read.
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub document_number: String,
    /// YYYY-MM-DD.
    #[serde(default)]
    pub declaration_date: String,
    #[serde(default)]
    pub supplier_id: String,
    #[serde(default)]
    pub paid_to_id: String,
    /// Left out: the company's setting (`import_vat_deferral`).
    #[serde(default)]
    pub deferred: Option<bool>,
    #[serde(default)]
    pub customs_value: String,
    #[serde(default)]
    pub duties: String,
    #[serde(default)]
    pub other_costs: String,
    /// Empty: customs value + duties + other costs.
    #[serde(default)]
    pub vat_base: String,
    #[serde(default)]
    pub vat_amount: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub purchase_invoice_ids: Vec<String>,
}

/// A checked declaration, ready to be stored as a draft.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportDraft {
    pub document_number: String,
    pub declaration_date: NaiveDate,
    pub supplier_id: Option<Uuid>,
    pub paid_to_id: Option<Uuid>,
    /// None: the company's setting.
    pub deferred: Option<bool>,
    pub customs_value: BigDecimal,
    pub duties: BigDecimal,
    pub other_costs: BigDecimal,
    pub vat_base: BigDecimal,
    pub vat_amount: BigDecimal,
    pub notes: String,
    pub purchase_invoice_ids: Vec<Uuid>,
}

fn amount(text: &str, field: &str, fields: &mut Map<String, Value>) -> Option<BigDecimal> {
    match parse_decimal(text, 13, 2) {
        Ok(Some(v)) if fits_amount(&v) => Some(v),
        Ok(Some(_)) => {
            fields.insert(field.into(), obvia::tenant::sales::calc::TOO_LARGE.into());
            None
        }
        Ok(None) => Some(BigDecimal::zero()),
        Err(e) => {
            fields.insert(field.into(), e.into());
            None
        }
    }
}

fn optional_id(text: &str, field: &str, fields: &mut Map<String, Value>) -> Option<Uuid> {
    if text.trim().is_empty() {
        return None;
    }
    parse_id(text)
        .map_err(|e| fields.insert(field.into(), e.into()))
        .ok()
}

impl ImportDeclarationInput {
    /// Checks the fields; the errors per field.
    pub fn parse(&self) -> Result<ImportDraft, Map<String, Value>> {
        let mut fields = Map::new();
        let document_number = self.document_number.trim().to_string();
        if document_number.is_empty() {
            fields.insert("document_number".into(), REQUIRED.into());
        } else if document_number.chars().count() > 100 {
            fields.insert("document_number".into(), DOCUMENT_NUMBER_TOO_LONG.into());
        }
        let declaration_date = if self.declaration_date.trim().is_empty() {
            fields.insert("declaration_date".into(), REQUIRED.into());
            None
        } else {
            parse_date(&self.declaration_date)
                .map_err(|e| fields.insert("declaration_date".into(), e.into()))
                .ok()
        };
        let supplier_id = optional_id(&self.supplier_id, "supplier_id", &mut fields);
        let paid_to_id = optional_id(&self.paid_to_id, "paid_to_id", &mut fields);
        let customs_value = amount(&self.customs_value, "customs_value", &mut fields);
        let duties = amount(&self.duties, "duties", &mut fields);
        let other_costs = amount(&self.other_costs, "other_costs", &mut fields);
        let vat_base = if self.vat_base.trim().is_empty() {
            match (&customs_value, &duties, &other_costs) {
                (Some(c), Some(d), Some(o)) => Some(c + d + o),
                _ => None,
            }
        } else {
            amount(&self.vat_base, "vat_base", &mut fields)
        };
        let vat_amount = if self.vat_amount.trim().is_empty() {
            fields.insert("vat_amount".into(), REQUIRED.into());
            None
        } else {
            amount(&self.vat_amount, "vat_amount", &mut fields)
        };
        let mut purchase_invoice_ids = Vec::new();
        for text in &self.purchase_invoice_ids {
            match parse_id(text) {
                Ok(id) if !purchase_invoice_ids.contains(&id) => purchase_invoice_ids.push(id),
                Ok(_) => {}
                Err(e) => {
                    fields.insert("purchase_invoice_ids".into(), e.into());
                }
            }
        }
        match (
            declaration_date,
            customs_value,
            duties,
            other_costs,
            vat_base,
            vat_amount,
        ) {
            (
                Some(declaration_date),
                Some(customs_value),
                Some(duties),
                Some(other_costs),
                Some(vat_base),
                Some(vat_amount),
            ) if fields.is_empty() => Ok(ImportDraft {
                document_number,
                declaration_date,
                supplier_id,
                paid_to_id,
                deferred: self.deferred,
                customs_value,
                duties,
                other_costs,
                vat_base: vat_base.with_scale(2),
                vat_amount,
                notes: self.notes.trim().to_string(),
                purchase_invoice_ids,
            }),
            _ => Err(fields),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn input() -> ImportDeclarationInput {
        ImportDeclarationInput {
            document_number: "26BEH1000000123456".into(),
            declaration_date: "2027-01-20".into(),
            customs_value: "1000,00".into(),
            duties: "27.00".into(),
            other_costs: "183".into(),
            vat_amount: "254.10".into(),
            ..Default::default()
        }
    }

    /// Art. 34-36 WBTW: the base of the import is the customs value plus
    /// duties and the costs up to the first destination; an empty base is
    /// their sum.
    #[test]
    fn test_parse_fills_the_base_art_34_36() {
        let draft = input().parse().unwrap();
        assert_eq!(draft.vat_base, BigDecimal::from_str("1210.00").unwrap());
        assert_eq!(draft.deferred, None);
        let mut typed = input();
        typed.vat_base = "1200.00".into();
        assert_eq!(
            typed.parse().unwrap().vat_base,
            BigDecimal::from_str("1200.00").unwrap()
        );
    }

    #[test]
    fn test_parse_errors_per_field() {
        let bad = ImportDeclarationInput {
            document_number: " ".into(),
            declaration_date: "20-01-2027".into(),
            customs_value: "1e9".into(),
            paid_to_id: "x".into(),
            purchase_invoice_ids: vec!["y".into()],
            ..Default::default()
        };
        let fields = bad.parse().unwrap_err();
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                "customs_value",
                "declaration_date",
                "document_number",
                "paid_to_id",
                "purchase_invoice_ids",
                "vat_amount"
            ]
        );
    }
}
