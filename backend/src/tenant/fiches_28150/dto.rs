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

use crate::tenant::fiches_28150::model::BeneficiaryData;
use crate::tenant::fiches_28150::rules::parse_national_number;
use crate::tenant::vat_returns::dto::{DATE_INVALID, ID_INVALID, YEAR_INVALID};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Map, Value};
use uuid::Uuid;

pub const NAME_TOO_LONG: &str = "A név legfeljebb 50 karakter lehet";
pub const BIRTH_PLACE_TOO_LONG: &str = "A születési hely legfeljebb 255 karakter lehet";
pub const PROFESSION_TOO_LONG: &str = "A foglalkozás legfeljebb 100 karakter lehet";
pub const BIRTH_DATE_FUTURE: &str = "A születési dátum nem lehet a jövőben";
pub const YEAR_TOO_EARLY: &str = "A Belcotax-on-web JSON-fájl 2026-tól érhető el";

/// `?customer_id=&full=`
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct CustomerQuery {
    #[serde(default)]
    pub customer_id: String,
    /// "true": with the full national register number (edit form only).
    #[serde(default)]
    pub full: String,
}

impl CustomerQuery {
    pub fn full(&self) -> bool {
        matches!(self.full.trim(), "true" | "1")
    }
}

/// `?year=`
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    #[serde(default)]
    pub year: String,
}

/// `?year=&email=&phone=`: the contact person of the file.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct JsonlQuery {
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
}

/// The 281.50 part of a supplier's form. Fields as typed.
#[derive(Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct BeneficiaryInput {
    #[serde(default)]
    pub customer_id: String,
    #[serde(default)]
    pub is_beneficiary: bool,
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub last_name: String,
    /// Belgian national register (or BIS) number; dots and dashes allowed.
    #[serde(default)]
    pub national_number: String,
    /// YYYY-MM-DD or empty.
    #[serde(default)]
    pub birth_date: String,
    #[serde(default)]
    pub birth_place: String,
    #[serde(default)]
    pub profession: String,
}

impl std::fmt::Debug for BeneficiaryInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BeneficiaryInput")
            .field("customer_id", &self.customer_id)
            .field("is_beneficiary", &self.is_beneficiary)
            .finish_non_exhaustive()
    }
}

/// The checked input: the supplier, and its data when the flag is set.
pub type CheckedBeneficiary = (Uuid, Option<BeneficiaryData>);

impl BeneficiaryInput {
    /// Checks the fields; errors per field (Hungarian, as stored).
    pub fn check(&self, today: NaiveDate) -> Result<CheckedBeneficiary, Value> {
        self.check_with(today, true)
    }

    /// Checks the fields before the contact exists (its id may be empty),
    /// so the contact and its 281.50 data are saved all or nothing.
    pub fn check_fields(&self, today: NaiveDate) -> Result<(), Value> {
        self.check_with(today, false).map(|_| ())
    }

    fn check_with(&self, today: NaiveDate, needs_id: bool) -> Result<CheckedBeneficiary, Value> {
        let mut errors = Map::new();
        let customer_id = match self.customer_id.trim() {
            "" if !needs_id => Ok(Uuid::nil()),
            text => Uuid::parse_str(text),
        };
        if customer_id.is_err() {
            errors.insert("customer_id".into(), ID_INVALID.into());
        }
        let mut text = |field: &str, value: &str, max: usize, message: &'static str| {
            let value = value.trim().to_string();
            if value.chars().count() > max {
                errors.insert(field.into(), message.into());
            }
            value
        };
        let first_name = text("first_name", &self.first_name, 50, NAME_TOO_LONG);
        let last_name = text("last_name", &self.last_name, 50, NAME_TOO_LONG);
        let birth_place = text("birth_place", &self.birth_place, 255, BIRTH_PLACE_TOO_LONG);
        let profession = text("profession", &self.profession, 100, PROFESSION_TOO_LONG);
        let national_number = parse_national_number(&self.national_number).unwrap_or_else(|e| {
            errors.insert("national_number".into(), e.into());
            None
        });
        let birth_date = match self.birth_date.trim() {
            "" => None,
            text => match NaiveDate::parse_from_str(text, "%Y-%m-%d") {
                Ok(date) if date > today => {
                    errors.insert("birth_date".into(), BIRTH_DATE_FUTURE.into());
                    None
                }
                Ok(date) => Some(date),
                Err(_) => {
                    errors.insert("birth_date".into(), DATE_INVALID.into());
                    None
                }
            },
        };
        let Ok(customer_id) = customer_id else {
            return Err(errors.into());
        };
        if !self.is_beneficiary {
            // Unsetting the flag forgets the data: nothing else to check.
            return Ok((customer_id, None));
        }
        if !errors.is_empty() {
            return Err(errors.into());
        }
        Ok((
            customer_id,
            Some(BeneficiaryData {
                first_name,
                last_name,
                national_number,
                birth_date,
                birth_place,
                profession,
            }),
        ))
    }
}

