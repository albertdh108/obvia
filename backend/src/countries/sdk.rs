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

//! The Country Pack SDK (ADR 0017, `docs/country-pack-sdk.md`): what a
//! crate needs to add a country to Obvia without changing the core.
//!
//! A pack is a type that implements [`CountryPack`]; every method has a
//! default ("the country has no such rule"), so a pack only writes what
//! its country has. Data is dated ([`Dated`], [`DatedList`]): a rule has a
//! `valid_from`, an optional `valid_to` and its legal source, and the
//! core asks for the version valid on the date of the document.
//!
//! | Method | What | Type |
//! |---|---|---|
//! | `country`, `selectable` | ISO 3166-1 alpha-2 code; whether a new company may choose it | |
//! | `vat_rates` | the VAT (GST) rates installed for a new company, per date | [`Dated`]<[`VatRate`]> |
//! | `tax_categories` | national tax categories, else the European ones (UNCL5305) | [`NationalTaxCategory`] |
//! | `vat_return`, `vat_return_due_days` | the return grids valid on a date (dated versions of the form) and its due date | [`VatReturnPack`] |
//! | `legal_mentions` | the mention per tax category on invoices, per date | [`Dated`]<[`LegalMention`]> |
//! | `payment_reference`, `creditor_reference` | the reference on invoices, and reading a supplier's | |
//! | `late_payment` | interest, fixed indemnity, consumer limits, public holidays | [`LatePaymentRules`] |
//! | `chart_templates`, `chart_template`, `account_reference_scheme` | the chart of accounts (JSON, per date) | |
//! | `setup` | currency, languages, identifiers, default accounts, time zone of a new company | [`Setup`] |
//! | `stock_valuation`, `asset_rules` | stock accounts; depreciation rules and asset models | [`StockValuationRules`], [`AssetRules`] |
//! | `receivable_prefixes`, `payable_prefixes` | trade receivable and payable accounts | |
//! | `retention` | how many years the books and the documents are kept (a company is not deleted before) | [`Dated`]<[`RetentionRule`]> |
//! | `address_format` | the address form of the country | [`AddressFormat`] |
//! | `reports`, `bank_formats` | country reports and bank statement formats the core has adapters for (filing adapters, e.g. Intervat, are optional crates or features) | [`REPORTS`] |
//!
//! A pack crate calls [`register`] once at start (the application, or its
//! tests) and runs [`conformance::check`] in its tests: every pack Obvia
//! ships must pass it.

pub use super::address::AddressFormat;
pub use super::be::LegalMention;
pub use super::dated::{Dated, DatedList, Source};
pub use super::eu::{iban_valid, rf_compact, rf_reference};
pub use super::late_payment::{ConsumerDamages, Indemnity, LatePaymentRules, Rate, Tier};
pub use super::retention::{RetentionRule, Start as RetentionStart};
pub use super::setup::{ACCOUNT_SETTINGS, IDENTIFIERS, Setup, VatRate};
pub use super::valuation::{
    AssetAccounts, AssetRule, AssetRules, ModelTemplate, StockAccounts, StockValuationRules,
};
pub use super::{CODA, CountryPack, NationalTaxCategory, REPORTS};
pub use crate::tenant::vat_return::pack::Pack as VatReturnPack;

/// Why a pack was not registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterError {
    /// The country code is not two capital letters.
    BadCountry(String),
    /// A pack for this country is already there (built in or registered).
    Duplicate(String),
}

impl std::fmt::Display for RegisterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegisterError::BadCountry(c) => write!(f, "country pack {c:?}: not an ISO code"),
            RegisterError::Duplicate(c) => write!(f, "country pack {c}: already registered"),
        }
    }
}

impl std::error::Error for RegisterError {}

fn iso_country(code: &str) -> bool {
    code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase())
}

