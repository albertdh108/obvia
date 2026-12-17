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
use crate::tenant::kvk_filing::layout::{Layout, Thresholds};
use crate::tenant::vat_return::pack::Pack as VatReturnPack;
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

/// The Peppol legal registration of a Dutch register number: the first of
/// KvK (8 digits) and OIN (20 digits) whose format it has.
pub fn peppol_registration(number: &str) -> Option<(&'static str, String)> {
    let number = number.trim();
    IDENTIFIERS
        .iter()
        .filter(|(i, _)| i.key == "kvk" || i.key == "oin")
        .find(|(_, format)| format.is_match(number))
        .map(|(i, _)| (i.eas.as_str(), number.to_string()))
}

pub const BTW_ID_INVALID: &str =
    "Hibás holland adószám: NL, 9 számjegy, B és 2 számjegy (pl. NL123456789B01)";
pub const KVK_INVALID: &str = "Hibás KvK-szám: nyolc számjegy";

/// The legal mentions per VAT category (Wet OB art. 35a), by date.
static LEGAL_MENTIONS: LazyLock<DatedList<crate::countries::be::LegalMention>> =
    LazyLock::new(|| {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../../countries/nl/legal_mentions.json"))
                .expect("countries/nl/legal_mentions.json");
        DatedList::parse(&json["legal_mentions"].to_string())
            .unwrap_or_else(|e| panic!("countries/nl/legal_mentions.json: {e:?}"))
    });

/// The KOR (`countries/nl/small_business.json`), by date.
static SMALL_BUSINESS: LazyLock<
    DatedList<crate::countries::small_business::SmallBusinessExemption>,
> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/nl/small_business.json"))
            .expect("countries/nl/small_business.json");
    DatedList::parse(&json["small_business_exemption"].to_string())
        .unwrap_or_else(|e| panic!("countries/nl/small_business.json: {e:?}"))
});

/// The payment reference of invoice `number` of `year`: the RF creditor
/// reference (ISO 11649) of the year and the number, e.g. RF..2027000042.
pub fn rf_payment_reference(year: i32, number: i32) -> Option<String> {
    crate::countries::eu::rf_reference(&format!("{year}{:06}", number % 1_000_000))
}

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

/// Every embedded VAT return grid file of `countries/nl/` by its path.
const VAT_RETURN_FILES: [(&str, &str); 1] = [(
    "vat_return_grids.json",
    include_str!("../../../countries/nl/vat_return_grids.json"),
)];

static VAT_RETURN_VERSIONS: LazyLock<DatedList<VersionFile>> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/nl/versions.json"))
            .expect("countries/nl/versions.json");
    DatedList::parse(&json["vat_return"].to_string())
        .unwrap_or_else(|e| panic!("countries/nl/versions.json, vat_return: {e:?}"))
});

static VAT_RETURN_PACKS: LazyLock<Vec<(&'static str, VatReturnPack)>> = LazyLock::new(|| {
    VAT_RETURN_FILES
        .iter()
        .map(|(path, text)| {
            let pack =
                VatReturnPack::parse(text).unwrap_or_else(|e| panic!("countries/nl/{path}: {e}"));
            (*path, pack)
        })
        .collect()
});

/// The balance sheet layouts for the KvK filing, by date
/// (`countries/nl/versions.json`, `balance_sheet`).
const BALANCE_SHEET_FILES: [(&str, &str); 1] = [(
    "balance_sheet_nl.json",
    include_str!("../../../countries/nl/balance_sheet_nl.json"),
)];

static BALANCE_SHEET_VERSIONS: LazyLock<DatedList<VersionFile>> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/nl/versions.json"))
            .expect("countries/nl/versions.json");
    DatedList::parse(&json["balance_sheet"].to_string())
        .unwrap_or_else(|e| panic!("countries/nl/versions.json, balance_sheet: {e:?}"))
});

