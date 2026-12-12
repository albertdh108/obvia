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

//! The Dutch pack (`docs/country-nl.md`): its data in `countries/nl/`,
//! embedded here. Not complete (`countries/nl/pack.json`): a company cannot
//! choose it, and [`crate::countries::pack`] does not hand it out yet; the
//! tests read it.
//!
//! The chart of accounts is Obvia's own, aligned to RGS 3.9: every posting
//! account carries the RGS reference code it maps to (`reference_code`), for the
//! XAF 4.0 audit file.

use crate::countries::CountryPack;
use crate::countries::be::VersionFile;
use crate::countries::dated::{Dated, DatedList};
use chrono::NaiveDate;
use std::sync::LazyLock;

/// A Dutch identifier (`countries/nl/identifiers.json`).
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identifier {
    pub key: String,
    pub name: String,
    /// Regular expression of the whole number.
    pub format: String,
    /// Peppol EAS code.
    pub eas: String,
    pub valid_from: NaiveDate,
    pub source: crate::countries::dated::Source,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentifierFile {
    identifiers: Vec<Identifier>,
}

/// The identifiers with their compiled format.
static IDENTIFIERS: LazyLock<Vec<(Identifier, regex::Regex)>> = LazyLock::new(|| {
    let file: IdentifierFile =
        serde_json::from_str(include_str!("../../../countries/nl/identifiers.json"))
            .expect("countries/nl/identifiers.json");
    file.identifiers
        .into_iter()
        .map(|i| {
            let format = regex::Regex::new(&i.format).expect("an identifier format");
            (i, format)
        })
        .collect()
});

/// Whether `number` has the format of identifier `key` (vat, kvk, oin).
pub fn identifier_ok(key: &str, number: &str) -> bool {
    IDENTIFIERS
        .iter()
        .find(|(i, _)| i.key == key)
        .is_some_and(|(_, format)| format.is_match(number))
}

pub const BTW_ID_INVALID: &str =
    "Hibás holland adószám: NL, 9 számjegy, B és 2 számjegy (pl. NL123456789B01)";
pub const KVK_INVALID: &str = "Hibás KvK-szám: nyolc számjegy";

/// The scheme of the reference code on accounts: the RGS release the chart
/// follows (`countries/nl/versions.json`).
pub const REFERENCE_SCHEME: &str = "RGS 3.9";

/// The name of the chart template (setup.json, `chart_template`).
pub const CHART_TEMPLATE: &str = "nl_rgs";

/// Every embedded chart file of `countries/nl/` by its path in that folder.
const CHART_FILES: [(&str, &str); 1] = [(
    "chart_nl.json",
    include_str!("../../../countries/nl/chart_nl.json"),
)];

static CHART_VERSIONS: LazyLock<DatedList<VersionFile>> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/nl/versions.json"))
            .expect("countries/nl/versions.json");
    DatedList::parse(&json["chart_of_accounts"].to_string())
        .unwrap_or_else(|e| panic!("countries/nl/versions.json: {e:?}"))
});

/// The chart of accounts `key` ("rgs") valid on `on`: its JSON text.
pub fn chart_of_accounts(key: &str, on: NaiveDate) -> Option<&'static str> {
    let version = CHART_VERSIONS.value_at(key, on)?;
    CHART_FILES
        .iter()
        .find(|(path, _)| *path == version.file)
        .map(|(_, text)| *text)
}

/// The Netherlands.
pub struct Netherlands;

