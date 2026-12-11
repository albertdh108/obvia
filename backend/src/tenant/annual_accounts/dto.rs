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

//! Inputs of the annual-account API: every field as typed (strings), checked
//! here with errors per field.

use crate::tenant::annual_accounts::figures::book_codes;
use crate::tenant::annual_accounts::pack::{Model, Period};
use crate::tenant::annual_accounts::xbrl::{LISTS, Lists, Officer, enterprise_number_valid};
use crate::tenant::vat_returns::dto::{DATE_INVALID, ID_INVALID};
use bigdecimal::{BigDecimal, Signed};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

pub const REQUIRED: &str = "A mező kitöltése kötelező";
pub const TOO_LONG: &str = "Túl hosszú szöveg";
pub const MODEL_INVALID: &str = "Ismeretlen beszámolóminta";
pub const LEGAL_FORM_INVALID: &str = "Ismeretlen jogi forma";
pub const COURT_INVALID: &str = "Ismeretlen bíróság";
pub const FUNCTION_INVALID: &str = "Ismeretlen tisztség";
pub const KIND_INVALID: &str = "Hibás típus";
pub const ENTERPRISE_NUMBER_INVALID: &str = "Hibás vállalkozásszám (10 számjegy, 97-es ellenőrzés)";
pub const COUNTRY_INVALID: &str = "Hibás országkód (két betű, pl. BE)";
pub const MANDATE_INVALID: &str = "A megbízatás vége nem lehet a kezdete előtt";
pub const CELL_NOT_EDITABLE: &str = "Ez a rovat nem tölthető ki kézzel";
pub const AMOUNT_FORMAT: &str = "Adjon meg egy összeget legfeljebb két tizedessel";
pub const AMOUNT_NOT_NEGATIVE: &str = "Az összeg nem lehet negatív";
pub const AMOUNT_NOT_POSITIVE: &str = "Az összeg nem lehet pozitív";
pub const WHOLE_NUMBER: &str = "Adjon meg egy nem negatív egész számot";
pub const ONE_DECIMAL: &str = "Adjon meg egy nem negatív számot legfeljebb egy tizedessel";
pub const OFFICER_DUPLICATE: &str = "Ez a név már szerepel a listában";
pub const PREVIOUS_DATES_INVALID: &str =
    "Az előző év vége a tárgyév kezdete előtt, a kezdete előtte legyen";

/// `?fiscal_year_id=`
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    #[serde(default)]
    pub fiscal_year_id: String,
    /// `/get` only: show the annual account in another model than the one
    /// saved (not saved).
    #[serde(default)]
    pub model: Option<String>,
}

pub fn parse_year_id(query: &YearQuery) -> Result<Uuid, Value> {
    Uuid::parse_str(query.fiscal_year_id.trim())
        .map_err(|_| serde_json::json!({"fiscal_year_id": ID_INVALID}))
}

fn date(text: &str) -> Result<Option<NaiveDate>, &'static str> {
    match text.trim() {
        "" => Ok(None),
        t => NaiveDate::parse_from_str(t, "%Y-%m-%d")
            .map(Some)
            .map_err(|_| DATE_INVALID),
    }
}

/// A director or auditor as typed.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct OfficerInput {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub enterprise_number: String,
    #[serde(default)]
    pub function: String,
    #[serde(default)]
    pub mandate_start: String,
    #[serde(default)]
    pub mandate_end: String,
    #[serde(default)]
    pub street: String,
    #[serde(default)]
    pub number: String,
    #[serde(default)]
    pub r#box: String,
    #[serde(default)]
    pub postal_code: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub country: String,
}

/// `PUT /company`
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct CompanyInput {
    #[serde(default)]
    pub legal_form: String,
    #[serde(default)]
    pub court: String,
    /// YYYY-MM-DD or empty.
    #[serde(default)]
    pub last_deed_date: String,
    #[serde(default)]
    pub officers: Vec<OfficerInput>,
}

/// The checked company data.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckedCompany {
    pub legal_form: String,
    pub court: String,
    pub last_deed_date: Option<NaiveDate>,
    pub officers: Vec<Officer>,
}

