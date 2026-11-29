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

use crate::common::value_object::*;
use chrono::NaiveDate;
use std::fmt::Display;

/// A calendar date written as YYYY-MM-DD.
#[derive(Debug, PartialEq, Clone)]
pub struct IsoDate(NaiveDate);

impl IsoDate {
    pub const VALIDATION_ERROR: &'static str = "Hibás dátum formátum!";
}

impl ValueObjectData for IsoDate {
    type DataType = NaiveDate;

    fn new(data: &str) -> ValueObjectResult<Option<Self>> {
        let data = data.trim();
        if data.is_empty() {
            return Ok(None);
        }
        NaiveDate::parse_from_str(data, "%Y-%m-%d")
            .map(|date| Some(Self(date)))
            .map_err(|_| ValueObjectError::InvalidInput(Self::VALIDATION_ERROR))
    }

    fn validate(&self) -> Result<(), ValueObjectError> {
        Ok(())
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for IsoDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.format("%Y-%m-%d"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_iso_date() {
        let date = "2027-01-15"
            .parse::<ValueObjectRequired<IsoDate>>()
            .unwrap();
        assert_eq!(
            *date.as_date_naive().unwrap(),
            NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
        );
        assert!(
            "15/01/2027"
                .parse::<ValueObjectRequired<IsoDate>>()
                .is_err()
        );
        assert!("".parse::<ValueObjectRequired<IsoDate>>().is_err());
    }
}
