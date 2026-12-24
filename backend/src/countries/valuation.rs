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

//! The rules of a country for stock valuation and fixed assets, as data
//! (`countries/<cc>/stock_valuation.json`, `countries/<cc>/assets.json`):
//! the accounts of the valuation entries, the gain and loss accounts of a
//! disposal, the suggested asset models, and per date the depreciation
//! rules for companies (degressive allowed, prorata required). The
//! modules `tenant::stock_valuation` and `tenant::assets` read them; a
//! country without them gets no suggestions and no restrictions.

use crate::countries::dated::{DatedList, Source};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The account codes of the valuation entries (Odoo: stock valuation,
/// stock input, stock output).
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StockAccounts {
    pub stock: String,
    pub input: String,
    pub output: String,
    pub source: Source,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StockValuationRules {
    pub accounts: StockAccounts,
}

impl StockValuationRules {
    pub fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }
}

/// The depreciation rules for companies on a date of acquisition.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetRule {
    pub degressive_allowed: bool,
    /// The highest degressive factor (e.g. 0.40: 40 % a year).
    pub degressive_max_factor: String,
    /// The degressive factor at most this multiple of the linear rate
    /// (e.g. 2: twice 1 / years); none: no such limit.
    #[serde(default)]
    pub degressive_max_linear_multiple: Option<String>,
    pub prorata_required: bool,
}

/// The gain and loss accounts of a disposal.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetAccounts {
    pub gain: String,
    pub loss: String,
    pub source: Source,
}

/// A suggested asset model with the account codes of the chart.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelTemplate {
    pub key: String,
    pub name_nl: String,
    pub name_fr: String,
    pub asset: String,
    pub depreciation: String,
    pub expense: String,
    pub years: u32,
}

pub struct AssetRules {
    pub rules: DatedList<AssetRule>,
    pub accounts: AssetAccounts,
    pub models: Vec<ModelTemplate>,
}

impl AssetRules {
    pub fn parse(text: &str) -> Result<Self, String> {
        let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let field = |name: &str| json.get(name).cloned().unwrap_or_default();
        Ok(AssetRules {
            rules: DatedList::parse(&field("asset_rules").to_string()).map_err(|e| e.join("; "))?,
            accounts: serde_json::from_value(field("accounts")).map_err(|e| e.to_string())?,
            models: serde_json::from_value(field("models")).map_err(|e| e.to_string())?,
        })
    }

    /// The rule for a company's asset acquired on `on`.
    pub fn company_rule(&self, on: NaiveDate) -> Option<&AssetRule> {
        self.rules.value_at("company", on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_belgian_rules_parse() {
        let stock =
            StockValuationRules::parse(include_str!("../../../countries/be/stock_valuation.json"))
                .unwrap();
        assert_eq!(stock.accounts.stock, "340");
        assert_eq!(stock.accounts.output, "6094");
        let assets = AssetRules::parse(include_str!("../../../countries/be/assets.json")).unwrap();
        let on = |d: &str| d.parse().unwrap();
        assert!(
            assets
                .company_rule(on("2019-12-31"))
                .unwrap()
                .degressive_allowed
        );
        let now = assets.company_rule(on("2020-01-01")).unwrap();
        assert!(!now.degressive_allowed);
        assert!(now.prorata_required);
        assert_eq!(assets.accounts.gain, "7630");
        assert_eq!(assets.accounts.loss, "6630");
        assert!(assets.models.iter().any(|m| m.asset == "240"));
    }
}
