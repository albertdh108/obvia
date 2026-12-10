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
use std::fmt::Display;

/// sale | purchase | financial | miscellaneous | opening
#[derive(Debug, PartialEq, Clone)]
pub struct JournalType(String);

impl JournalType {
    pub const VALIDATION_ERROR: &'static str = "Hibás naplótípus";
    pub const ALL: [&'static str; 5] =
        ["sale", "purchase", "financial", "miscellaneous", "opening"];
}

impl ValueObjectData for JournalType {
    type DataType = String;

    fn new(data: &str) -> ValueObjectResult<Option<Self>> {
        let data_trim = data.trim();
        if data_trim.is_empty() {
            Ok(None)
        } else {
            Ok(Some(Self(data_trim.to_owned())))
        }
    }

    fn validate(&self) -> Result<(), ValueObjectError> {
        if Self::ALL.contains(&self.0.as_str()) {
            Ok(())
        } else {
            Err(ValueObjectError::InvalidInput(Self::VALIDATION_ERROR))
        }
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for JournalType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
