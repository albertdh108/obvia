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

//! The Hungarian pack: the behaviour of the upstream Obvia. Its data is in
//! `countries/hu/` (address format, VAT categories), embedded here; the
//! address layout is in [`address`].
//!
//! No payment reference: a Hungarian invoice gets no Belgian structured
//! reference (decision 12 in `docs/country-pack.md`).

pub mod address;

use crate::common::error::RepositoryResult;
use crate::common::model::SelectOption;
use crate::countries::dated::Source;
use crate::countries::{CountryPack, NationalTaxCategory};
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxCategoriesFile {
    tax_categories: Vec<NationalTaxCategory>,
    #[allow(dead_code)]
    source: Source,
}

/// `countries/hu/tax_categories.json`.
pub static TAX_CATEGORIES: LazyLock<Vec<NationalTaxCategory>> = LazyLock::new(|| {
    serde_json::from_str::<TaxCategoriesFile>(include_str!(
        "../../../countries/hu/tax_categories.json"
    ))
    .unwrap_or_else(|e| panic!("countries/hu/tax_categories.json: {e}"))
    .tax_categories
});

/// `countries/hu/currency.json`: Áfa tv. 80. § (proposal).
static CURRENCY: std::sync::LazyLock<crate::countries::currency::CurrencyRules> =
    std::sync::LazyLock::new(|| {
        crate::countries::currency::CurrencyRules::parse(include_str!(
            "../../../countries/hu/currency.json"
        ))
        .unwrap_or_else(|e| panic!("countries/hu/currency.json: {e}"))
    });

/// `countries/hu/retention.json`: Számviteli törvény 169. §.
static RETENTION: LazyLock<
    crate::countries::dated::DatedList<crate::countries::retention::RetentionRule>,
> = LazyLock::new(|| {
    crate::countries::retention::parse(include_str!("../../../countries/hu/retention.json"))
        .unwrap_or_else(|e| panic!("countries/hu/retention.json: {e}"))
});

/// Whether `code` is a Hungarian VAT category.
pub fn is_tax_category(code: &str) -> bool {
    TAX_CATEGORIES.iter().any(|c| c.code == code)
}

/// The postal-code lookup of the pack (`postal_code_lookup` in
/// `address.json`): the settlement last saved with this postal code.
pub async fn settlement_by_postal_code(
    pool: &sqlx::PgPool,
    postal_code: &str,
) -> RepositoryResult<Vec<SelectOption>> {
    Ok(sqlx::query_as::<_, SelectOption>(
        r#"
                SELECT settlement as value, '' as title
                FROM address
                WHERE postal_code = $1
                ORDER BY updated_at DESC
                LIMIT 1
            "#,
    )
    .bind(postal_code)
    .fetch_all(pool)
    .await?)
}

/// Sample data of the pack, for the print snapshots and test builders.
pub mod sample {
    /// The country code.
    pub const COUNTRY: &str = "HU";
    /// The Hungarian name of the country.
    pub const COUNTRY_NAME: &str = "Magyarország";
    /// The time zone of the snapshots.
    pub const TIME_ZONE: &str = "Europe/Budapest";
    /// The general VAT category.
    pub const TAX_CATEGORY: &str = "AK";
}

/// Hungary.
pub struct Hungary;

impl CountryPack for Hungary {
    fn country(&self) -> &str {
        "HU"
    }
    fn selectable(&self) -> bool {
        crate::countries::info("HU").complete
    }
    fn address_format(&self) -> Option<&'static crate::countries::address::AddressFormat> {
        Some(&crate::countries::address::HU)
    }
    fn tax_categories(&self) -> Option<&'static [NationalTaxCategory]> {
        Some(&TAX_CATEGORIES)
    }
    fn setup(&self) -> Option<&'static crate::countries::setup::Setup> {
        Some(&crate::countries::setup::HU)
    }
    fn vat_rates(
        &self,
        on: chrono::NaiveDate,
    ) -> Vec<&'static crate::countries::dated::Dated<crate::countries::setup::VatRate>> {
        crate::countries::setup::rates_on(&crate::countries::setup::HU_RATES, on)
    }
    fn currency_rules(&self) -> Option<&'static crate::countries::currency::CurrencyRules> {
        Some(&CURRENCY)
    }
    fn retention(
        &self,
        on: chrono::NaiveDate,
    ) -> Vec<&'static crate::countries::dated::Dated<crate::countries::retention::RetentionRule>>
    {
        RETENTION.on(on).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// The categories upstream Obvia accepted, in its order.
    #[test]
    fn the_categories_of_upstream() {
        let codes: Vec<&str> = TAX_CATEGORIES.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(
            codes,
            [
                "AK",
                "AAM",
                "TAM",
                "KBAET",
                "KBAUK",
                "EAM",
                "NAM",
                "ATK",
                "EUFAD37",
                "EUFADE",
                "EUE",
                "HO",
                "REFUNDABLE_VAT",
                "NONREFUNDABLE_VAT"
            ]
        );
        for c in TAX_CATEGORIES.iter() {
            assert!(
                ["taxable", "exempt", "out_of_scope", "free_of_charge"].contains(&c.group.as_str()),
                "{}",
                c.code
            );
            assert!(!crate::countries::eu::is_general_vat_category(&c.code));
        }
    }

    #[test]
    fn no_payment_reference() {
        assert_eq!(Hungary.payment_reference(2027, 1), None);
    }
}