static BALANCE_SHEETS: LazyLock<Vec<(&'static str, Layout)>> = LazyLock::new(|| {
    BALANCE_SHEET_FILES
        .iter()
        .map(|(path, text)| {
            let layout = Layout::parse(text).unwrap_or_else(|e| panic!("countries/nl/{path}: {e}"));
            (*path, layout)
        })
        .collect()
});

/// The balance sheet layouts for fiscal years starting on `on`, with the
/// source of that version.
pub fn balance_sheet(on: NaiveDate) -> Option<(&'static Layout, &'static Dated<VersionFile>)> {
    let version = BALANCE_SHEET_VERSIONS.at("kvk", on)?;
    BALANCE_SHEETS
        .iter()
        .find(|(path, _)| *path == version.value.file)
        .map(|(_, layout)| (layout, version))
}

/// The size classes micro and small of BW Boek 2 art. 395a and 396
/// (`countries/nl/size_classes.json`).
static SIZE_CLASSES: LazyLock<DatedList<Thresholds>> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../countries/nl/size_classes.json"))
            .expect("countries/nl/size_classes.json");
    DatedList::parse(&json["size_classes"].to_string())
        .unwrap_or_else(|e| panic!("countries/nl/size_classes.json: {e:?}"))
});

/// The limits of `class` ("micro", "small") for a fiscal year starting on
/// `on`, with their source.
pub fn size_class(class: &str, on: NaiveDate) -> Option<&'static Dated<Thresholds>> {
    SIZE_CLASSES.at(class, on)
}

/// The grids of the aangifte omzetbelasting valid on `on`; `None` before
/// the first version Obvia has.
pub fn vat_return_pack(on: NaiveDate) -> Option<&'static VatReturnPack> {
    let version = VAT_RETURN_VERSIONS.value_at("ob_aangifte", on)?;
    VAT_RETURN_PACKS
        .iter()
        .find(|(path, _)| *path == version.file)
        .map(|(_, pack)| pack)
}

