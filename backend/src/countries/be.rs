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

//! The Belgian pack: its data in `countries/be/`, embedded here.
//!
//! Large documents that come in versions (the chart of accounts, the VAT
//! return grids, the NBB taxonomy) are files; `versions.json` says which
//! file applies from which date. Small parameters (281.50 threshold and
//! boxes, legal mentions) are dated lists.

pub mod holidays;
pub mod kbo;
pub mod nrn;
pub mod ogm;

use crate::countries::CountryPack;
use crate::countries::dated::{Dated, DatedList};
use crate::tenant::vat_return::pack::Pack as VatReturnPack;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex, PoisonError};

/// Every embedded file of `countries/be/` by its path in that folder.
const FILES: [(&str, &str); 16] = [
    (
        "chart_mar.json",
        include_str!("../../../countries/be/chart_mar.json"),
    ),
    (
        "vat_return_grids.json",
        include_str!("../../../countries/be/vat_return_grids.json"),
    ),
    (
        "vat_return_grids_2010.json",
        include_str!("../../../countries/be/vat_return_grids_2010.json"),
    ),
    (
        "annual_accounts/26.0.15/m87-f.json",
        include_str!("../../../countries/be/annual_accounts/26.0.15/m87-f.json"),
    ),
    (
        "annual_accounts/26.0.15/m81-f.json",
        include_str!("../../../countries/be/annual_accounts/26.0.15/m81-f.json"),
    ),
    (
        "annual_accounts/26.0.15/m07-f.json",
        include_str!("../../../countries/be/annual_accounts/26.0.15/m07-f.json"),
    ),
    (
        "annual_accounts/26.0.15/m01-f.json",
        include_str!("../../../countries/be/annual_accounts/26.0.15/m01-f.json"),
    ),
    (
        "annual_accounts/26.0.15/lists.json",
        include_str!("../../../countries/be/annual_accounts/26.0.15/lists.json"),
    ),
    (
        "annual_accounts/26.0.15/mapping.json",
        include_str!("../../../countries/be/annual_accounts/26.0.15/mapping.json"),
    ),
    (
        "nis_countries.json",
        include_str!("../../../countries/be/nis_countries.json"),
    ),
    (
        "legal_mentions.json",
        include_str!("../../../countries/be/legal_mentions.json"),
    ),
    (
        "late_payment.json",
        include_str!("../../../countries/be/late_payment.json"),
    ),
    (
        "stock_valuation.json",
        include_str!("../../../countries/be/stock_valuation.json"),
    ),
    (
        "assets.json",
        include_str!("../../../countries/be/assets.json"),
    ),
    (
        "retention.json",
        include_str!("../../../countries/be/retention.json"),
    ),
    (
        "currency.json",
        include_str!("../../../countries/be/currency.json"),
    ),
];

fn file(path: &str) -> &'static str {
    FILES
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, text)| *text)
        .unwrap_or_else(|| panic!("countries/be/{path} is not embedded"))
}

fn list<T: serde::de::DeserializeOwned>(file: &str, value: &serde_json::Value) -> DatedList<T> {
    DatedList::parse(&value.to_string()).unwrap_or_else(|e| panic!("countries/be/{file}: {e:?}"))
}

/// The date where a caller has no document date yet (see `eu::today`).
pub fn today() -> NaiveDate {
    crate::countries::eu::today()
}

// ------------------------------------------------------------------- versions

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VersionFile {
    pub file: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TaxonomyVersion {
    pub version: String,
    pub folder: String,
}

struct Versions {
    chart_of_accounts: DatedList<VersionFile>,
    vat_return: DatedList<VersionFile>,
    annual_accounts: DatedList<TaxonomyVersion>,
}

static VERSIONS: LazyLock<Versions> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/be/versions.json"))
            .expect("countries/be/versions.json");
    Versions {
        chart_of_accounts: list("versions.json", &json["chart_of_accounts"]),
        vat_return: list("versions.json", &json["vat_return"]),
        annual_accounts: list("versions.json", &json["annual_accounts"]),
    }
});

/// The chart of accounts `key` ("mar") valid on `on`: its JSON text.
pub fn chart_of_accounts(key: &str, on: NaiveDate) -> Option<&'static str> {
    VERSIONS
        .chart_of_accounts
        .value_at(key, on)
        .map(|v| file(&v.file))
}

