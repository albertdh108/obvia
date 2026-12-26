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

//! Country packs (`docs/country-pack.md`). The data lives in the
//! `countries/` folder at the root of the repository and is embedded at
//! compile time; the code of each pack is here.
//!
//! The company's country chooses the pack. A country without a pack cannot
//! be chosen for a new company. An existing company whose country is not
//! known at all (no stored country, none derivable: the onboarding state
//! `Legacy`) gets the `legacy` pack, which keeps the behaviour from before
//! the packs; a company whose country is known but has no pack gets
//! nothing country-specific (the `unsupported` pack): never another
//! country's rules (issue #7).

pub mod address;
pub mod be;
pub mod currency;
pub mod dated;
pub mod eu;
pub mod handler;
pub mod hu;
pub mod late_payment;
pub mod middleware;
pub mod onboarding;
#[cfg(test)]
mod onboarding_tests;
pub mod repository;
pub mod retention;
pub mod routes;
pub mod sdk;
pub mod setup;
pub mod valuation;

use crate::common::error::RepositoryResult;
use crate::countries::be::LegalMention;
use crate::countries::dated::Dated;
use crate::tenant::vat_return::pack::{Pack as VatReturnPack, party_country};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::sync::{LazyLock, RwLock};

/// `countries/<cc>/pack.json`: what the pack is and whether it can be
/// chosen for a company.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PackInfo {
    /// ISO 3166-1 alpha-2.
    pub country: String,
    /// English name of the country.
    pub name: String,
    /// Complete enough to run a company: only then it can be chosen.
    pub complete: bool,
}

// The `pack.json` of every country folder, in the order of the folder
// names (`PACK_FILES`, written by `build.rs`).
include!(concat!(env!("OUT_DIR"), "/pack_files.rs"));

static INFOS: LazyLock<Vec<PackInfo>> = LazyLock::new(|| {
    PACK_FILES
        .iter()
        .map(|(folder, json)| {
            serde_json::from_str(json)
                .unwrap_or_else(|e| panic!("countries/{folder}/pack.json: {e}"))
        })
        .collect()
});

pub(crate) fn info(country: &str) -> &'static PackInfo {
    INFOS
        .iter()
        .find(|i| i.country == country)
        .unwrap_or_else(|| panic!("countries/{}/pack.json is missing", country.to_lowercase()))
}

/// A national VAT category: its code and the group the screens show it in.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NationalTaxCategory {
    pub code: String,
    /// `taxable`, `exempt`, `out_of_scope` or `free_of_charge`.
    pub group: String,
    /// The rule in the law (Hungarian).
    pub law: String,
}