impl CompanyInput {
    pub fn check(&self) -> Result<CheckedCompany, Value> {
        let mut errors = Map::new();
        let legal_form = self.legal_form.trim().to_string();
        if !legal_form.is_empty() && !Lists::has(&LISTS.legal_forms, &legal_form) {
            errors.insert("legal_form".into(), LEGAL_FORM_INVALID.into());
        }
        let court = self.court.trim().to_string();
        if !court.is_empty() && !Lists::has(&LISTS.courts, &court) {
            errors.insert("court".into(), COURT_INVALID.into());
        }
        let last_deed_date = date(&self.last_deed_date).unwrap_or_else(|e| {
            errors.insert("last_deed_date".into(), e.into());
            None
        });
        let mut officers = Vec::new();
        for (i, o) in self.officers.iter().enumerate() {
            let mut err = |field: &str, message: &'static str| {
                errors.insert(format!("officers.{i}.{field}"), message.into());
            };
            let mut text = |field: &str, value: &str, max: usize, required: bool| {
                let value = value.trim().to_string();
                if required && value.is_empty() {
                    err(field, REQUIRED);
                } else if value.chars().count() > max {
                    err(field, TOO_LONG);
                }
                value
            };
            let kind = o.kind.trim().to_string();
            let person = kind == "person";
            let name = text("name", &o.name, 120, true);
            let first_name = text("first_name", &o.first_name, 60, person);
            let street = text("street", &o.street, 120, false);
            let number = text("number", &o.number, 20, false);
            let r#box = text("box", &o.r#box, 20, false);
            let postal_code = text("postal_code", &o.postal_code, 20, false);
            let city = text("city", &o.city, 80, false);
            let mut err = |field: &str, message: &'static str| {
                errors.insert(format!("officers.{i}.{field}"), message.into());
            };
            if kind != "person" && kind != "company" {
                err("kind", KIND_INVALID);
            }
            let enterprise_number: String = o
                .enterprise_number
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            if !person && !enterprise_number_valid(&enterprise_number) {
                err("enterprise_number", ENTERPRISE_NUMBER_INVALID);
            }
            let function = o.function.trim().to_string();
            if !Lists::has(&LISTS.functions, &function) {
                err("function", FUNCTION_INVALID);
            }
            let country = match o.country.trim() {
                "" => "BE".to_string(),
                c => c.to_uppercase(),
            };
            if country.len() != 2 || !country.chars().all(|c| c.is_ascii_uppercase()) {
                err("country", COUNTRY_INVALID);
            }
            let start = date(&o.mandate_start).unwrap_or_else(|e| {
                err("mandate_start", e);
                None
            });
            let end = date(&o.mandate_end).unwrap_or_else(|e| {
                err("mandate_end", e);
                None
            });
            if let (Some(s), Some(e)) = (start, end)
                && e < s
            {
                err("mandate_end", MANDATE_INVALID);
            }
            // Names identify the officers in the XBRL file (typed members).
            let same = |other: &Officer| {
                other.kind == kind
                    && other.name.to_lowercase() == name.to_lowercase()
                    && (!person || other.first_name.to_lowercase() == first_name.to_lowercase())
            };
            if !name.is_empty() && officers.iter().any(same) {
                err("name", OFFICER_DUPLICATE);
            }
            officers.push(Officer {
                kind,
                name,
                first_name: if person { first_name } else { String::new() },
                enterprise_number: if person {
                    String::new()
                } else {
                    enterprise_number
                },
                function,
                mandate_start: start,
                mandate_end: end,
                street,
                number,
                r#box,
                postal_code,
                city,
                country,
            });
        }
        if errors.is_empty() {
            Ok(CheckedCompany {
                legal_form,
                court,
                last_deed_date,
                officers,
            })
        } else {
            Err(errors.into())
        }
    }
}