/// The VAT return grids (form 625) valid on `on`: their JSON text.
pub fn vat_return_grids(on: NaiveDate) -> &'static str {
    let version = VERSIONS
        .vat_return
        .value_at("form_625", on)
        .unwrap_or_else(|| panic!("no VAT return grids for {on}"));
    file(&version.file)
}

/// The VAT return grids valid on `on`, parsed once per version; `None`
/// before the first version Obvia has.
pub fn vat_return_pack(on: NaiveDate) -> Option<&'static VatReturnPack> {
    static PARSED: LazyLock<Mutex<HashMap<&'static str, &'static VatReturnPack>>> =
        LazyLock::new(Mutex::default);
    let version = VERSIONS.vat_return.value_at("form_625", on)?;
    let mut parsed = PARSED.lock().unwrap_or_else(PoisonError::into_inner);
    Some(*parsed.entry(version.file.as_str()).or_insert_with(|| {
        // Leaked once per version file: a handful in the life of the server.
        Box::leak(Box::new(
            VatReturnPack::parse(file(&version.file))
                .unwrap_or_else(|e| panic!("countries/be: the VAT return grids: {e}")),
        ))
    }))
}

/// The NBB taxonomy version valid on `on`.
pub fn taxonomy(on: NaiveDate) -> &'static TaxonomyVersion {
    VERSIONS
        .annual_accounts
        .value_at("cbso_taxonomy", on)
        .unwrap_or_else(|| panic!("no NBB taxonomy for {on}"))
}

/// A file of the NBB taxonomy version valid on `on` ("m87-f.json",
/// "lists.json", "mapping.json").
pub fn annual_accounts_file(name: &str, on: NaiveDate) -> &'static str {
    file(&format!("{}/{name}", taxonomy(on).folder))
}

/// The Statbel NIS country codes used by Belcotax-on-web.
pub fn nis_countries() -> &'static str {
    file("nis_countries.json")
}

// ------------------------------------------------------------------- 281.50

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Threshold {
    pub amount: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FicheBox {
    pub name: String,
}

struct Fiche28150 {
    threshold: DatedList<Threshold>,
    boxes: DatedList<FicheBox>,
}

static FICHE_28150: LazyLock<Fiche28150> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/be/fiche_28150.json"))
            .expect("countries/be/fiche_28150.json");
    Fiche28150 {
        threshold: list("fiche_28150.json", &json["threshold"]),
        boxes: list("fiche_28150.json", &json["boxes"]),
    }
});

/// The amount above which a fiche 281.50 is made, on `on`; `None` before
/// the first rule Obvia has.
pub fn fiche_28150_threshold(on: NaiveDate) -> Option<&'static str> {
    FICHE_28150
        .threshold
        .value_at("threshold", on)
        .map(|t| t.amount.as_str())
}

/// The boxes of fiche 281.50 an expense account can feed, on `on`.
pub fn fiche_28150_boxes(on: NaiveDate) -> Vec<&'static str> {
    FICHE_28150.boxes.on(on).map(|e| e.key.as_str()).collect()
}

// ----------------------------------------------------------- legal mentions

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LegalMention {
    /// VAT category (EN 16931).
    pub category: String,
    /// The mention per language (nl, fr, en, hu).
    pub text: BTreeMap<String, String>,
    /// The supply kind of the tax rate it is for (`immovable_works`,
    /// `margin`); none: any tax rate of the category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supply: Option<String>,
}

static LEGAL_MENTIONS: LazyLock<DatedList<LegalMention>> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(file("legal_mentions.json")).expect("legal_mentions.json");
    list("legal_mentions.json", &json["legal_mentions"])
});

/// The legal mentions per VAT category valid on `on`.
pub fn legal_mentions(on: NaiveDate) -> Vec<&'static Dated<LegalMention>> {
    LEGAL_MENTIONS.on(on).collect()
}

static LATE_PAYMENT: LazyLock<crate::countries::late_payment::LatePaymentRules> =
    LazyLock::new(|| {
        let mut rules =
            crate::countries::late_payment::LatePaymentRules::parse(file("late_payment.json"))
                .unwrap_or_else(|e| panic!("countries/be/late_payment.json: {e}"));
        rules.public_holiday = holidays::public_holiday;
        rules
    });