/// The rules of one country. Steps A2 to A7 add the interfaces (tax rules,
/// payment reference, address format, identifiers, reports).
pub trait CountryPack: Send + Sync {
    /// ISO code of the country, or "" for the legacy pack.
    fn country(&self) -> &str;
    /// Whether a company can choose this pack.
    fn selectable(&self) -> bool;
    /// Only the legacy pack: the behaviour from before the packs.
    fn legacy(&self) -> bool {
        false
    }
    /// The VAT return grids of the country valid on `on`, if Obvia has them.
    fn vat_return(&self, _on: NaiveDate) -> Option<&'static VatReturnPack> {
        None
    }
    /// The legal mention per VAT category on invoices, valid on `on`.
    fn legal_mentions(&self, _on: NaiveDate) -> Vec<&'static Dated<LegalMention>> {
        Vec::new()
    }
    /// The reports of the country Obvia makes, as keys of [`REPORTS`].
    fn reports(&self) -> &'static [&'static str] {
        &[]
    }
    /// The days after the end of a VAT return period by which the return
    /// is due (the start page shows the next one). `None`: no rule known.
    fn vat_return_due_days(&self) -> Option<u32> {
        None
    }
    /// The legal retention periods valid on `on` (the day of a delete),
    /// one per key of [`retention::KEYS`]; empty: no rule known
    /// (`crate::retention` then takes the longest of the packs).
    fn retention(&self, _on: NaiveDate) -> Vec<&'static Dated<retention::RetentionRule>> {
        Vec::new()
    }
    /// The bank statement formats Obvia reads for the country.
    fn bank_formats(&self) -> &'static [&'static str] {
        &[]
    }
    /// The names of the chart of accounts templates of the country.
    fn chart_templates(&self) -> &'static [&'static str] {
        &[]
    }
    /// The scheme of the reference code on accounts (e.g. "RGS 3.9"): the
    /// chart templates fill it, a user can set it on own accounts, exports
    /// read it. `None`: the pack has no such scheme.
    fn account_reference_scheme(&self) -> Option<&'static str> {
        None
    }
    /// The JSON text of template `name`, in the version valid on `on`.
    fn chart_template(&self, _name: &str, _on: NaiveDate) -> Option<&'static str> {
        None
    }
    /// The address format of the country; `None`: the international one.
    fn address_format(&self) -> Option<&'static address::AddressFormat> {
        None
    }
    /// The national VAT categories of the country; `None`: the European
    /// ones (UNCL5305).
    fn tax_categories(&self) -> Option<&'static [NationalTaxCategory]> {
        None
    }
    /// The payment reference of final invoice `number` of `year`, if the
    /// country has one.
    fn payment_reference(&self, _year: i32, _number: i32) -> Option<String> {
        None
    }
    /// The creditor reference of a supplier's payment reference, for the
    /// structured remittance information of a SEPA credit transfer: the
    /// issuer (`Issr`) and the reference (`Ref`). Every country reads the RF
    /// creditor reference (ISO 11649, issuer "ISO"); a pack adds its own
    /// national reference (Belgium: the structured communication, issuer
    /// "BBA"). `None`: the text goes unstructured.
    fn creditor_reference(&self, text: &str) -> Option<(&'static str, String)> {
        eu::rf_compact(text).map(|rf| ("ISO", rf))
    }
    /// What a new company of the country gets (onboarding); only a pack
    /// that can be chosen has it.
    fn setup(&self) -> Option<&'static setup::Setup> {
        None
    }
    /// The VAT rates installed for a new company, valid on `on`.
    fn vat_rates(&self, _on: NaiveDate) -> Vec<&'static Dated<setup::VatRate>> {
        Vec::new()
    }
    /// The rules on late payment (interest, fixed indemnity, limits for
    /// consumers) of the follow-up; `None`: the follow-up shows no interest
    /// or indemnity.
    fn late_payment(&self) -> Option<&'static late_payment::LatePaymentRules> {
        None
    }
    /// The accounts of the stock valuation entries
    /// (`tenant::stock_valuation`); `None`: chosen by hand.
    fn stock_valuation(&self) -> Option<&'static valuation::StockValuationRules> {
        None
    }
    /// The rate source and exchange accounts of the currency module
    /// (`countries/<cc>/currency.json`); `None`: manual rates, accounts in
    /// the settings.
    fn currency_rules(&self) -> Option<&'static currency::CurrencyRules> {
        None
    }
    /// The depreciation rules, disposal accounts and suggested models
    /// (`tenant::assets`); `None`: no restrictions, no suggestions.
    fn asset_rules(&self) -> Option<&'static valuation::AssetRules> {
        None
    }
    /// The account code prefixes of trade receivables and payables, for
    /// the aged balances and the partner ledger (besides the accounts of
    /// the invoicing settings).
    fn receivable_prefixes(&self) -> &'static [&'static str] {
        &[]
    }
    fn payable_prefixes(&self) -> &'static [&'static str] {
        &[]
    }
}

/// Every report a pack can have: the routes and menu items of the same name.
pub const REPORTS: [&str; 4] = [
    "vat_returns",
    "vat_listings",
    "fiches_28150",
    "annual_accounts",
];

/// The bank statement format CODA (Febelfin).
pub const CODA: &str = "coda";