/// Adds a pack to the registry: [`super::pack`], [`super::packs`] and, when
/// it is selectable, the country list of a new company find it from now
/// on. Registering the same pack (same country) twice is refused.
pub fn register(pack: &'static dyn CountryPack) -> Result<(), RegisterError> {
    let country = pack.country().to_string();
    if !iso_country(&country) {
        return Err(RegisterError::BadCountry(country));
    }
    let mut registered = super::REGISTERED.write().unwrap_or_else(|e| e.into_inner());
    if super::BUILT_IN
        .iter()
        .chain(registered.iter())
        .any(|p| p.country() == country)
    {
        return Err(RegisterError::Duplicate(country));
    }
    registered.push(pack);
    Ok(())
}

/// The conformance kit: the rules every pack must meet, whatever its
/// country. A pack crate runs it in its tests:
///
/// ```ignore
/// #[test]
/// fn conforms() {
///     obvia::countries::sdk::conformance::assert_conforms(&MyPack);
/// }
/// ```
pub mod conformance {
    use super::*;
    use bigdecimal::BigDecimal;
    use chrono::NaiveDate;
    use std::collections::BTreeSet;
    use std::str::FromStr;

    /// The dates the dated rules are checked on: before and after the
    /// rate changes of the packs Obvia ships, and the coming year.
    pub fn dates() -> Vec<NaiveDate> {
        [
            "2010-01-15",
            "2014-01-15",
            "2020-08-01",
            "2024-06-30",
            "2026-07-15",
            "2027-01-15",
        ]
        .iter()
        .map(|d| d.parse().expect("a date"))
        .collect()
    }

    fn number(text: &str) -> Option<BigDecimal> {
        BigDecimal::from_str(text).ok()
    }

    fn valid_on<T>(entry: &Dated<T>, on: NaiveDate) -> bool {
        entry.valid_from <= on && entry.valid_to.is_none_or(|to| to >= on)
    }

    fn chart_codes(text: &str) -> Result<BTreeSet<String>, String> {
        let accounts: Vec<serde_json::Value> =
            serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut codes = BTreeSet::new();
        for account in accounts {
            let code = account["code"]
                .as_str()
                .ok_or("an account without a code")?
                .to_string();
            if !codes.insert(code.clone()) {
                return Err(format!("account {code} twice"));
            }
        }
        Ok(codes)
    }

    /// The problems of `pack` on [`dates`]; empty: it conforms.
    pub fn check(pack: &dyn CountryPack) -> Vec<String> {
        check_on(pack, &dates())
    }

