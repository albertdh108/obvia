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

/// A journal code: 1 to 10 characters without spaces, e.g. VER.
#[derive(Debug, PartialEq, Clone)]
pub struct Code(String);

impl Code {
    pub const VALIDATION_ERROR: &'static str = "A napló kódja 1–10 karakter lehet, szóköz nélkül";
}

impl ValueObjectData for Code {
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
        if self.0.chars().count() <= 10 && !self.0.chars().any(char::is_whitespace) {
            Ok(())
        } else {
            Err(ValueObjectError::InvalidInput(Self::VALIDATION_ERROR))
        }
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_journal_codes() {
        assert!("VER".parse::<ValueObjectRequired<Code>>().is_ok());
        assert!("ÉRT".parse::<ValueObjectRequired<Code>>().is_ok());
        assert!("BANK KBC".parse::<ValueObjectRequired<Code>>().is_err());
        assert!("ABCDEFGHIJK".parse::<ValueObjectRequired<Code>>().is_err());
    }
}
