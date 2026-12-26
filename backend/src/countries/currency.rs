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

//! The currency rules of a country pack (`countries/<cc>/currency.json`):
//! where rates come from by default and the accounts of realised exchange
//! differences. Used by the currency module (`obvia-currency`).

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CurrencyRules {
    /// `ecb` (the reference rates of the European Central Bank) or
    /// `manual` (typed in).
    pub rate_source: String,
    /// None: the pack has no chart to point to; set in the settings.
    pub accounts: Option<ExchangeAccountCodes>,
    pub source: Source,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExchangeAccountCodes {
    pub gain: String,
    pub loss: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub law: String,
    pub note: String,
}

/// The rate sources the module knows.
pub const RATE_SOURCES: &[&str] = &["ecb", "manual"];

impl CurrencyRules {
    pub fn parse(text: &str) -> Result<Self, String> {
        let rules: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !RATE_SOURCES.contains(&rules.rate_source.as_str()) {
            return Err(format!("unknown rate source {}", rules.rate_source));
        }
        Ok(rules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pack's file parses (a broken file panics on first use).
    #[test]
    fn the_rules_of_every_pack_parse() {
        for pack in crate::countries::packs() {
            if let Some(rules) = pack.currency_rules() {
                assert!(RATE_SOURCES.contains(&rules.rate_source.as_str()));
            }
        }
    }

    #[test]
    fn an_unknown_source_is_refused() {
        let text = r#"{"rate_source": "mnb", "accounts": null, "source": {"law": "", "note": ""}}"#;
        assert!(CurrencyRules::parse(text).is_err());
    }
}