    /// The problems of `pack` on the given dates.
    pub fn check_on(pack: &dyn CountryPack, dates: &[NaiveDate]) -> Vec<String> {
        let mut problems = Vec::new();
        let c = pack.country().to_string();
        let mut fail = |text: String| problems.push(format!("{c}: {text}"));

        if !iso_country(&c) {
            fail("country is not two capital letters (ISO 3166-1)".into());
        }
        if pack.legacy() {
            fail("only the core's legacy pack may be legacy".into());
        }

        // Tax categories: unique, of a known group.
        let national = pack.tax_categories();
        if let Some(categories) = national {
            let mut seen = BTreeSet::new();
            for cat in categories {
                if !seen.insert(cat.code.as_str()) {
                    fail(format!("tax category {} twice", cat.code));
                }
                if !["taxable", "exempt", "out_of_scope", "free_of_charge"]
                    .contains(&cat.group.as_str())
                {
                    fail(format!(
                        "tax category {}: unknown group {}",
                        cat.code, cat.group
                    ));
                }
            }
        }
        let category_known = |code: &str| match national {
            Some(list) => list.iter().any(|x| x.code == code),
            None => crate::countries::eu::is_general_vat_category(code),
        };

        // Reports and bank formats the core knows.
        for report in pack.reports() {
            if !REPORTS.contains(report) {
                fail(format!("unknown report {report}"));
            }
        }
        for format in pack.bank_formats() {
            if *format != CODA {
                fail(format!("no reader for bank format {format}"));
            }
        }

        // Setup of a new company.
        let setup = pack.setup();
        if pack.selectable() && setup.is_none() {
            fail("a selectable pack needs a setup".into());
        }
        let languages: Vec<String> = setup
            .map(|s| s.languages.clone())
            .unwrap_or_else(|| vec!["en".into()]);
        if let Some(setup) = setup {
            if setup.currency.len() != 3 || !setup.currency.chars().all(|x| x.is_ascii_uppercase())
            {
                fail(format!(
                    "currency {} is not an ISO 4217 code",
                    setup.currency
                ));
            }
            if setup.languages.is_empty() {
                fail("setup without languages".into());
            }
            for language in &setup.languages {
                if !["nl", "fr", "en", "hu"].contains(&language.as_str()) {
                    fail(format!(
                        "language {language}: no translation of the screens"
                    ));
                }
            }
            for id in &setup.identifiers {
                if !IDENTIFIERS.contains(&id.as_str()) {
                    fail(format!("unknown identifier {id}"));
                }
            }
            for key in setup.accounts.keys() {
                if !ACCOUNT_SETTINGS.contains(&key.as_str()) {
                    fail(format!("unknown account setting {key}"));
                }
            }
            if let Some(tz) = &setup.time_zone
                && tz.parse::<chrono_tz::Tz>().is_err()
            {
                fail(format!("time zone {tz} unknown"));
            }
            match &setup.chart_template {
                Some(name) if !pack.chart_templates().contains(&name.as_str()) => {
                    fail(format!("setup chart template {name} is not offered"))
                }
                None if !setup.accounts.is_empty() || setup.bank_account.is_some() => {
                    fail("default accounts without a chart template".into())
                }
                _ => {}
            }
        }

        for &on in dates {
            // Charts: valid JSON, unique codes, the accounts the pack names.
            let mut codes: Option<BTreeSet<String>> = None;
            for name in pack.chart_templates() {
                match pack.chart_template(name, on).map(chart_codes) {
                    None => {}
                    Some(Err(e)) => fail(format!("chart {name} on {on}: {e}")),
                    Some(Ok(set))
                        if setup.and_then(|s| s.chart_template.as_deref()) == Some(*name) =>
                    {
                        codes = Some(set);
                    }
                    Some(Ok(_)) => {}
                }
            }
            if let (Some(codes), Some(setup)) = (&codes, setup) {
                for code in setup.accounts.values().chain(setup.bank_account.iter()) {
                    if !codes.contains(code) {
                        fail(format!("setup account {code} not in the chart on {on}"));
                    }
                }
                if let Some(accounts) = pack.currency_rules().and_then(|r| r.accounts.as_ref()) {
                    for code in [&accounts.gain, &accounts.loss] {
                        if !codes.contains(code) {
                            fail(format!("exchange account {code} not in the chart on {on}"));
                        }
                    }
                }
                if let Some(rules) = pack.stock_valuation() {
                    let a = &rules.accounts;
                    for code in [&a.stock, &a.input, &a.output] {
                        if !codes.iter().any(|x| x.starts_with(code.as_str())) {
                            fail(format!("stock account {code} not in the chart on {on}"));
                        }
                    }
                }
                for prefix in pack
                    .receivable_prefixes()
                    .iter()
                    .chain(pack.payable_prefixes())
                {
                    if !codes.iter().any(|x| x.starts_with(prefix)) {
                        fail(format!(
                            "receivable/payable prefix {prefix} not in the chart"
                        ));
                    }
                }
            }

            // VAT rates: valid on the date, a decimal rate, one default,
            // a category of the country, a text per language.
            let rates = pack.vat_rates(on);
            if pack.selectable() && rates.is_empty() {
                fail(format!("no VAT rates on {on}"));
            }
            if !rates.is_empty() && rates.iter().filter(|r| r.value.default).count() != 1 {
                fail(format!("not exactly one default VAT rate on {on}"));
            }
            for rate in &rates {
                if !valid_on(rate, on) {
                    fail(format!(
                        "rate {} given for {on}, outside its validity",
                        rate.key
                    ));
                }
                let v = &rate.value;
                if let Some(r) = &v.rate {
                    let (zero, hundred) = (BigDecimal::from(0), BigDecimal::from(100));
                    match number(r) {
                        Some(n) if n >= zero && n <= hundred => {}
                        _ => fail(format!("rate {}: {r} is not a percentage", rate.key)),
                    }
                }
                if !category_known(&v.category) {
                    fail(format!(
                        "rate {}: category {} unknown",
                        rate.key, v.category
                    ));
                }
                for language in &languages {
                    if !v.description.contains_key(language) {
                        fail(format!("rate {}: no text in {language}", rate.key));
                    }
                }
            }

            // Legal mentions: valid on the date, a known category.
            for mention in pack.legal_mentions(on) {
                if !valid_on(mention, on) {
                    fail(format!(
                        "mention {} given for {on}, outside its validity",
                        mention.key
                    ));
                }
                if !category_known(&mention.value.category) {
                    fail(format!("mention {}: category unknown", mention.key));
                }
            }

            // VAT return: of this country, valid, every grid on the form.
            if let Some(form) = pack.vat_return(on) {
                if form.country != c {
                    fail(format!("VAT return of {} given for {c}", form.country));
                }
                if let Err(e) = form.validate() {
                    fail(format!("VAT return on {on}: {e}"));
                }
                let f = &form.form;
                let on_form = |code: &str| {
                    let grid = form.form_grid(code);
                    f.computed.iter().any(|g| g == code || g == grid)
                        || f.manual.iter().any(|g| g == code || g == grid)
                };
                let mut grids: Vec<&str> = Vec::new();
                for rule in &form.sales {
                    if let Some(rate) = &rule.rate
                        && number(rate).is_none()
                    {
                        fail(format!("VAT return sale rule rate {rate} is not a number"));
                    }
                    if !category_known(&rule.category) {
                        fail(format!(
                            "VAT return sale rule category {} unknown",
                            rule.category
                        ));
                    }
                    grids.extend(
                        [&rule.base, &rule.vat, &rule.credit_base, &rule.credit_vat]
                            .into_iter()
                            .flatten()
                            .map(String::as_str),
                    );
                }
                let p = &form.purchases;
                grids.extend(p.cost_grids.iter().map(|g| g.grid.as_str()));
                grids.push(&p.deductible_vat);
                grids.extend(p.credit_grid.iter().map(String::as_str));
                grids.extend(p.credit_deductible_vat.iter().map(String::as_str));
                for r in &p.reverse_charge {
                    grids.push(&r.base);
                    grids.push(&r.vat);
                    grids.extend(r.credit_base.iter().map(String::as_str));
                    grids.extend(r.credit_vat.iter().map(String::as_str));
                }
                grids.extend(f.due.iter().map(String::as_str));
                grids.extend(f.deductible.iter().map(String::as_str));
                for grid in grids {
                    if !on_form(grid) {
                        fail(format!(
                            "VAT return on {on}: grid {grid} is not on the form"
                        ));
                    }
                }
                if pack.vat_return_due_days().is_none() {
                    fail("a VAT return without a due date".into());
                }
            } else if pack.reports().contains(&"vat_returns") && on >= dates[dates.len() - 1] {
                fail(format!("report vat_returns but no VAT return on {on}"));
            }

            // Late payment: rates and amounts are numbers; weekends are no
            // working days.
            if let Some(rules) = pack.late_payment() {
                for rate in rules.rates.on(on) {
                    if number(&rate.value.rate).is_none() {
                        fail(format!("late-payment rate {} is not a number", rate.key));
                    }
                }
                for indemnity in rules.indemnity.on(on) {
                    if number(&indemnity.value.amount).is_none() {
                        fail(format!("indemnity {} is not a number", indemnity.key));
                    }
                }
                let saturday = NaiveDate::from_ymd_opt(2027, 1, 16).expect("a date");
                if rules.working_day(saturday) {
                    fail("a Saturday counted as a working day".into());
                }
                if rules.working_days_after(on, 1) <= on {
                    fail("working_days_after does not move forward".into());
                }
            }

            // Retention: known keys, a sensible number of years, each
            // key with the start it is defined with.
            for rule in pack.retention(on) {
                let key = rule.key.as_str();
                if !crate::countries::retention::KEYS.contains(&key) {
                    fail(format!("unknown retention key {key}"));
                }
                if !(1..=100).contains(&rule.value.years) {
                    fail(format!("retention {key}: {} years", rule.value.years));
                }
                let start = match key {
                    crate::countries::retention::BOOKS => Some(RetentionStart::FiscalYearEnd),
                    crate::countries::retention::DOCUMENTS => Some(RetentionStart::DocumentDate),
                    _ => None,
                };
                if start.is_some_and(|s| s != rule.value.from) {
                    fail(format!("retention {key}: wrong start"));
                }
            }

            // Asset rules: a company rule on every date it has rules for.
            if let Some(rules) = pack.asset_rules() {
                for m in &rules.models {
                    if m.years == 0 {
                        fail(format!("asset model {}: zero years", m.key));
                    }
                }
                if let Some(rule) = rules.company_rule(on)
                    && number(&rule.degressive_max_factor).is_none()
                {
                    fail("degressive factor is not a number".into());
                }
            }
        }

        // Payment reference: the pack reads back what it writes; every
        // pack reads the RF creditor reference (ISO 11649).
        if let Some(reference) = pack.payment_reference(2027, 42) {
            if reference.trim().is_empty() {
                fail("empty payment reference".into());
            } else if pack.creditor_reference(&reference).is_none() {
                fail(format!("payment reference {reference} is not read back"));
            }
        }
        if pack.creditor_reference("RF18 5390 0754 7034").is_none() {
            fail("the RF creditor reference is not read".into());
        }
        if let Some(format) = pack.address_format()
            && format.fields.is_empty()
        {
            fail("an address format without fields".into());
        }
        problems
    }