/// Companies with data whose country is not known (no stored country, none
/// derivable from the owner profile): the behaviour from before the packs,
/// when Obvia had only Belgian rules. Never offered in the country list.
struct Legacy;

impl CountryPack for Legacy {
    fn country(&self) -> &str {
        ""
    }
    fn legacy(&self) -> bool {
        true
    }
    fn selectable(&self) -> bool {
        false
    }
    // No reports (as the VAT return since A1), but CODA and the Belgian
    // chart stay, as before the packs.
    fn bank_formats(&self) -> &'static [&'static str] {
        be::Belgium.bank_formats()
    }
    fn chart_templates(&self) -> &'static [&'static str] {
        be::Belgium.chart_templates()
    }
    fn chart_template(&self, name: &str, on: NaiveDate) -> Option<&'static str> {
        be::Belgium.chart_template(name, on)
    }
    // Every final invoice got a Belgian structured reference before the
    // packs.
    fn payment_reference(&self, year: i32, number: i32) -> Option<String> {
        be::Belgium.payment_reference(year, number)
    }
    fn creditor_reference(&self, text: &str) -> Option<(&'static str, String)> {
        be::Belgium.creditor_reference(text)
    }
    fn receivable_prefixes(&self) -> &'static [&'static str] {
        be::Belgium.receivable_prefixes()
    }
    fn payable_prefixes(&self) -> &'static [&'static str] {
        be::Belgium.payable_prefixes()
    }
}

/// Companies of a known country Obvia has no pack for: no reports, no
/// bank formats, no chart, no payment reference; the screens say what is
/// not available (`CompanyPack::unavailable_reports`). Never offered in
/// the country list.
struct Unsupported;

impl CountryPack for Unsupported {
    fn country(&self) -> &str {
        ""
    }
    fn selectable(&self) -> bool {
        false
    }
}

/// The packs built into the core (Cargo features `be`, `hu`).
static BUILT_IN: &[&dyn CountryPack] = &[
    #[cfg(feature = "be")]
    &be::Belgium,
    #[cfg(feature = "hu")]
    &hu::Hungary,
];

/// The packs registered by pack crates through the SDK
/// ([`sdk::register`]).
static REGISTERED: LazyLock<RwLock<Vec<&'static dyn CountryPack>>> =
    LazyLock::new(|| RwLock::new(Vec::new()));

/// The pack of companies whose country is not known.
pub static LEGACY: &dyn CountryPack = &Legacy;

/// The pack of known countries without a pack of their own.
pub static UNSUPPORTED: &dyn CountryPack = &Unsupported;

/// The pack of a country (ISO code); "" (not known): the legacy pack; a
/// country without a pack: the unsupported pack.
pub fn pack(country: &str) -> &'static dyn CountryPack {
    if country.is_empty() {
        return LEGACY;
    }
    packs()
        .into_iter()
        .find(|p| p.country() == country)
        .unwrap_or(UNSUPPORTED)
}

/// Whether `pack` is the legacy pack (a company whose country is unknown).
pub fn is_legacy(pack: &dyn CountryPack) -> bool {
    pack.legacy()
}

/// The packs a new company can choose.
pub fn selectable() -> Vec<&'static dyn CountryPack> {
    packs().into_iter().filter(|p| p.selectable()).collect()
}

/// Every pack (without the legacy pack), also those not offered yet: the
/// built-in ones, then those registered through the SDK.
pub fn packs() -> Vec<&'static dyn CountryPack> {
    let registered = REGISTERED.read().unwrap_or_else(|e| e.into_inner());
    BUILT_IN
        .iter()
        .copied()
        .chain(registered.iter().copied())
        .collect()
}

/// The data of every country folder, also those without a pack yet.
/// The folders of the packs that are not complete (each on its own branch
/// `land-<cc>` until it is): no code reads their data yet, the tests do.
#[cfg(test)]
pub(crate) fn unfinished_pack_folders() -> Vec<String> {
    PACK_FILES
        .iter()
        .zip(infos())
        .filter(|(_, info)| !info.complete)
        .map(|((folder, _), _)| folder.to_string())
        .collect()
}