static STOCK_VALUATION: LazyLock<crate::countries::valuation::StockValuationRules> =
    LazyLock::new(|| {
        crate::countries::valuation::StockValuationRules::parse(file("stock_valuation.json"))
            .unwrap_or_else(|e| panic!("countries/be/stock_valuation.json: {e}"))
    });

static CURRENCY: LazyLock<crate::countries::currency::CurrencyRules> = LazyLock::new(|| {
    crate::countries::currency::CurrencyRules::parse(file("currency.json"))
        .unwrap_or_else(|e| panic!("countries/be/currency.json: {e}"))
});

static RETENTION: LazyLock<DatedList<crate::countries::retention::RetentionRule>> =
    LazyLock::new(|| {
        crate::countries::retention::parse(file("retention.json"))
            .unwrap_or_else(|e| panic!("countries/be/retention.json: {e}"))
    });

static ASSET_RULES: LazyLock<crate::countries::valuation::AssetRules> = LazyLock::new(|| {
    crate::countries::valuation::AssetRules::parse(file("assets.json"))
        .unwrap_or_else(|e| panic!("countries/be/assets.json: {e}"))
});

// ---------------------------------------------------------------------- pack

/// Belgium.
pub struct Belgium;

impl CountryPack for Belgium {
    fn country(&self) -> &str {
        "BE"
    }
    fn selectable(&self) -> bool {
        crate::countries::info("BE").complete
    }
    fn vat_return(&self, on: NaiveDate) -> Option<&'static VatReturnPack> {
        vat_return_pack(on)
    }
    fn legal_mentions(&self, on: NaiveDate) -> Vec<&'static Dated<LegalMention>> {
        legal_mentions(on)
    }
    fn reports(&self) -> &'static [&'static str] {
        &crate::countries::REPORTS
    }
    /// The 20th of the month after the period (art. 18 § 1 KB nr. 1): a
    /// period ends on the last day of a month.
    /// WIB 92 art. 315 and WBTW art. 60: `countries/be/retention.json`.
    fn retention(
        &self,
        on: NaiveDate,
    ) -> Vec<&'static Dated<crate::countries::retention::RetentionRule>> {
        RETENTION.on(on).collect()
    }
    fn vat_return_due_days(&self) -> Option<u32> {
        Some(20)
    }
    fn bank_formats(&self) -> &'static [&'static str] {
        &[crate::countries::CODA]
    }
    fn chart_templates(&self) -> &'static [&'static str] {
        &["be_mar"]
    }
    fn address_format(&self) -> Option<&'static crate::countries::address::AddressFormat> {
        Some(&crate::countries::address::BE)
    }
    fn setup(&self) -> Option<&'static crate::countries::setup::Setup> {
        Some(&crate::countries::setup::BE)
    }
    fn vat_rates(&self, on: NaiveDate) -> Vec<&'static Dated<crate::countries::setup::VatRate>> {
        crate::countries::setup::rates_on(&crate::countries::setup::BE_RATES, on)
    }
    /// Law of 2 August 2002 (interest, EUR 40) and book XIX of the Code
    /// of Economic Law (consumers): `countries/be/late_payment.json`.
    fn late_payment(&self) -> Option<&'static crate::countries::late_payment::LatePaymentRules> {
        Some(&LATE_PAYMENT)
    }
    /// 340 / 6094 of the minimum chart: `countries/be/stock_valuation.json`.
    fn stock_valuation(&self) -> Option<&'static crate::countries::valuation::StockValuationRules> {
        Some(&STOCK_VALUATION)
    }
    /// ECB rates, 654 and 754 of the MAR: `countries/be/currency.json`.
    fn currency_rules(&self) -> Option<&'static crate::countries::currency::CurrencyRules> {
        Some(&CURRENCY)
    }
    /// WIB 92 art. 196 (no degressive, prorata from 2020) and the MAR
    /// accounts: `countries/be/assets.json`.
    fn asset_rules(&self) -> Option<&'static crate::countries::valuation::AssetRules> {
        Some(&ASSET_RULES)
    }
    /// Customers 400 and bills receivable 401, suppliers 440 and bills
    /// payable 441 of the minimum chart (MAR): the receivable and payable
    /// accounts of Odoo's Belgian chart. Not 404/444 (invoices to issue or
    /// receive, without partner) nor 406/446 (advances).
    fn receivable_prefixes(&self) -> &'static [&'static str] {
        &["400", "401"]
    }
    fn payable_prefixes(&self) -> &'static [&'static str] {
        &["440", "441"]
    }
    /// The structured reference (OGM/VCS).
    fn payment_reference(&self, year: i32, number: i32) -> Option<String> {
        Some(ogm::make(year, number))
    }
    /// The structured communication as Febelfin has it in a credit
    /// transfer: issuer "BBA", the 12 digits. Only a text that is nothing
    /// but the reference (`+++123/4567/89002+++`, `***...***`, digits with
    /// slashes or spaces); otherwise an RF reference, else none.
    fn creditor_reference(&self, text: &str) -> Option<(&'static str, String)> {
        let bare = text.trim().trim_matches(|c| c == '+' || c == '*');
        if !bare.is_empty()
            && bare
                .chars()
                .all(|c| c.is_ascii_digit() || c == '/' || c == ' ')
            && let Some(digits) = ogm::digits_if_valid(bare)
        {
            return Some(("BBA", digits));
        }
        crate::countries::eu::rf_compact(text).map(|rf| ("ISO", rf))
    }
    fn chart_template(&self, name: &str, on: NaiveDate) -> Option<&'static str> {
        match name {
            "be_mar" => chart_of_accounts("mar", on),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::path::Path;

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../countries/be")
    }

    /// Every JSON file of the folder is embedded or read through
    /// `versions.json`, and every version points at an embedded file.
    #[test]
    fn every_file_is_embedded_and_every_version_has_its_file() {
        let mut on_disk = Vec::new();
        let mut stack = vec![root()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "json") {
                    let relative = path.strip_prefix(root()).unwrap();
                    on_disk.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        on_disk.retain(|p| {
            ![
                "pack.json",
                "versions.json",
                "fiche_28150.json",
                "address.json",
                "setup.json",
                "vat_rates.json",
            ]
            .contains(&p.as_str())
        });
        // address.json is read by `countries::address`, setup.json and
        // vat_rates.json by `countries::setup`.
        on_disk.sort();
        let mut embedded: Vec<String> = FILES.iter().map(|(p, _)| p.to_string()).collect();
        embedded.sort();
        assert_eq!(on_disk, embedded);
        for (path, text) in FILES {
            assert_eq!(
                std::fs::read_to_string(root().join(path)).unwrap(),
                text,
                "{path}"
            );
        }
        for v in VERSIONS.chart_of_accounts.entries() {
            file(&v.value.file);
        }
        for v in VERSIONS.vat_return.entries() {
            file(&v.value.file);
        }
        for v in VERSIONS.annual_accounts.entries() {
            for name in ["m87-f", "m81-f", "m07-f", "m01-f", "lists", "mapping"] {
                file(&format!("{}/{name}.json", v.value.folder));
            }
        }
    }

    #[test]
    fn the_values_of_before() {
        let on = today();
        assert_eq!(fiche_28150_threshold(on), Some("250.00"));
        assert_eq!(
            fiche_28150_threshold(NaiveDate::from_ymd_opt(2009, 12, 31).unwrap()),
            None
        );
        assert_eq!(fiche_28150_boxes(on), vec!["2060", "2061", "2062", "2063"]);
        assert_eq!(taxonomy(on).version, "26.0.15");
        assert!(chart_of_accounts("mar", on).is_some());
        assert!(chart_of_accounts("other", on).is_none());
        let categories: Vec<&str> = legal_mentions(on)
            .iter()
            .map(|m| m.value.category.as_str())
            .collect();
        assert_eq!(categories, vec!["AE", "AE", "E", "E", "G", "K", "O"]);
        let supplies: Vec<Option<&str>> = legal_mentions(on)
            .iter()
            .map(|m| m.value.supply.as_deref())
            .collect();
        assert_eq!(
            supplies,
            vec![
                None,
                Some("immovable_works"),
                None,
                Some("margin"),
                None,
                None,
                None
            ]
        );
    }
}