/// The reports of the Dutch pack: the VAT return, the ICP listing, the
/// XAF audit file and the balance sheet for the KvK filing.
pub const REPORTS: [&str; 4] = ["vat_returns", "icp", "xaf", "kvk_filing"];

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
    fn vat_return(&self, on: NaiveDate) -> Option<&'static VatReturnPack> {
        vat_return_pack(on)
    }
    fn reports(&self) -> &'static [&'static str] {
        &REPORTS
    }
    fn chart_templates(&self) -> &'static [&'static str] {
        &[CHART_TEMPLATE]
    }
    fn legal_mentions(
        &self,
        on: NaiveDate,
    ) -> Vec<&'static Dated<crate::countries::be::LegalMention>> {
        LEGAL_MENTIONS.on(on).collect()
    }
    fn payment_reference(&self, year: i32, number: i32) -> Option<String> {
        rf_payment_reference(year, number)
    }
    fn small_business_exemption(
        &self,
        on: NaiveDate,
    ) -> Option<&'static Dated<crate::countries::small_business::SmallBusinessExemption>> {
        SMALL_BUSINESS.at("kor", on)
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
    /// The KvK-nummer (EAS 0106) or the OIN of a public body (EAS 0190)
    /// from the company register number, by the formats and EAS codes of
    /// `identifiers.json`; the btw-id gives neither (docs/country-nl.md,
    /// Peppol NL).
    fn peppol_registration(
        &self,
        _vat_number: Option<&str>,
        registration_number: Option<&str>,
    ) -> Option<(&'static str, String)> {
        peppol_registration(registration_number?)
    }
    fn bank_formats(&self) -> &'static [&'static str] {
        // The Dutch banks deliver camt.053 (MT940 is ending, decision 9).
        &[super::CAMT053]
    }
    fn peppol_rules(&self) -> super::PeppolRules {
        // NL-R-003 and BR-NL-1: a Dutch seller is known by its KvK (or OIN);
        // NL-R-004: a Dutch buyer of a Dutch seller has a full address.
        super::PeppolRules {
            seller_legal_id: true,
            domestic_buyer_address: true,
        }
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

    #[test]
    fn the_invoice_mentions_follow_art_35a() {
        let mentions = Netherlands.legal_mentions(on());
        let categories: BTreeSet<&str> =
            mentions.iter().map(|m| m.value.category.as_str()).collect();
        // No mention for export (G): art. 35a asks none.
        assert_eq!(categories, BTreeSet::from(["AE", "E", "K"]));
        for mention in &mentions {
            assert!(mention.source.law.contains("35a"), "{}", mention.key);
            for lang in ["nl", "fr", "en", "hu"] {
                assert!(
                    !mention.value.text[lang].is_empty(),
                    "{} {lang}",
                    mention.key
                );
            }
        }
        let ae = mentions.iter().find(|m| m.value.category == "AE").unwrap();
        assert_eq!(ae.value.text["nl"], "Btw verlegd");
    }

    #[test]
    fn the_payment_reference_is_an_rf_reference() {
        let reference = Netherlands.payment_reference(2027, 42).unwrap();
        assert!(reference.starts_with("RF"), "{reference}");
        assert!(reference.ends_with("2027000042"), "{reference}");
        assert!(crate::countries::eu::rf_valid(&reference));
        // The number wraps at a million, the reference stays valid.
        let big = Netherlands.payment_reference(2027, 1_234_567).unwrap();
        assert!(big.ends_with("2027234567") && crate::countries::eu::rf_valid(&big));
    }

    #[test]
    fn the_kor_has_its_limit_and_a_mention_to_verify() {
        let kor = Netherlands.small_business_exemption(on()).unwrap();
        assert_eq!(kor.value.limit().to_plain_string(), "20000");
        assert!(
            kor.source
                .note
                .as_deref()
                .unwrap_or("")
                .contains("TO VERIFY")
        );
        for lang in ["nl", "fr", "en", "hu"] {
            assert!(!kor.value.mention_in(lang).is_empty());
        }
        assert!(
            kor.value
                .mention_in("nl")
                .contains("kleineondernemersregeling")
        );
        assert!(
            Netherlands
                .small_business_exemption("2019-12-31".parse().unwrap())
                .is_none()
        );
    }

    mod vat_return {
        use super::super::vat_return_pack;
        use crate::tenant::vat_return::pack::{
            CreditNotes, Filing, Grids, PurchaseFacts, PurchaseLineFacts, Region, SaleLineFacts,
            Supply,
        };
        use bigdecimal::BigDecimal;
        use chrono::NaiveDate;
        use pretty_assertions::assert_eq;
        use std::collections::{BTreeMap, BTreeSet};
        use std::str::FromStr;
        use uuid::Uuid;

        fn d(text: &str) -> BigDecimal {
            BigDecimal::from_str(text).unwrap()
        }

        fn grids(pairs: &[(&str, &str)]) -> Grids {
            pairs.iter().map(|(g, a)| (g.to_string(), d(a))).collect()
        }

        fn pack() -> &'static crate::tenant::vat_return::pack::Pack {
            vat_return_pack(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()).unwrap()
        }

        fn line(n: u128, category: &str, rate: Option<&str>, net: &str) -> SaleLineFacts {
            SaleLineFacts {
                tax_id: Uuid::from_u128(n),
                category: category.into(),
                rate: rate.map(d),
                supply: Some(Supply::Services),
                net: d(net),
            }
        }

        #[test]
        fn the_grids_are_dated_and_typed_over() {
            let pack = pack();
            assert_eq!(pack.country, "NL");
            assert_eq!(pack.credit_notes, CreditNotes::Negative);
            assert_eq!(pack.filing, Filing::None);
            assert!(pack.form.whole_euros);
            assert!(pack.form.client_listing_base.is_empty());
            assert!(vat_return_pack(NaiveDate::from_ymd_opt(2025, 12, 31).unwrap()).is_none());
        }

        /// Every stored code has its form grid in the explicit map, and the
        /// layout shows every form grid once, in the form's order.
        #[test]
        fn every_code_has_its_form_grid_and_its_line() {
            let pack = pack();
            let mut stored: BTreeSet<&str> = BTreeSet::new();
            for rule in &pack.sales {
                stored.extend(rule.base.as_deref());
                stored.extend(rule.vat.as_deref());
            }
            stored.insert(&pack.purchases.deductible_vat);
            for rule in &pack.purchases.reverse_charge {
                stored.insert(&rule.base);
                stored.insert(&rule.vat);
            }
            let mapped: BTreeSet<&str> = pack.form.form_grids.keys().map(String::as_str).collect();
            assert_eq!(stored, mapped);
            let computed: BTreeSet<&str> = pack.form.computed.iter().map(String::as_str).collect();
            assert_eq!(computed, mapped);
            let mut form: BTreeSet<&str> =
                pack.form.form_grids.values().map(String::as_str).collect();
            form.extend(pack.form.manual.iter().map(String::as_str));
            let mut shown: Vec<&str> = Vec::new();
            let mut codes: Vec<&str> = Vec::new();
            for section in &pack.form.layout {
                for lang in ["nl", "fr", "en", "hu"] {
                    assert!(!section.title[lang].is_empty());
                }
                for row in &section.rows {
                    codes.push(&row.code);
                    for lang in ["nl", "fr", "en", "hu"] {
                        assert!(!row.label[lang].is_empty(), "{}", row.code);
                    }
                    shown.extend(row.turnover.as_deref());
                    shown.extend(row.vat.as_deref());
                }
            }
            assert_eq!(shown.iter().copied().collect::<BTreeSet<_>>(), form);
            assert_eq!(shown.len(), form.len());
            assert_eq!(
                codes,
                [
                    "1a", "1b", "1c", "1d", "1e", "2a", "3a", "3b", "3c", "4a", "4b", "5a", "5b",
                    ""
                ]
            );
            for code in pack.form.due.iter().chain(&pack.form.deductible) {
                assert!(form.contains(code.as_str()), "{code}");
            }
        }

        #[test]
        fn sales_by_rubriek_and_credit_notes_negative() {
            let pack = pack();
            let lines = vec![
                line(1, "S", Some("21"), "1000.00"),
                line(2, "S", Some("9"), "200.00"),
                line(3, "Z", Some("0"), "50.00"),
                line(4, "AE", None, "300.00"),
                line(5, "E", None, "70.00"),
            ];
            let vat = vec![
                (Uuid::from_u128(1), d("210.00")),
                (Uuid::from_u128(2), d("18.00")),
            ];
            let expected = grids(&[
                ("1a", "1000.00"),
                ("1aB", "210.00"),
                ("1b", "200.00"),
                ("1bB", "18.00"),
                ("1e", "350.00"),
            ]);
            assert_eq!(
                pack.sale_grids(false, Region::Home, &lines, &vat).unwrap(),
                expected
            );
            let negative: Grids = expected.iter().map(|(k, v)| (k.clone(), -v)).collect();
            assert_eq!(
                pack.sale_grids(true, Region::Home, &lines, &vat).unwrap(),
                negative
            );
            let abroad = |category: &str, region| {
                pack.sale_grids(false, region, &[line(9, category, None, "10.00")], &[])
            };
            // Rubriek 3b per kind, for the opgaaf ICP.
            assert_eq!(abroad("K", Region::Eu).unwrap(), grids(&[("3bL", "10.00")]));
            assert_eq!(
                abroad("AE", Region::Eu).unwrap(),
                grids(&[("3bS", "10.00")])
            );
            let kind = |category: &str, supply| {
                let mut l = line(9, category, None, "10.00");
                l.supply = Some(supply);
                pack.sale_grids(false, Region::Eu, &[l], &[]).unwrap()
            };
            assert_eq!(kind("K", Supply::Triangular), grids(&[("3bT", "10.00")]));
            assert_eq!(kind("K", Supply::Goods), grids(&[("3bL", "10.00")]));
            assert_eq!(kind("AE", Supply::Goods), grids(&[("3bL", "10.00")]));
            assert_eq!(
                pack.form
                    .intra_listing
                    .values()
                    .cloned()
                    .collect::<Vec<_>>(),
                ["L", "S", "T"]
            );
            assert_eq!(pack.form.intra_quarter_limit.as_deref(), Some("50000.00"));
            assert_eq!(
                abroad("G", Region::NonEu).unwrap(),
                grids(&[("3a", "10.00")])
            );
            assert_eq!(
                abroad("AE", Region::NonEu).unwrap(),
                grids(&[("1e", "10.00")])
            );
            assert!(abroad("K", Region::Home).is_err());
        }

        #[test]
        fn purchases_by_rubriek() {
            let pack = pack();
            let facts = |region, reverse_charge, credit_note| PurchaseFacts {
                credit_note,
                reverse_charge,
                region,
                costs: vec![("4000".into(), d("100.00"))],
                lines: vec![PurchaseLineFacts {
                    category: "AE".into(),
                    supply: None,
                    account_code: "4000".into(),
                    net: d("100.00"),
                }],
                total_vat: d("21.00"),
                total_deductible_vat: d("21.00"),
            };
            assert_eq!(
                pack.purchase_grids(&facts(Region::Home, false, false)),
                grids(&[("5bB", "21.00")])
            );
            assert_eq!(
                pack.purchase_grids(&facts(Region::Home, true, false)),
                grids(&[("2a", "100.00"), ("2aB", "21.00"), ("5bB", "21.00")])
            );
            assert_eq!(
                pack.purchase_grids(&facts(Region::Eu, true, true)),
                grids(&[("4b", "-100.00"), ("4bB", "-21.00"), ("5bB", "-21.00")])
            );
            assert_eq!(
                pack.purchase_grids(&facts(Region::NonEu, true, false)),
                grids(&[("4a", "100.00"), ("4aB", "21.00"), ("5bB", "21.00")])
            );
        }

        /// Whole euros in the company's favour: VAT due down, input VAT up,
        /// turnover to the nearest euro; 5a and the total from the rounded
        /// amounts.
        #[test]
        fn whole_euros_in_the_companys_favour() {
            let pack = pack();
            let computed = grids(&[
                ("1a", "1000.50"),
                ("1aB", "210.99"),
                ("1b", "-200.49"),
                ("1bB", "-18.01"),
                ("4b", "100.40"),
                ("4bB", "21.08"),
                ("5bB", "40.01"),
            ]);
            let manual: BTreeMap<String, BigDecimal> = [("1d_btw".to_string(), d("5.75"))].into();
            let totals = pack.totals(&computed, &manual);
            let whole = pack.whole_euros(&totals).unwrap();
            let text: BTreeMap<&str, String> = whole
                .grids
                .iter()
                .map(|(k, v)| (k.as_str(), v.to_plain_string()))
                .collect();
            assert_eq!(
                text,
                [
                    ("1a_omzet", "1001".to_string()),
                    ("1a_btw", "210".to_string()),
                    ("1b_omzet", "-200".to_string()),
                    ("1b_btw", "-19".to_string()),
                    ("1d_btw", "5".to_string()),
                    ("4b_omzet", "100".to_string()),
                    ("4b_btw", "21".to_string()),
                    ("5b_btw", "41".to_string()),
                ]
                .into()
            );
            assert_eq!(whole.due.to_plain_string(), "217");
            assert_eq!(whole.deductible.to_plain_string(), "41");
            assert_eq!(whole.balance.to_plain_string(), "176");
            // The exact totals stay in cents.
            assert_eq!(totals.due, d("219.81"));
        }
    }
}