pub fn infos() -> &'static [PackInfo] {
    &INFOS
}

/// The country of a company derived from its VAT number, else from its
/// address, as an ISO code (EL in a VAT number is Greece, GR).
pub fn derive_country(vat_number: Option<&str>, address_country: Option<&str>) -> Option<String> {
    party_country(vat_number, address_country).map(|c| if c == "EL" { "GR".into() } else { c })
}

/// The company's country: the one stored (`company_country`), else derived
/// from the owner profile as before the packs.
pub async fn company_country(conn: &mut PgConnection) -> RepositoryResult<Option<String>> {
    let stored: Option<String> =
        sqlx::query_scalar("SELECT country_code FROM company_country WHERE id")
            .fetch_optional(&mut *conn)
            .await?;
    if stored.is_some() {
        return Ok(stored);
    }
    let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT o.vat_number, a.country_code FROM owner_profile o
         LEFT JOIN address a ON a.id = o.billing_address
         ORDER BY o.id LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.and_then(|(vat, country)| derive_country(vat.as_deref(), country.as_deref())))
}

/// The pack of a company country: the country's own pack; without one,
/// the legacy pack while the country is unknown or only derived from the
/// owner profile (`confirmed` false: it may still be corrected, e.g. a
/// Belgian company with a foreign address), the unsupported pack once the
/// country is confirmed or chosen.
///
/// In a build without some packs (ADR 0017) the legacy pack, which has the
/// Belgian rules, is never given in their place: a derived country whose
/// pack was left out of the build, and any company while the Belgian pack
/// is left out, get the unsupported pack. [`warn_left_out_packs`] names
/// those companies at startup.
pub fn pack_of(country: Option<&str>, confirmed: bool) -> &'static dyn CountryPack {
    match country.map(pack) {
        Some(p) if !p.country().is_empty() => p,
        Some(_) if confirmed => UNSUPPORTED,
        Some(_) if country.is_some_and(pack_left_out) => UNSUPPORTED,
        _ if !legacy_built() => UNSUPPORTED,
        _ => LEGACY,
    }
}

/// Whether the country has a pack (a complete country folder) that is not
/// built into this server (ADR 0017).
pub fn pack_left_out(country: &str) -> bool {
    pack(country).country() != country
        && infos()
            .iter()
            .any(|info| info.country == country && info.complete)
}

/// Whether the legacy pack can be given: it has the Belgian rules, so only
/// in a build with the Belgian pack.
fn legacy_built() -> bool {
    pack("BE").country() == "BE"
}

/// Why a company gets the unsupported pack in this build where a build
/// with every pack would give it its own or the legacy pack; `None` when
/// the build is not the reason.
pub fn left_out_reason(country: Option<&str>, confirmed: bool) -> Option<String> {
    let state = if confirmed { "confirmed" } else { "derived" };
    match country {
        Some(c) if pack_left_out(c) => Some(format!(
            "the pack of its country {c} ({state}) is not in this build"
        )),
        Some(c) if !c.is_empty() && confirmed => None,
        Some(c) if !pack(c).country().is_empty() => None,
        _ if !legacy_built() => Some(
            "its country is unknown or has no pack, and the legacy pack (Belgian rules) \
             is not in this build"
                .into(),
        ),
        _ => None,
    }
}

/// ADR 0017: logs a warning at startup for every company whose pack is not
/// built into this server; such a company runs without country rules (the
/// unsupported pack), never with another country's.
pub async fn warn_left_out_packs<A: crate::common::AppStateInterface + ?Sized>(app_state: &A) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("country packs: companies not read: {e}");
            return;
        }
    };
    for tenant in tenants {
        let (country, confirmed) = match company_country_state(app_state, tenant.id).await {
            Ok(state) => state,
            Err(e) => {
                tracing::warn!(
                    "country packs: company {}: country not read: {e}",
                    tenant.id
                );
                continue;
            }
        };
        if let Some(reason) = left_out_reason(country.as_deref(), confirmed) {
            tracing::warn!(
                "country packs: company {} ({}): {reason}; it gets no country rules \
                 (unsupported) until the server is built with that pack",
                tenant.id,
                tenant.name
            );
        }
    }
}