pub fn parse_customer_id(query: &CustomerQuery) -> Result<Uuid, Value> {
    Uuid::parse_str(query.customer_id.trim())
        .map_err(|_| serde_json::json!({"customer_id": ID_INVALID}))
}

pub fn parse_year(text: &str) -> Result<i32, Value> {
    match text.trim().parse::<i32>() {
        Ok(year) if (2000..=9999).contains(&year) => Ok(year),
        _ => Err(serde_json::json!({"year": YEAR_INVALID})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()
    }

    fn valid_number() -> String {
        let base = 850730033_u64;
        format!("{base:09}{:02}", 97 - base % 97)
    }

    fn input() -> BeneficiaryInput {
        BeneficiaryInput {
            customer_id: Uuid::from_u128(5).to_string(),
            is_beneficiary: true,
            first_name: " Jan ".into(),
            last_name: "Peeters".into(),
            national_number: valid_number(),
            birth_date: "1985-07-30".into(),
            birth_place: "Leuven".into(),
            profession: "Spreker".into(),
        }
    }

    #[test]
    fn a_valid_beneficiary() {
        let (id, data) = input().check(today()).unwrap();
        assert_eq!(id, Uuid::from_u128(5));
        let data = data.unwrap();
        assert_eq!(data.first_name, "Jan");
        assert_eq!(data.national_number, Some(valid_number()));
        assert_eq!(data.birth_date, NaiveDate::from_ymd_opt(1985, 7, 30));
    }

    #[test]
    fn errors_per_field() {
        let wrong = BeneficiaryInput {
            national_number: "12345678901".into(),
            birth_date: "2030-01-01".into(),
            first_name: "x".repeat(51),
            ..input()
        };
        assert_eq!(
            wrong.check(today()).unwrap_err(),
            json!({
                "national_number": crate::tenant::fiches_28150::rules::NATIONAL_NUMBER_INVALID,
                "birth_date": BIRTH_DATE_FUTURE,
                "first_name": NAME_TOO_LONG,
            })
        );
        // Unsetting the flag ignores the rest.
        let off = BeneficiaryInput {
            is_beneficiary: false,
            ..wrong
        };
        assert_eq!(off.check(today()).unwrap(), (Uuid::from_u128(5), None));
        let no_id = BeneficiaryInput {
            customer_id: "x".into(),
            ..input()
        };
        assert_eq!(
            no_id.check(today()).unwrap_err(),
            json!({"customer_id": ID_INVALID})
        );
    }

    #[test]
    fn the_debug_text_hides_the_number() {
        let text = format!("{:?}", input());
        assert!(!text.contains(&valid_number()));
        let (_, data) = input().check(today()).unwrap();
        assert!(!format!("{data:?}").contains(&valid_number()));
    }

    #[test]
    fn years() {
        assert_eq!(parse_year(" 2026 "), Ok(2026));
        assert!(parse_year("26x").is_err());
    }
}
