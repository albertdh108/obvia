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

//! Freedonia: a fictional country outside the EU, built only with the
//! Country Pack SDK (`obvia::countries::sdk`, ADR 0017,
//! `docs/country-pack-sdk.md`). It shows that a pack can live in a crate
//! of its own: its own currency (the Freedonian dollar, FDD), a goods and
//! services tax (GST) with national categories and a rate change on
//! 1 July 2026, a GST return whose form changes on that date (an
//! adjustment field is added), an RF payment reference, a small chart of
//! accounts and the local tax number (`gst_number_valid`).
//!
//! It is never offered to a company (`selectable` is false) and the
//! server does not register it: only the tests do.

#![forbid(unsafe_code)]

use chrono::NaiveDate;
use obvia::countries::sdk::{
    CountryPack, Dated, DatedList, NationalTaxCategory, Setup, VatRate, VatReturnPack, rf_reference,
};
use std::sync::LazyLock;

/// The ISO 3166-1 code: XF is in the user-assigned range, never a real
/// country.
pub const COUNTRY: &str = "XF";

static SETUP: LazyLock<Setup> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../data/setup.json")).expect("data/setup.json");
    serde_json::from_value(json["setup"].clone()).expect("data/setup.json: setup")
});

static RATES: LazyLock<DatedList<VatRate>> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../data/vat_rates.json")).expect("data/vat_rates.json");
    DatedList::parse(&json["vat_rates"].to_string()).expect("data/vat_rates.json: vat_rates")
});

static CATEGORIES: LazyLock<Vec<NationalTaxCategory>> = LazyLock::new(|| {
    let law = |s: &str| format!("Freedonia GST Act 1933, s. {s} (fictional)");
    vec![
        NationalTaxCategory {
            code: "S".into(),
            group: "taxable".into(),
            law: law("8"),
        },
        NationalTaxCategory {
            code: "Z".into(),
            group: "taxable".into(),
            law: law("11"),
        },
        NationalTaxCategory {
            code: "E".into(),
            group: "exempt".into(),
            law: law("14"),
        },
    ]
});

/// The versions of the GST return: the form of 2000 and the one from
/// 1 July 2026 (rate 16 %, an adjustment field).
static RETURNS: LazyLock<[(NaiveDate, VatReturnPack); 2]> = LazyLock::new(|| {
    let parse = |text: &str| VatReturnPack::parse(text).expect("a GST return");
    [
        (
            NaiveDate::from_ymd_opt(2000, 1, 1).expect("a date"),
            parse(include_str!("../data/gst_return_2000.json")),
        ),
        (
            NaiveDate::from_ymd_opt(2026, 7, 1).expect("a date"),
            parse(include_str!("../data/gst_return_2026.json")),
        ),
    ]
});

/// Whether a Freedonian GST number is valid: "FD", eight digits, the last
/// a check digit (the sum of the first seven, weighted 7 to 1, modulo 11,
/// where 10 is not issued).
pub fn gst_number_valid(number: &str) -> bool {
    let compact: String = number.chars().filter(|c| !c.is_whitespace()).collect();
    let Some(digits) = compact.strip_prefix("FD") else {
        return false;
    };
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let d: Vec<u32> = digits.bytes().map(|b| u32::from(b - b'0')).collect();
    let sum: u32 = d[..7].iter().zip((1..=7).rev()).map(|(x, w)| x * w).sum();
    let check = sum % 11;
    check < 10 && check == d[7]
}

/// The pack.
pub struct Freedonia;