impl CountryPack for Netherlands {
    fn country(&self) -> &str {
        "NL"
    }
    fn selectable(&self) -> bool {
        crate::countries::info("NL").complete
    }
    fn chart_templates(&self) -> &'static [&'static str] {
        &[CHART_TEMPLATE]
    }
    fn check_vat_number(&self, number: &str) -> Result<(), &'static str> {
        if number.starts_with("NL") && !identifier_ok("vat", number) {
            return Err(BTW_ID_INVALID);
        }
        Ok(())
    }
    fn check_registration_number(&self, number: &str) -> Result<(), &'static str> {
        if identifier_ok("kvk", number) {
            Ok(())
        } else {
            Err(KVK_INVALID)
        }
    }
    fn address_format(&self) -> Option<&'static crate::countries::address::AddressFormat> {
        Some(&crate::countries::address::NL)
    }
    fn account_reference_scheme(&self) -> Option<&'static str> {
        Some(REFERENCE_SCHEME)
    }
    fn chart_template(&self, name: &str, on: NaiveDate) -> Option<&'static str> {
        match name {
            CHART_TEMPLATE => chart_of_accounts("rgs", on),
            _ => None,
        }
    }
    /// Only once the pack is complete (the setup of a pack that cannot be
    /// chosen is never installed); the tests read [`crate::countries::setup::NL`].
    fn setup(&self) -> Option<&'static crate::countries::setup::Setup> {
        self.selectable().then_some(&*crate::countries::setup::NL)
    }
    fn vat_rates(&self, on: NaiveDate) -> Vec<&'static Dated<crate::countries::setup::VatRate>> {
        crate::countries::setup::rates_on(&crate::countries::setup::NL_RATES, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::setup::{ACCOUNT_SETTINGS, IDENTIFIERS, NL, NL_RATES, rates_on};
    use crate::tenant::accounts::template::{TemplateAccount, accounts_for};
    use pretty_assertions::assert_eq;
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn on() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
    }

    fn chart() -> Vec<Value> {
        serde_json::from_str(Netherlands.chart_template(CHART_TEMPLATE, on()).unwrap()).unwrap()
    }

    fn text<'a>(account: &'a Value, field: &str) -> &'a str {
        account[field].as_str().unwrap_or_default()
    }

    /// An RGS reference code of level 4: B (balance sheet) or W (profit and
    /// loss), then three groups of a capital and two lower-case letters or
    /// digits (as "BEivKa2"), e.g. "BVorDebHad".
    fn is_rgs_level4(code: &str) -> bool {
        let bytes = code.as_bytes();
        bytes.len() == 10
            && matches!(bytes[0], b'B' | b'W')
            && bytes[1..].chunks(3).all(|group| {
                group[0].is_ascii_uppercase()
                    && group[1..]
                        .iter()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    }

    #[test]
    fn rgs_code_format() {
        assert!(is_rgs_level4("BVorDebHad"));
        assert!(is_rgs_level4("WOmzNohOlh"));
        assert!(!is_rgs_level4("BVorDeb"));
        assert!(!is_rgs_level4("XVorDebHad"));
        assert!(!is_rgs_level4("BVorDebhad"));
        assert!(!is_rgs_level4("BVorDebHadX"));
    }

    /// The chart: groups of one and two digits, posting accounts of four
    /// digits under an existing group, each code once, a name in Dutch,
    /// English and French, an RGS code of level 4 on every posting account
    /// (each once) and on no group.
    #[test]
    fn the_chart_is_well_formed() {
        let chart = chart();
        let mut codes = BTreeSet::new();
        let mut rgs = BTreeSet::new();
        let mut names = BTreeSet::new();
        for account in &chart {
            let code = text(account, "code");
            assert!(code.chars().all(|c| c.is_ascii_digit()), "{code}");
            assert!(codes.insert(code), "{code} twice");
            for language in ["nl", "en", "fr"] {
                assert!(
                    !text(account, &format!("name_{language}")).trim().is_empty(),
                    "{code} {language}"
                );
            }
            match code.len() {
                1 | 2 => {
                    assert_eq!(account["level"], code.len(), "{code}");
                    assert!(account.get("reference_code").is_none(), "{code}");
                }
                4 => {
                    assert_eq!(account["level"], 3, "{code}");
                    let rgs_code = text(account, "reference_code");
                    assert!(is_rgs_level4(rgs_code), "{code} {rgs_code}");
                    assert!(rgs.insert(rgs_code), "{rgs_code} twice");
                    assert!(names.insert(text(account, "name_nl")), "{code}");
                }
                _ => panic!("{code}: one, two or four digits"),
            }
        }
        for code in &codes {
            if code.len() > 1 {
                assert!(codes.contains(&code[..1]), "{code}: no group");
            }
            if code.len() == 4 {
                assert!(codes.contains(&code[..2]), "{code}: no group");
            }
        }
        // Balance sheet codes on classes 0 to 3, profit and loss on 4 to 9.
        for account in chart.iter().filter(|a| text(a, "code").len() == 4) {
            let class = text(account, "code").as_bytes()[0];
            let side = text(account, "reference_code").as_bytes()[0];
            assert_eq!(side == b'B', class <= b'3', "{}", text(account, "code"));
        }
        assert_eq!(rgs.len(), 244);
    }

    /// The chart through the loader of the accounts module: the posting
    /// accounts are exactly the four-digit ones.
    #[test]
    fn the_loader_reads_the_chart() {
        let template: Vec<TemplateAccount> =
            serde_json::from_str(Netherlands.chart_template(CHART_TEMPLATE, on()).unwrap())
                .unwrap();
        let accounts = accounts_for(&template, crate::common::i18n::Lang::Nl);
        assert_eq!(accounts.len(), template.len());
        for account in accounts {
            assert_eq!(
                account.allows_posting,
                account.code.len() == 4,
                "{}",
                account.code
            );
            // The loader keeps the RGS code of every posting account.
            assert_eq!(
                account.reference_code.is_some(),
                account.allows_posting,
                "{}",
                account.code
            );
        }
        assert_eq!(Netherlands.account_reference_scheme(), Some("RGS 3.9"));
    }

    /// Every RGS code exists in RGS 3.9 at level 4. The list of codes is not
    /// in the repository (RGS has no licence): extract the level-4 codes of
    /// the sheet "MKB-RGS3.9-def" of the RGS 3.9 Excel file
    /// (referentiegrootboekschema.nl), one per line, and set
    /// `RGS_LEVEL4_CODES` to that file. Without it the test checks nothing.
    #[test]
    fn the_rgs_codes_exist_in_the_release() {
        let Ok(path) = std::env::var("RGS_LEVEL4_CODES") else {
            return;
        };
        let known: BTreeSet<String> = std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        for account in chart().iter().filter(|a| a.get("reference_code").is_some()) {
            assert!(
                known.contains(text(account, "reference_code")),
                "{} {}",
                text(account, "code"),
                text(account, "reference_code")
            );
        }
    }

    /// No chart before RGS 3.9 was released (the first version Obvia has).
    #[test]
    fn the_chart_version_follows_the_release() {
        let before = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        assert!(Netherlands.chart_template(CHART_TEMPLATE, before).is_none());
        assert!(Netherlands.chart_template("be_mar", on()).is_none());
    }

    /// The setup the pack will install once it is complete: its accounts are
    /// posting accounts of the chart, its languages and identifiers known.
    #[test]
    fn the_setup_fits_the_chart() {
        assert!(Netherlands.setup().is_none(), "the pack is not complete");
        assert_eq!(NL.currency, "EUR");
        assert_eq!(NL.chart_template.as_deref(), Some(CHART_TEMPLATE));
        assert_eq!(NL.languages, ["nl", "en"]);
        for id in &NL.identifiers {
            assert!(IDENTIFIERS.contains(&id.as_str()), "{id}");
        }
        let posting: BTreeSet<String> = chart()
            .iter()
            .map(|a| text(a, "code").to_string())
            .filter(|c| c.len() == 4)
            .collect();
        let mut keys: Vec<&str> = NL.accounts.keys().map(String::as_str).collect();
        keys.sort();
        let mut all = ACCOUNT_SETTINGS.to_vec();
        all.sort();
        assert_eq!(keys, all);
        for code in NL.accounts.values().chain(NL.bank_account.iter()) {
            assert!(posting.contains(code), "{code}");
        }
    }

    /// The rates installed: 21 % by default (19 % before 1 October 2012),
    /// 9 % (6 % before 2019), a text in the languages of the pack.
    #[test]
    fn the_rates_follow_the_law() {
        let rates = |date: &str| -> Vec<(String, bool)> {
            rates_on(&NL_RATES, date.parse().unwrap())
                .into_iter()
                .filter_map(|r| r.value.rate.clone().map(|v| (v, r.value.default)))
                .collect()
        };
        let default = |date: &str| {
            let all = rates(date);
            assert_eq!(all.iter().filter(|(_, d)| *d).count(), 1, "{date}");
            all.into_iter().find(|(_, d)| *d).unwrap().0
        };
        assert_eq!(default("2012-09-30"), "19");
        assert_eq!(default("2012-10-01"), "21");
        assert_eq!(default("2027-01-15"), "21");
        assert!(rates("2018-12-31").iter().any(|(r, _)| r == "6"));
        assert!(rates("2019-01-01").iter().any(|(r, _)| r == "9"));
        assert!(!rates("2019-01-01").iter().any(|(r, _)| r == "6"));
        for rate in Netherlands.vat_rates(on()) {
            for language in &NL.languages {
                assert!(
                    rate.value.description.contains_key(language),
                    "{}",
                    rate.key
                );
            }
        }
    }

    #[test]
    fn the_identifiers_follow_d0() {
        let keys: Vec<&str> = super::IDENTIFIERS
            .iter()
            .map(|(i, _)| i.key.as_str())
            .collect();
        assert_eq!(keys, ["vat", "kvk", "oin"]);
        for (identifier, _) in super::IDENTIFIERS.iter() {
            assert!(!identifier.source.law.is_empty());
            let note = identifier.source.note.as_deref().unwrap_or_default();
            assert!(note.contains("D0"), "{}", identifier.key);
        }
        let eas: Vec<&str> = super::IDENTIFIERS
            .iter()
            .map(|(i, _)| i.eas.as_str())
            .collect();
        assert_eq!(eas, ["9944", "0106", "0190"]);
    }

    #[test]
    fn btw_id_and_kvk_checks() {
        for ok in ["NL123456789B01", "NL000000000B99"] {
            assert_eq!(Netherlands.check_vat_number(ok), Ok(()), "{ok}");
        }
        for wrong in [
            "NL123456789",
            "NL12345678B01",
            "NL123456789B1",
            "NL123456789X01",
        ] {
            assert_eq!(
                Netherlands.check_vat_number(wrong),
                Err(BTW_ID_INVALID),
                "{wrong}"
            );
        }
        assert_eq!(Netherlands.check_registration_number("12345678"), Ok(()));
        for wrong in ["1234567", "123456789", "1234567A", "123456789012"] {
            assert_eq!(
                Netherlands.check_registration_number(wrong),
                Err(KVK_INVALID),
                "{wrong}"
            );
        }
        // The owner profile removes spaces and dots before the pack checks.
        let typed =
            crate::tenant::owner_profile::dto::user_input::registration_number(" 1234 5678 ");
        assert_eq!(typed, Ok(Some("12345678".to_string())));
    }

    #[test]
    fn the_setup_asks_the_kvk_number() {
        assert_eq!(
            NL.identifiers,
            ["vat_number", "registration_number", "iban"]
        );
    }
}