/// The country of the company and whether it is confirmed: from the
/// stored row (`derived` false: chosen or confirmed), else derived (not
/// confirmed).
fn resolve(
    stored: Option<(String, bool)>,
    derived: impl FnOnce() -> Option<String>,
) -> (Option<String>, bool) {
    match stored {
        Some((country, derived_row)) => (Some(country), !derived_row),
        None => (derived(), false),
    }
}

/// The pack of the company of a tenant.
pub async fn company_pack<A: crate::common::TenantRepositoryProvider + ?Sized>(
    app_state: &A,
    tenant_id: uuid::Uuid,
) -> RepositoryResult<&'static dyn CountryPack> {
    let (country, confirmed) = company_country_state(app_state, tenant_id).await?;
    Ok(pack_of(country.as_deref(), confirmed))
}

/// The company's country of a tenant and whether it is confirmed.
pub async fn company_country_state<A: crate::common::TenantRepositoryProvider + ?Sized>(
    app_state: &A,
    tenant_id: uuid::Uuid,
) -> RepositoryResult<(Option<String>, bool)> {
    let repo = app_state.countries_repo(tenant_id)?;
    let stored = repo.stored_country().await?;
    let derived = if stored.is_none() {
        repo.company_country().await?
    } else {
        None
    };
    Ok(resolve(stored, || derived))
}

/// The pack of the company.
pub async fn pack_for(conn: &mut PgConnection) -> RepositoryResult<&'static dyn CountryPack> {
    let stored: Option<(String, bool)> =
        sqlx::query_as("SELECT country_code, derived FROM company_country WHERE id")
            .fetch_optional(&mut *conn)
            .await?;
    let derived = if stored.is_none() {
        company_country(conn).await?
    } else {
        None
    };
    let (country, confirmed) = resolve(stored, || derived);
    Ok(pack_of(country.as_deref(), confirmed))
}

/// The company's time zone: the pack's, else Europe/Brussels (the
/// companies without a known country are the Belgian ones of before the
/// packs). The day of a stock movement and of the jobs is taken in it.
pub async fn company_time_zone(conn: &mut PgConnection) -> RepositoryResult<chrono_tz::Tz> {
    let pack = pack_for(conn).await?;
    Ok(pack
        .setup()
        .and_then(|s| s.time_zone.as_deref())
        .and_then(|tz| tz.parse().ok())
        .unwrap_or(chrono_tz::Europe::Brussels))
}

