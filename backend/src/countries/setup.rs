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

//! What a pack installs when a new company chooses it (onboarding, step A7
//! in `docs/country-pack.md`): `countries/<cc>/setup.json` (currency,
//! languages, chart template, identifiers to ask, default accounts) and
//! `countries/<cc>/vat_rates.json` (the VAT rates, dated).

use crate::countries::dated::{Dated, DatedList, Source};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The identifiers onboarding asks for. `registration_number`: the number
/// in the company register (NL: KvK-nummer), checked by the pack.
pub const IDENTIFIERS: [&str; 3] = ["vat_number", "registration_number", "iban"];

/// The invoicing settings a pack can fill with an account of its chart.
pub const ACCOUNT_SETTINGS: [&str; 8] = [
    "receivable",
    "revenue",
    "vat",
    "payable",
    "deductible_vat",
    "suspense",
    "vat_settlement_payable",
    "vat_settlement_recoverable",
];

/// `setup.json` of a pack.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// ISO 4217: the default currency of new records.
    pub currency: String,
    /// The languages a company of the country can choose (invoices,
    /// journal names); the first is the default.
    pub languages: Vec<String>,
    /// The chart template installed, if the pack has one.
    pub chart_template: Option<String>,
    /// The identifiers asked for (and required): of [`IDENTIFIERS`].
    pub identifiers: Vec<String>,
    /// Invoicing setting (of [`ACCOUNT_SETTINGS`]) to account code.
    pub accounts: BTreeMap<String, String>,
    /// The account of the bank journal made with the IBAN.
    pub bank_account: Option<String>,
    /// Manual VAT grids of the return (typed in, not from documents) to the
    /// account the settlement entry books them on (the Netherlands: 1d
    /// privégebruik on 1515). A typed-in VAT grid the settlement books
    /// needs one.
    #[serde(default)]
    pub manual_vat_accounts: BTreeMap<String, String>,
    pub source: Source,
}

/// One VAT rate a pack installs.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VatRate {
    /// The category: European (UNCL5305) or of the pack.
    pub category: String,
    /// The rate in percent; `None`: no rate applies (exempt, reverse charge).
    pub rate: Option<String>,
    /// The default rate of new lines.
    #[serde(default)]
    pub default: bool,
    /// The description per language.
    pub description: BTreeMap<String, String>,
    /// EN 16931 BT-121 (VATEX), for Peppol.
    #[serde(default)]
    pub exemption_reason_code: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupFile {
    setup: Setup,
}

fn parse_setup(path: &str, json: &str) -> Setup {
    serde_json::from_str::<SetupFile>(json)
        .unwrap_or_else(|e| panic!("countries/{path}: {e}"))
        .setup
}

fn parse_rates(path: &str, json: &str) -> DatedList<VatRate> {
    let value: serde_json::Value =
        serde_json::from_str(json).unwrap_or_else(|e| panic!("countries/{path}: {e}"));
    DatedList::parse(&value["vat_rates"].to_string())
        .unwrap_or_else(|e| panic!("countries/{path}: {e:?}"))
}

pub static BE: LazyLock<Setup> = LazyLock::new(|| {
    parse_setup(
        "be/setup.json",
        include_str!("../../../countries/be/setup.json"),
    )
});
pub static HU: LazyLock<Setup> = LazyLock::new(|| {
    parse_setup(
        "hu/setup.json",
        include_str!("../../../countries/hu/setup.json"),
    )
});
pub static NL: LazyLock<Setup> = LazyLock::new(|| {
    parse_setup(
        "nl/setup.json",
        include_str!("../../../countries/nl/setup.json"),
    )
});
/// The setup file of a country, also of a pack not yet offered (its
/// account choices hold for a company already on it, e.g. the accounts of
/// the typed-in VAT grids).
pub fn of_country(country: &str) -> Option<&'static Setup> {
    match country {
        "BE" => Some(&BE),
        "HU" => Some(&HU),
        "NL" => Some(&NL),
        _ => None,
    }
}

pub static BE_RATES: LazyLock<DatedList<VatRate>> = LazyLock::new(|| {
    parse_rates(
        "be/vat_rates.json",
        include_str!("../../../countries/be/vat_rates.json"),
    )
});
pub static HU_RATES: LazyLock<DatedList<VatRate>> = LazyLock::new(|| {
    parse_rates(
        "hu/vat_rates.json",
        include_str!("../../../countries/hu/vat_rates.json"),
    )
});

pub static NL_RATES: LazyLock<DatedList<VatRate>> = LazyLock::new(|| {
    parse_rates(
        "nl/vat_rates.json",
        include_str!("../../../countries/nl/vat_rates.json"),
    )
});

