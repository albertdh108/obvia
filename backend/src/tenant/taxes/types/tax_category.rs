/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

#[derive(Debug, PartialEq, Clone)]
pub struct TaxCategory(String);

impl TaxCategory {
    pub const VALIDATION_ERROR: &'static str = "Hibás adó kategória";
    pub const COUNTRY_ERROR: &'static str = "Ez az adókategória nem használható ebben az országban";

    /// Whether the category belongs to the system of `country_code`: the
    /// national categories of its pack (Hungary), else the European ones.
    pub fn fits_country(category: &str, country_code: &str) -> bool {
        match crate::countries::pack(country_code).tax_categories() {
            Some(national) => national.iter().any(|c| c.code == category),
            None => crate::countries::eu::is_general_vat_category(category),
        }
    }
}

impl ValueObjectData for TaxCategory {
    type DataType = String;

    fn new(data: &str) -> ValueObjectResult<Option<Self>> {
        let data_trim = data.trim();
        if !data_trim.is_empty() {
            Ok(Some(Self(data_trim.to_owned())))
        } else {
            Ok(None)
        }
    }
    fn validate(&self) -> Result<(), ValueObjectError> {
        // The European categories, or those of a pack (Hungary).
        let code = self.0.as_str();
        if crate::countries::eu::is_general_vat_category(code)
            || crate::countries::packs()
                .iter()
                .filter_map(|p| p.tax_categories())
                .any(|national| national.iter().any(|c| c.code == code))
        {
            Ok(())
        } else {
            Err(ValueObjectError::InvalidInput(Self::VALIDATION_ERROR))
        }
    }

    fn get_data(&self) -> &Self::DataType {
        &self.0
    }
}

impl Display for TaxCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_european_categories_fit_every_country_but_hungary() {
        assert!("K".parse::<ValueObjectRequired<TaxCategory>>().is_ok());
        assert!(TaxCategory::fits_country("K", "BE"));
        assert!(!TaxCategory::fits_country("K", "HU"));
        assert!(TaxCategory::fits_country("AK", "HU"));
        assert!(!TaxCategory::fits_country("AK", "BE"));
    }

    #[test]
    fn test_valid() {
        let category = "AK".parse::<ValueObjectRequired<TaxCategory>>().unwrap();
        assert_eq!(category.as_str().unwrap(), "AK");
    }
    #[test]
    fn test_invalid() {
        let category = "invalid".parse::<ValueObjectRequired<TaxCategory>>();
        assert!(category.is_err());
    }
}