/// `PUT /save`
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct SaveInput {
    #[serde(default)]
    pub fiscal_year_id: String,
    #[serde(default)]
    pub model: String,
    /// YYYY-MM-DD or empty.
    #[serde(default)]
    pub meeting_date: String,
    #[serde(default)]
    pub no_employees: bool,
    /// Rubric code to value, this year.
    #[serde(default)]
    pub current: BTreeMap<String, String>,
    /// Rubric code to value, last year.
    #[serde(default)]
    pub previous: BTreeMap<String, String>,
    /// Dates of last year when it is neither in Obvia nor read from a
    /// filing (YYYY-MM-DD or empty).
    #[serde(default)]
    pub previous_start: String,
    #[serde(default)]
    pub previous_end: String,
    /// Last year's amounts are identical to the ones published; `null`:
    /// the default (yes when they come from last year's filing).
    #[serde(default)]
    pub previous_identical: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckedSave {
    pub fiscal_year_id: Uuid,
    pub model: Model,
    pub meeting_date: Option<NaiveDate>,
    pub no_employees: bool,
    pub current: BTreeMap<String, String>,
    pub previous: BTreeMap<String, String>,
    pub previous_start: Option<NaiveDate>,
    pub previous_end: Option<NaiveDate>,
    pub previous_identical: Option<bool>,
}

/// A value typed in a cell, checked against its metric. Empty: none.
pub fn check_value(metric: &str, text: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    if !metric.starts_with("met:am")
        && !metric.starts_with("met:int")
        && !metric.starts_with("met:dec")
    {
        return Ok(Some(text));
    }
    let value = BigDecimal::from_str(&text).map_err(|_| AMOUNT_FORMAT)?;
    let (_, scale) = value.as_bigint_and_exponent();
    match metric {
        "met:am1" | "met:am2" | "met:am3" | "met:am4" => {
            if scale > 2 {
                return Err(AMOUNT_FORMAT);
            }
            if metric == "met:am1" && value.is_negative() {
                return Err(AMOUNT_NOT_NEGATIVE);
            }
            if metric == "met:am3" && value.is_positive() {
                return Err(AMOUNT_NOT_POSITIVE);
            }
            Ok(Some(value.with_scale(2).to_string()))
        }
        m if m.starts_with("met:dec") => {
            if scale > 1 || value.is_negative() {
                return Err(ONE_DECIMAL);
            }
            Ok(Some(value.with_scale(1).to_string()))
        }
        _ => {
            if scale > 0 || value.is_negative() {
                return Err(WHOLE_NUMBER);
            }
            Ok(Some(value.with_scale(0).to_string()))
        }
    }
}

/// A code of last year's column that the books of this year give: the
/// fixed assets at the start of the year (8059P), which have no cell this
/// year.
pub fn opening_code(model: Model, code: &str) -> bool {
    code.ends_with('P') && model.pack().cell(code, Period::Current).is_none()
}

impl SaveInput {
    /// `previous_editable`: whether last year's book figures may be typed
    /// in (no previous year in Obvia).
    pub fn check(
        &self,
        previous_editable: bool,
        year_start: NaiveDate,
    ) -> Result<CheckedSave, Value> {
        let mut errors = Map::new();
        let fiscal_year_id = Uuid::parse_str(self.fiscal_year_id.trim());
        if fiscal_year_id.is_err() {
            errors.insert("fiscal_year_id".into(), ID_INVALID.into());
        }
        let model = Model::parse(self.model.trim());
        if model.is_none() {
            errors.insert("model".into(), MODEL_INVALID.into());
        }
        let meeting_date = date(&self.meeting_date).unwrap_or_else(|e| {
            errors.insert("meeting_date".into(), e.into());
            None
        });
        let (Ok(fiscal_year_id), Some(model)) = (fiscal_year_id, model) else {
            return Err(errors.into());
        };
        let books = book_codes(model);
        let pack = model.pack();
        let mut values = |period: Period, input: &BTreeMap<String, String>| {
            let mut out = BTreeMap::new();
            let key = if period == Period::Current {
                "current"
            } else {
                "previous"
            };
            for (code, text) in input {
                let field = format!("{key}.{code}");
                let Some(cell) = pack.cell(code, period) else {
                    errors.insert(field, CELL_NOT_EDITABLE.into());
                    continue;
                };
                let from_books = books.contains(code)
                    && (period == Period::Current
                        || !previous_editable
                        || opening_code(model, code));
                if from_books {
                    if !text.trim().is_empty() {
                        errors.insert(field, CELL_NOT_EDITABLE.into());
                    }
                    continue;
                }
                match check_value(&cell.metric, text) {
                    Ok(Some(v)) => {
                        out.insert(code.clone(), v);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        errors.insert(field, e.into());
                    }
                }
            }
            out
        };
        let current = values(Period::Current, &self.current);
        let previous = values(Period::Previous, &self.previous);
        let previous_start = date(&self.previous_start).unwrap_or_else(|e| {
            errors.insert("previous_start".into(), e.into());
            None
        });
        let previous_end = date(&self.previous_end).unwrap_or_else(|e| {
            errors.insert("previous_end".into(), e.into());
            None
        });
        match (previous_start, previous_end) {
            (Some(s), Some(e)) if s >= e || e >= year_start => {
                errors.insert("previous_end".into(), PREVIOUS_DATES_INVALID.into());
            }
            (Some(_), None) => {
                errors.insert("previous_end".into(), REQUIRED.into());
            }
            (None, Some(_)) => {
                errors.insert("previous_start".into(), REQUIRED.into());
            }
            _ => {}
        }
        if !errors.is_empty() {
            return Err(errors.into());
        }
        Ok(CheckedSave {
            fiscal_year_id,
            model,
            meeting_date,
            no_employees: self.no_employees,
            current,
            previous,
            previous_start,
            previous_end,
            previous_identical: self.previous_identical,
        })
    }
}

/// `POST /previous_filing`: last year's XBRL file as text.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct PreviousFilingInput {
    #[serde(default)]
    pub fiscal_year_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub content: String,
}