impl CountryPack for Freedonia {
    fn country(&self) -> &str {
        COUNTRY
    }
    /// A fictional country is never offered to a company.
    fn selectable(&self) -> bool {
        false
    }
    fn tax_categories(&self) -> Option<&'static [NationalTaxCategory]> {
        Some(&CATEGORIES)
    }
    fn vat_rates(&self, on: NaiveDate) -> Vec<&'static Dated<VatRate>> {
        RATES.on(on).collect()
    }
    fn vat_return(&self, on: NaiveDate) -> Option<&'static VatReturnPack> {
        RETURNS
            .iter()
            .rev()
            .find(|(from, _)| *from <= on)
            .map(|(_, pack)| pack)
    }
    fn reports(&self) -> &'static [&'static str] {
        &["vat_returns"]
    }
    /// The return is due on the 28th day after the period.
    fn vat_return_due_days(&self) -> Option<u32> {
        Some(28)
    }
    fn chart_templates(&self) -> &'static [&'static str] {
        &["freedonia_basic"]
    }
    fn chart_template(&self, name: &str, _on: NaiveDate) -> Option<&'static str> {
        (name == "freedonia_basic").then_some(include_str!("../data/chart.json"))
    }
    /// An RF creditor reference (ISO 11649) of the year and the number; the
    /// SDK's default reads it back from a supplier.
    fn payment_reference(&self, year: i32, number: i32) -> Option<String> {
        rf_reference(&format!("{year}{number:07}"))
    }
    fn setup(&self) -> Option<&'static Setup> {
        Some(&SETUP)
    }
    fn receivable_prefixes(&self) -> &'static [&'static str] {
        &["11"]
    }
    fn payable_prefixes(&self) -> &'static [&'static str] {
        &["21"]
    }
}

/// Registers the pack (tests and demonstrations only).
pub fn register() -> Result<(), obvia::countries::sdk::RegisterError> {
    obvia::countries::sdk::register(&Freedonia)
}

#[cfg(test)]
mod tests {
    use super::*;
    use obvia::countries::sdk::conformance;
    use pretty_assertions::assert_eq;

    fn on(date: &str) -> NaiveDate {
        date.parse().unwrap()
    }

    #[test]
    fn freedonia_passes_the_conformance_kit() {
        conformance::assert_conforms(&Freedonia);
    }

    /// The same kit over every pack of this build (be, hu with the default
    /// features) and Freedonia once registered.
    #[test]
    fn every_pack_passes_the_kit_once_freedonia_is_registered() {
        register().unwrap();
        let packs = obvia::countries::packs();
        let countries: Vec<&str> = packs.iter().map(|p| p.country()).collect();
        assert_eq!(countries, ["BE", "HU", COUNTRY]);
        for pack in packs {
            conformance::assert_conforms(pack);
        }
        // Found by its code, never offered to a new company.
        assert_eq!(obvia::countries::pack(COUNTRY).country(), COUNTRY);
        assert!(
            !obvia::countries::selectable()
                .iter()
                .any(|p| p.country() == COUNTRY)
        );
    }

    #[test]
    fn the_gst_rate_changes_on_1_july_2026() {
        let default = |date: &str| {
            Freedonia
                .vat_rates(on(date))
                .into_iter()
                .find(|r| r.value.default)
                .and_then(|r| r.value.rate.clone())
        };
        assert_eq!(default("2026-06-30").as_deref(), Some("15"));
        assert_eq!(default("2026-07-01").as_deref(), Some("16"));
        assert_eq!(Freedonia.vat_rates(on("2026-07-01")).len(), 3);
    }

    #[test]
    fn the_gst_return_form_has_dated_versions() {
        let old = Freedonia.vat_return(on("2026-06-30")).unwrap();
        let new = Freedonia.vat_return(on("2026-07-01")).unwrap();
        assert!(old.form.manual.is_empty());
        assert_eq!(new.form.manual, ["G9"]);
        let field = &new.form.manual_definition()[0];
        assert!(field.signed && field.editable);
        assert_eq!(field.label["en"], "Adjustment of earlier periods");
        assert!(Freedonia.vat_return(on("1999-12-31")).is_none());
    }

    #[test]
    fn own_currency_and_rf_reference() {
        assert_eq!(Freedonia.setup().unwrap().currency, "FDD");
        let reference = Freedonia.payment_reference(2027, 42).unwrap();
        assert!(reference.starts_with("RF"));
        assert_eq!(
            Freedonia.creditor_reference(&reference),
            Some(("ISO", reference.clone()))
        );
    }

    #[test]
    fn the_local_tax_number() {
        // 1*7 + 2*6 + 3*5 + 4*4 + 5*3 + 6*2 + 7*1 = 84; 84 mod 11 = 7.
        assert!(gst_number_valid("FD12345677"));
        assert!(gst_number_valid("FD 1234 5677"));
        assert!(!gst_number_valid("FD12345678"));
        assert!(!gst_number_valid("BE0123456749"));
        assert!(!gst_number_valid("FD1234567"));
    }
}