/// Today in the company's time zone.
pub async fn company_today(conn: &mut PgConnection) -> RepositoryResult<NaiveDate> {
    let tz = company_time_zone(conn).await?;
    Ok(chrono::Utc::now().with_timezone(&tz).date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::dated::DatedList;
    use pretty_assertions::assert_eq;
    use serde_json::Value;
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../countries")
    }

    #[test]
    fn every_country_folder_has_a_pack_file_and_a_readme() {
        let mut folders: Vec<String> = std::fs::read_dir(root())
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name != "eu")
            .collect();
        folders.sort();
        let embedded: Vec<String> = PACK_FILES.iter().map(|(f, _)| f.to_string()).collect();
        assert_eq!(folders, embedded, "every country folder needs a pack.json");
        for (folder, info) in PACK_FILES.iter().zip(infos()) {
            assert_eq!(info.country, folder.0.to_uppercase());
            assert!(
                root().join(folder.0).join("README.md").is_file(),
                "{}",
                folder.0
            );
        }
        assert!(root().join("README.md").is_file());
        assert!(root().join("eu/README.md").is_file());
    }

    #[test]
    fn only_complete_packs_with_code_can_be_chosen() {
        let chosen: Vec<&str> = selectable().iter().map(|p| p.country()).collect();
        assert_eq!(chosen, vec!["BE", "HU"]);
        for i in infos() {
            if i.complete {
                assert_eq!(
                    pack(&i.country).country(),
                    i.country,
                    "{} has no code",
                    i.country
                );
            }
        }
        for country in ["NL", "DE", "FR", "GR", "XX", ""] {
            assert!(!pack(country).selectable());
            assert_eq!(pack(country).country(), "");
        }
    }

    /// Issue #7: a known country without a pack gets no Belgian rules;
    /// only a company whose country is unknown keeps the behaviour from
    /// before the packs.
    #[test]
    fn a_country_without_a_pack_gets_no_belgian_rules() {
        let on = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        for country in ["NL", "DE", "GR", "XX"] {
            let p = pack(country);
            assert!(!is_legacy(p), "{country}");
            assert!(p.vat_return(on).is_none(), "{country}");
            assert!(p.reports().is_empty(), "{country}");
            assert!(p.bank_formats().is_empty(), "{country}");
            assert!(p.chart_templates().is_empty(), "{country}");
            assert!(p.chart_template("be_mar", on).is_none(), "{country}");
            assert_eq!(p.payment_reference(2027, 1), None, "{country}");
        }
        // Unknown: as before the packs.
        assert!(is_legacy(pack_of(None, false)) && is_legacy(pack("")));
        // A country without a pack: legacy while only derived (it may be
        // corrected), unsupported once confirmed or chosen.
        assert!(is_legacy(pack_of(Some("NL"), false)));
        assert!(!is_legacy(pack_of(Some("NL"), true)));
        assert!(pack_of(Some("NL"), true).bank_formats().is_empty());
        // A country with a pack has it either way.
        for confirmed in [false, true] {
            assert_eq!(pack_of(Some("BE"), confirmed).country(), "BE");
            assert_eq!(pack_of(Some("HU"), confirmed).country(), "HU");
        }
        assert_eq!(
            resolve(Some(("NL".into(), true)), || None),
            (Some("NL".into()), false)
        );
        assert_eq!(
            resolve(Some(("NL".into(), false)), || None),
            (Some("NL".into()), true)
        );
        assert_eq!(
            resolve(None, || Some("BE".into())),
            (Some("BE".into()), false)
        );
        assert_eq!(LEGACY.bank_formats(), &[CODA]);
        assert!(LEGACY.payment_reference(2027, 1).is_some());
        assert!(LEGACY.reports().is_empty());
        assert!(!is_legacy(pack("BE")) && !is_legacy(pack("HU")));
    }

    /// The pack decides what pack_on decided before: the Belgian VAT return
    /// for Belgium only.
    #[test]
    fn the_vat_return_comes_with_the_belgian_pack_only() {
        let on = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        assert!(pack("BE").vat_return(on).is_some());
        // Before the first version of the grids Obvia has: none.
        let before = NaiveDate::from_ymd_opt(2009, 12, 31).unwrap();
        assert!(pack("BE").vat_return(before).is_none());
        for country in ["HU", "NL", "GR", "XX"] {
            assert!(pack(country).vat_return(on).is_none(), "{country}");
        }
        assert!(LEGACY.vat_return(on).is_none());
    }

    #[test]
    fn the_country_is_derived_as_before() {
        assert_eq!(
            derive_country(Some("BE 0123.456.749"), Some("NL")).as_deref(),
            Some("BE")
        );
        assert_eq!(
            derive_country(Some("be0123456749"), None).as_deref(),
            Some("BE")
        );
        assert_eq!(
            derive_country(Some("0123456749"), Some(" hu ")).as_deref(),
            Some("HU")
        );
        assert_eq!(
            derive_country(Some("EL123456789"), None).as_deref(),
            Some("GR")
        );
        assert_eq!(derive_country(None, Some("gr")).as_deref(), Some("GR"));
        assert_eq!(derive_country(None, Some("BEL")), None);
        assert_eq!(derive_country(None, None), None);
    }

    /// Every list of dated entries under `countries/` follows the rule:
    /// a source, no overlap, no gap.
    /// Every chart a pack lists in its `versions.json`: numeric codes, each
    /// once, and a name.
    #[test]
    fn charts_of_accounts_are_well_formed() {
        let mut charts = 0;
        for entry in std::fs::read_dir(root()).unwrap() {
            let versions = entry.unwrap().path().join("versions.json");
            let Ok(text) = std::fs::read_to_string(&versions) else {
                continue;
            };
            let json: Value = serde_json::from_str(&text).unwrap();
            let Some(list) = json["chart_of_accounts"].as_array() else {
                continue;
            };
            for version in list {
                let file = versions
                    .parent()
                    .unwrap()
                    .join(version["file"].as_str().unwrap());
                let accounts: Vec<Value> =
                    serde_json::from_str(&std::fs::read_to_string(&file).unwrap())
                        .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
                assert!(!accounts.is_empty(), "{}", file.display());
                let mut codes = std::collections::BTreeSet::new();
                for account in &accounts {
                    let code = account["code"].as_str().unwrap();
                    assert!(
                        !code.is_empty() && code.chars().all(|c| c.is_ascii_digit()),
                        "{} {code}",
                        file.display()
                    );
                    assert!(codes.insert(code), "{} {code} twice", file.display());
                    let named = account.as_object().unwrap().iter().any(|(k, v)| {
                        k.starts_with("name_") && v.as_str().is_some_and(|s| !s.trim().is_empty())
                    });
                    assert!(named, "{} {code} has no name", file.display());
                }
                charts += 1;
            }
        }
        assert!(charts >= 1);
    }

    #[test]
    fn all_dated_data_is_valid() {
        let unfinished = unfinished_pack_folders();
        let mut stack = vec![root()];
        let mut found: Vec<String> = Vec::new();
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "json")
                    || path.file_name().is_some_and(|n| n == "pack.json")
                {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let json: Value = serde_json::from_str(&text)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                let Value::Object(lists) = json else { continue };
                let relative = path.strip_prefix(root()).unwrap().display().to_string();
                let folder = relative.split('/').next().unwrap_or_default().to_string();
                for (name, list) in lists {
                    let dated = list
                        .as_array()
                        .is_some_and(|a| a.iter().any(|e| e.get("valid_from").is_some()));
                    // An unfinished pack (on its own branch) is not in the
                    // list below: each of its lists must be dated.
                    if unfinished.contains(&folder) && list.is_array() {
                        assert!(dated, "{relative} {name} has no dates");
                    }
                    if dated {
                        if !unfinished.contains(&folder) {
                            found.push(format!("{relative} {name}"));
                        }
                        if let Err(errors) = DatedList::<Value>::parse(&list.to_string()) {
                            panic!("{} {name}: {errors:?}", path.display());
                        }
                    }
                }
            }
        }
        // Every dated list of the finished packs and eu/, so that a file the
        // walk misses (or a list that lost its dates) is noticed. A new dated
        // list is added here.
        found.sort();
        let mut expected = [
            "be/fiche_28150.json boxes",
            "be/fiche_28150.json threshold",
            "be/late_payment.json commercial_rates",
            "be/late_payment.json consumer_damages",
            "be/late_payment.json fixed_indemnity",
            "be/assets.json asset_rules",
            "be/legal_mentions.json legal_mentions",
            "be/versions.json annual_accounts",
            "be/versions.json chart_of_accounts",
            "be/versions.json vat_return",
            "be/vat_rates.json vat_rates",
            "hu/vat_rates.json vat_rates",
            "be/retention.json retention",
            "hu/retention.json retention",
            "eu/identifier_schemes.json identifier_schemes",
            "eu/member_states.json member_states",
            "eu/member_states.json other_vat_areas",
            "eu/vat_categories.json vat_categories",
        ];
        expected.sort();
        assert_eq!(found, expected);
    }
}