    /// Panics with every problem of `pack`.
    pub fn assert_conforms(pack: &dyn CountryPack) {
        let problems = check(pack);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pack built into the core passes the kit.
    #[test]
    fn the_built_in_packs_conform() {
        for pack in super::super::BUILT_IN {
            conformance::assert_conforms(*pack);
        }
        #[cfg(feature = "be")]
        assert!(super::super::BUILT_IN.iter().any(|p| p.country() == "BE"));
    }

    struct Broken;
    impl CountryPack for Broken {
        fn country(&self) -> &str {
            "be"
        }
        fn selectable(&self) -> bool {
            true
        }
        fn reports(&self) -> &'static [&'static str] {
            &["vat_returns", "intrastat"]
        }
        fn bank_formats(&self) -> &'static [&'static str] {
            &["mt940"]
        }
        fn payment_reference(&self, _year: i32, _number: i32) -> Option<String> {
            Some("ABC-1".into())
        }
        fn creditor_reference(&self, _text: &str) -> Option<(&'static str, String)> {
            None
        }
    }

    /// The kit finds what is wrong.
    #[test]
    fn the_kit_reports_problems() {
        let problems = conformance::check(&Broken).join("\n");
        for expected in [
            "not two capital letters",
            "unknown report intrastat",
            "bank format mt940",
            "a selectable pack needs a setup",
            "no VAT rates",
            "report vat_returns but no VAT return",
            "is not read back",
            "RF creditor reference",
        ] {
            assert!(problems.contains(expected), "{expected}: {problems}");
        }
    }

    struct Test(&'static str);
    impl CountryPack for Test {
        fn country(&self) -> &str {
            self.0
        }
        fn selectable(&self) -> bool {
            false
        }
    }

    /// A registered pack is found; a duplicate or bad code is refused.
    #[test]
    fn register_adds_a_pack() {
        static XQ: Test = Test("XQ");
        assert!(std::ptr::eq(
            super::super::pack("XQ") as *const dyn CountryPack as *const u8,
            super::super::UNSUPPORTED as *const dyn CountryPack as *const u8
        ));
        register(&XQ).unwrap();
        assert_eq!(super::super::pack("XQ").country(), "XQ");
        assert_eq!(register(&XQ), Err(RegisterError::Duplicate("XQ".into())));
        static BAD: Test = Test("xq1");
        assert_eq!(register(&BAD), Err(RegisterError::BadCountry("xq1".into())));
        assert!(
            !super::super::selectable()
                .iter()
                .any(|p| p.country() == "XQ")
        );
        #[cfg(feature = "be")]
        {
            static BE: Test = Test("BE");
            assert_eq!(register(&BE), Err(RegisterError::Duplicate("BE".into())));
        }
    }
}