/// The rates of a list valid on `on`.
pub fn rates_on(list: &'static DatedList<VatRate>, on: NaiveDate) -> Vec<&'static Dated<VatRate>> {
    list.on(on).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::{packs, selectable};
    use pretty_assertions::assert_eq;

    fn rates_on_list(list: &DatedList<VatRate>, on: NaiveDate) -> Vec<&Dated<VatRate>> {
        list.on(on).collect()
    }

    /// The rates of the packs that are not complete yet (no code reads them
    /// yet): one default on every date, categories of the country, a text
    /// in every language of the screens, a decimal rate.
    #[test]
    fn rates_of_unfinished_packs_are_consistent() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../countries");
        let dates = ["2014-01-15", "2020-08-01", "2023-06-01", "2027-01-15"];
        for folder in crate::countries::unfinished_pack_folders() {
            let country = folder.to_uppercase();
            let country = country.as_str();
            let path = format!("{folder}/vat_rates.json");
            let Ok(text) = std::fs::read_to_string(root.join(&path)) else {
                continue;
            };
            let list = parse_rates(&path, &text);
            for date in dates {
                let on: NaiveDate = date.parse().unwrap();
                let rates = rates_on_list(&list, on);
                assert!(!rates.is_empty(), "{country} {date}");
                assert_eq!(
                    rates.iter().filter(|r| r.value.default).count(),
                    1,
                    "{country} {date}"
                );
                for rate in rates {
                    let v = &rate.value;
                    assert!(
                        crate::tenant::taxes::types::TaxCategory::fits_country(
                            &v.category,
                            country
                        ),
                        "{country} {}",
                        rate.key
                    );
                    for language in ["nl", "fr", "en", "hu"] {
                        assert!(v.description.contains_key(language), "{}", rate.key);
                    }
                    if let Some(r) = &v.rate {
                        r.parse::<bigdecimal::BigDecimal>().unwrap();
                    }
                }
            }
        }
    }

    /// The Hungarian general rate on a date: 20, 25 and 27 % (review of
    /// A5-A8); the 18 % rate only from 1 July 2009; one default on every
    /// date.
    #[test]
    fn hungarian_rates_follow_the_law() {
        let rates = |date: &str| -> Vec<(String, bool)> {
            let on: NaiveDate = date.parse().unwrap();
            rates_on(&HU_RATES, on)
                .into_iter()
                .filter_map(|r| r.value.rate.clone().map(|v| (v, r.value.default)))
                .collect()
        };
        let default = |date: &str| {
            let all = rates(date);
            assert_eq!(all.iter().filter(|(_, d)| *d).count(), 1, "{date}");
            all.into_iter().find(|(_, d)| *d).unwrap().0
        };
        assert_eq!(default("2009-06-30"), "20");
        assert_eq!(default("2009-07-01"), "25");
        assert_eq!(default("2011-12-31"), "25");
        assert_eq!(default("2012-01-01"), "27");
        assert_eq!(default("2027-01-15"), "27");
        assert!(!rates("2009-06-30").iter().any(|(r, _)| r == "18"));
        assert!(rates("2009-07-01").iter().any(|(r, _)| r == "18"));
        assert!(rates("2008-01-01").iter().any(|(r, _)| r == "5"));
    }

    /// Every complete pack can set up a company, with consistent data.
    #[test]
    fn every_selectable_pack_has_a_valid_setup() {
        let on = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        for pack in selectable() {
            let setup = pack.setup().unwrap_or_else(|| panic!("{}", pack.country()));
            assert!(!setup.languages.is_empty());
            for language in &setup.languages {
                assert!(["nl", "fr", "en", "hu"].contains(&language.as_str()));
            }
            for id in &setup.identifiers {
                assert!(IDENTIFIERS.contains(&id.as_str()), "{id}");
            }
            for key in setup.accounts.keys() {
                assert!(ACCOUNT_SETTINGS.contains(&key.as_str()), "{key}");
            }
            if let Some(name) = &setup.chart_template {
                let chart = pack
                    .chart_template(name, on)
                    .unwrap_or_else(|| panic!("{name}"));
                let codes: Vec<String> = serde_json::from_str::<Vec<serde_json::Value>>(chart)
                    .unwrap()
                    .iter()
                    .map(|a| a["code"].as_str().unwrap().to_string())
                    .collect();
                for code in setup
                    .accounts
                    .values()
                    .chain(setup.bank_account.iter())
                    .chain(setup.manual_vat_accounts.values())
                {
                    assert!(codes.contains(code), "{code} not in {name}");
                }
            } else {
                assert!(setup.accounts.is_empty() && setup.bank_account.is_none());
                assert!(setup.manual_vat_accounts.is_empty());
            }
            let rates = pack.vat_rates(on);
            assert!(!rates.is_empty(), "{}", pack.country());
            assert_eq!(
                rates.iter().filter(|r| r.value.default).count(),
                1,
                "{}",
                pack.country()
            );
            for rate in rates {
                let v = &rate.value;
                assert!(
                    crate::tenant::taxes::types::TaxCategory::fits_country(
                        &v.category,
                        pack.country()
                    ),
                    "{}",
                    rate.key
                );
                for language in &setup.languages {
                    assert!(v.description.contains_key(language), "{}", rate.key);
                }
                if let Some(r) = &v.rate {
                    r.parse::<bigdecimal::BigDecimal>().unwrap();
                }
            }
        }
        for pack in packs() {
            assert_eq!(
                pack.setup().is_some(),
                pack.selectable(),
                "{}",
                pack.country()
            );
        }
    }
}
