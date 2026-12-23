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

//! The rules of a country pack (`countries/be/vat_return_grids.json`) and the engine that turns
//! the facts of a posted sales or purchase document into grid amounts.
//! Pure functions: the database side is in `record.rs`.

use crate::countries::eu;
pub use crate::tenant::vat_regimes::margin::{MarginPosted, MarginVat, margin_vat};
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

/// The Belgian grids of a 2027 period, for tests.
#[cfg(test)]
pub fn be_test_pack() -> &'static Pack {
    crate::countries::be::vat_return_pack(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
        .expect("countries/be: VAT return grids for 2027")
}

/// Where the other party is established, as seen from the company.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Region {
    /// The company's own country ("BE" in the Belgian pack, "HOME" in any).
    #[serde(rename = "BE", alias = "HOME")]
    Home,
    /// Another EU member state.
    #[serde(rename = "EU")]
    Eu,
    #[serde(rename = "NON_EU")]
    NonEu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Supply {
    Goods,
    Services,
    Triangular,
    /// Exempt with a right to deduct or under another article than 44
    /// (art. 39-42, 44bis): category E in grid 47 instead of 00.
    ExemptOther,
    /// Works on immovable property under the co-contractor regime
    /// (category AE; Belgium: art. 20 KB nr. 1, grid 45 for the seller,
    /// 87/56 for the buyer). Only the legal mention differs from AE.
    ImmovableWorks,
    /// A supply under the margin scheme for second-hand goods (category E;
    /// Belgium: art. 58 §4 WBTW): VAT on the margin, see [`MarginRule`].
    Margin,
}

impl Supply {
    pub fn parse(text: &str) -> Option<Supply> {
        match text {
            "goods" => Some(Supply::Goods),
            "services" => Some(Supply::Services),
            "triangular" => Some(Supply::Triangular),
            "exempt_other" => Some(Supply::ExemptOther),
            "immovable_works" => Some(Supply::ImmovableWorks),
            "margin" => Some(Supply::Margin),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SaleRule {
    pub category: String,
    #[serde(default)]
    pub rate: Option<String>,
    #[serde(default)]
    pub region: Option<Region>,
    #[serde(default)]
    pub supply: Option<Supply>,
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub vat: Option<String>,
    #[serde(default)]
    pub credit_base: Option<String>,
    #[serde(default)]
    pub credit_vat: Option<String>,
}

/// How a credit note shows on the return.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreditNotes {
    /// In grids of their own (`credit_base`, `credit_vat`, `credit_grid`,
    /// `credit_deductible_vat`), as positive amounts: Belgium (grids 49,
    /// 64, 85, 63).
    #[default]
    OwnGrids,
    /// In the grids of an invoice, as negative amounts: a credit note
    /// lowers the rubriek of the invoice it corrects (the Netherlands).
    Negative,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CostGrid {
    pub account_prefix: String,
    pub grid: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReverseChargeRule {
    #[serde(default)]
    pub region: Option<Region>,
    #[serde(default)]
    pub supply: Option<Supply>,
    pub base: String,
    pub vat: String,
    /// Only with [`CreditNotes::OwnGrids`].
    #[serde(default)]
    pub credit_base: Option<String>,
    #[serde(default)]
    pub credit_vat: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PurchaseRules {
    /// The grid of a cost by its account (first matching prefix); none: the
    /// cost is not on the return.
    pub cost_grids: Vec<CostGrid>,
    /// Only with [`CreditNotes::OwnGrids`].
    #[serde(default)]
    pub credit_grid: Option<String>,
    pub deductible_vat: String,
    /// Only with [`CreditNotes::OwnGrids`].
    #[serde(default)]
    pub credit_deductible_vat: Option<String>,
    pub goods_account_prefixes: Vec<String>,
    pub reverse_charge: Vec<ReverseChargeRule>,
}

/// The margin scheme for second-hand goods: the VAT is calculated on the
/// margin (sale price minus purchase price, VAT included) at `rate`; the
/// margin without that VAT goes to `base`, the VAT to `vat`, and the
/// purchase price of the goods sold to `purchase` (Belgium: grid 00, "for
/// statistical purposes"). A supply without margin adds no VAT. Sold to a
/// customer outside the EU the goods are exported: no VAT on the margin and
/// the price in `export_base` (Belgium: art. 39 WBTW, grid 47).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarginRule {
    pub rate: String,
    #[serde(default)]
    pub purchase: Option<String>,
    #[serde(default)]
    pub export_base: Option<String>,
    pub base: String,
    pub vat: String,
    /// Only with [`CreditNotes::OwnGrids`].
    #[serde(default)]
    pub credit_base: Option<String>,
    #[serde(default)]
    pub credit_vat: Option<String>,
}

/// Import VAT of goods from outside the EU, recorded from the customs
/// declaration. Paid to customs: only the deductible VAT
/// (`purchases.deductible_vat`). Reverse-charged on the return (Belgium:
/// licence ET 14.000, art. 5 §3 KB nr. 7): the base in `deferred_base`,
/// the VAT due in `deferred_vat`, and the deductible VAT as well.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRules {
    pub deferred_base: String,
    pub deferred_vat: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Form {
    pub computed: Vec<String>,
    pub manual: Vec<String>,
    pub due: Vec<String>,
    pub deductible: Vec<String>,
    pub balance_due: String,
    pub balance_recoverable: String,
    pub xml_grids: Vec<String>,
    pub client_listing_base: Vec<String>,
    pub client_listing_credit: Vec<String>,
    pub client_listing_vat: Vec<String>,
    pub client_listing_credit_vat: Vec<String>,
    pub client_listing_threshold: String,
    pub intra_listing: BTreeMap<String, String>,
    pub intra_listing_credit: Vec<String>,
    /// Stored codes carry a listing letter that the form grid drops
    /// (`46L` counts in 46): Belgium.
    #[serde(default)]
    pub listing_suffix: bool,
    /// The form grid of a stored code, where it differs from the code
    /// (e.g. the VAT column of a Dutch rubriek, `1aB`, in its own line).
    #[serde(default)]
    pub form_grids: BTreeMap<String, String>,
    /// How the grids of `manual` are typed in: labels, whether they can
    /// still be changed, whether they take negative amounts. A grid of
    /// `manual` without an entry here gets the defaults of
    /// [`ManualField`] (`docs/country-pack.md`, "Manual fields").
    #[serde(default)]
    pub manual_fields: Vec<ManualFieldRule>,
    /// Manual grids the settlement entry does not book (Belgium: 61, 62),
    /// left out of the balance compared with the books.
    #[serde(default)]
    pub not_booked: Vec<String>,
}

/// The pack file's rule for one grid typed in by hand.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualFieldRule {
    pub code: String,
    /// The label per language (nl, fr, en, hu); missing: the screen's own.
    #[serde(default)]
    pub label: BTreeMap<String, String>,
    /// `false`: a grid kept from an older form (Belgium: 91), shown and
    /// counted as stored, never changed.
    #[serde(default = "yes")]
    pub editable: bool,
    /// Negative amounts allowed (a correction).
    #[serde(default)]
    pub signed: bool,
}

fn yes() -> bool {
    true
}

/// A grid typed in by hand, as the server checks it and the screen shows
/// it (`VatReturnView::manual_fields`): one definition for both.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct ManualField {
    /// The form grid ("61").
    pub code: String,
    /// The label per language; empty: the screen's own label.
    pub label: BTreeMap<String, String>,
    /// The amount can be changed on a draft; `false`: read-only.
    pub editable: bool,
    /// Negative amounts are allowed.
    pub signed: bool,
}

impl Form {
    /// The grids typed in by hand in the order of `manual`, each with its
    /// rule (or the defaults: editable, not signed, no label).
    pub fn manual_definition(&self) -> Vec<ManualField> {
        self.manual
            .iter()
            .map(|code| {
                let rule = self.manual_fields.iter().find(|f| &f.code == code);
                ManualField {
                    code: code.clone(),
                    label: rule.map(|r| r.label.clone()).unwrap_or_default(),
                    editable: rule.is_none_or(|r| r.editable),
                    signed: rule.is_some_and(|r| r.signed),
                }
            })
            .collect()
    }
}

/// The file the return and the listings are filed with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filing {
    /// No file: the figures are typed over on the tax authority's site.
    #[default]
    None,
    /// The Belgian Intervat XML (return, client and intra-Community
    /// listings).
    Intervat,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Pack {
    pub country: String,
    #[serde(default)]
    pub credit_notes: CreditNotes,
    #[serde(default)]
    pub filing: Filing,
    pub sales: Vec<SaleRule>,
    pub purchases: PurchaseRules,
    /// The margin scheme; none: a margin line cannot be posted.
    #[serde(default)]
    pub margin: Option<MarginRule>,
    /// Import VAT from customs declarations; none: only VAT paid to
    /// customs, deferred import VAT cannot be posted.
    #[serde(default)]
    pub imports: Option<ImportRules>,
    pub form: Form,
}

/// Grid code (with its listing suffix, e.g. `46L`) to signed amount.
pub type Grids = BTreeMap<String, BigDecimal>;

/// A line the pack has no rule for; the document cannot be posted.
#[derive(Clone, Debug, PartialEq)]
pub struct Unmapped {
    pub category: String,
    pub rate: Option<BigDecimal>,
}

/// Where an amount of a document goes: the grid of an invoice or the grid
/// of a credit note, and the sign.
#[derive(Clone, Copy)]
struct Direction {
    /// The credit-note grids of the rules.
    own_grids: bool,
    /// The amount enters negative.
    negative: bool,
}

impl Direction {
    fn of(credit_notes: CreditNotes, credit_note: bool) -> Direction {
        Direction {
            own_grids: credit_note && credit_notes == CreditNotes::OwnGrids,
            negative: credit_note && credit_notes == CreditNotes::Negative,
        }
    }

    /// The grid of an invoice or, in own grids, of a credit note.
    fn pick<'a>(self, invoice: Option<&'a str>, credit: Option<&'a str>) -> Option<&'a str> {
        if self.own_grids { credit } else { invoice }
    }

    fn signed(self, amount: &BigDecimal) -> BigDecimal {
        if self.negative {
            -amount
        } else {
            amount.clone()
        }
    }
}

fn add(grids: &mut Grids, grid: &str, amount: &BigDecimal) {
    if amount.is_zero() {
        return;
    }
    let sum = grids
        .entry(grid.to_string())
        .or_insert_with(BigDecimal::zero);
    *sum += amount;
}

/// A Belgian stored code with its listing letter: two digits and one
/// capital (`46L`, `48S`).
fn has_listing_suffix(code: &str) -> bool {
    let b = code.as_bytes();
    b.len() == 3 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2].is_ascii_uppercase()
}

/// The country of a party: the two letters in front of its VAT number,
/// otherwise the country of its address. ISO GR is written EL as in VAT
/// numbers.
pub fn party_country(vat_number: Option<&str>, address_country: Option<&str>) -> Option<String> {
    let vat: String = vat_number
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    let prefix: String = vat.chars().take(2).collect();
    let country = if prefix.len() == 2 && prefix.chars().all(|c| c.is_ascii_alphabetic()) {
        prefix
    } else {
        address_country
            .map(|c| c.trim().to_uppercase())
            .filter(|c| c.len() == 2)?
    };
    Some(if country == "GR" {
        "EL".into()
    } else {
        country
    })
}

/// The region of a party for a company established in `home`, on `on` (the
/// document date). A party without a known country counts as domestic.
pub fn region(home: &str, country: Option<&str>, on: NaiveDate) -> Region {
    match country {
        None => Region::Home,
        Some(c) if c == home => Region::Home,
        Some(c) if eu::is_eu_vat_prefix(c, on) => Region::Eu,
        Some(_) => Region::NonEu,
    }
}

/// A sales line as far as VAT is concerned.
#[derive(Clone, Debug)]
pub struct SaleLineFacts {
    pub tax_id: Uuid,
    pub category: String,
    pub rate: Option<BigDecimal>,
    pub supply: Option<Supply>,
    pub net: BigDecimal,
    /// Under the margin scheme: the purchase price of the goods of the line
    /// (quantity × purchase price); `None` elsewhere.
    pub margin_cost: Option<BigDecimal>,
    /// Under the margin scheme: what the final document put in the books
    /// (credit notes: what they take back); `None`: worked out from
    /// `margin_cost`.
    pub margin: Option<MarginPosted>,
}

fn rate_matches(rule: &Option<String>, rate: &Option<BigDecimal>) -> bool {
    match rule {
        None => true,
        Some(text) => match (BigDecimal::from_str(text), rate) {
            (Ok(wanted), Some(rate)) => &wanted == rate,
            _ => false,
        },
    }
}

/// A rule of a pack file that does not fit its credit-note mode.
#[derive(Clone, Debug, PartialEq)]
pub struct InvalidPack(pub String);

impl std::fmt::Display for InvalidPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Pack {
    /// Parses and checks a pack file ([`Pack::validate`]).
    pub fn parse(text: &str) -> Result<Pack, InvalidPack> {
        let pack: Pack = serde_json::from_str(text).map_err(|e| InvalidPack(e.to_string()))?;
        pack.validate()?;
        Ok(pack)
    }

    /// The credit-note grids fit the mode: with own grids the purchase
    /// and reverse-charge credit grids are required, with negative amounts
    /// every `credit_*` field is refused (it would never be used).
    pub fn validate(&self) -> Result<(), InvalidPack> {
        // A field rule for a grid that is not typed in would never be used.
        for rule in &self.form.manual_fields {
            if !self.form.manual.contains(&rule.code) {
                return Err(InvalidPack(format!(
                    "{}: form.manual_fields {} is not in form.manual",
                    self.country, rule.code
                )));
            }
        }
        let p = &self.purchases;
        let mut credit_fields = vec![
            ("purchases.credit_grid", p.credit_grid.is_some()),
            (
                "purchases.credit_deductible_vat",
                p.credit_deductible_vat.is_some(),
            ),
        ];
        for r in &p.reverse_charge {
            credit_fields.push(("reverse_charge.credit_base", r.credit_base.is_some()));
            credit_fields.push(("reverse_charge.credit_vat", r.credit_vat.is_some()));
        }
        if let Some(m) = &self.margin {
            if BigDecimal::from_str(&m.rate).is_err() {
                return Err(InvalidPack(format!(
                    "{}: margin.rate {} is not a number",
                    self.country, m.rate
                )));
            }
            credit_fields.push(("margin.credit_base", m.credit_base.is_some()));
            credit_fields.push(("margin.credit_vat", m.credit_vat.is_some()));
        }
        match self.credit_notes {
            CreditNotes::OwnGrids => {
                if let Some((field, _)) = credit_fields.iter().find(|(_, set)| !set) {
                    return Err(InvalidPack(format!(
                        "{}: {field} is required with own credit-note grids",
                        self.country
                    )));
                }
            }
            CreditNotes::Negative => {
                let sale_credit = self
                    .sales
                    .iter()
                    .any(|r| r.credit_base.is_some() || r.credit_vat.is_some());
                credit_fields.push(("sales.credit_base/credit_vat", sale_credit));
                if let Some((field, _)) = credit_fields.iter().find(|(_, set)| *set) {
                    return Err(InvalidPack(format!(
                        "{}: {field} is not used with negative credit notes",
                        self.country
                    )));
                }
            }
        }
        Ok(())
    }

    /// The form grid of a stored grid code: the pack's map, else the code
    /// without its listing letter (Belgium: `46L` counts in 46), else the
    /// code itself.
    pub fn form_grid<'a>(&'a self, code: &'a str) -> &'a str {
        if let Some(grid) = self.form.form_grids.get(code) {
            return grid;
        }
        if self.form.listing_suffix && has_listing_suffix(code) {
            &code[..2]
        } else {
            code
        }
    }

    fn sale_rule(&self, line: &SaleLineFacts, region: Region) -> Option<&SaleRule> {
        self.sales.iter().find(|r| {
            r.category == line.category
                && rate_matches(&r.rate, &line.rate)
                && r.region.is_none_or(|w| w == region)
                && r.supply.is_none_or(|w| Some(w) == line.supply)
        })
    }

    /// Grids of a sales invoice or credit note. `vat` is the VAT per tax
    /// (the document's breakdown).
    pub fn sale_grids(
        &self,
        credit_note: bool,
        region: Region,
        lines: &[SaleLineFacts],
        vat: &[(Uuid, BigDecimal)],
    ) -> Result<Grids, Unmapped> {
        let mut grids = Grids::new();
        let direction = Direction::of(self.credit_notes, credit_note);
        let unmapped = |line: &SaleLineFacts| Unmapped {
            category: line.category.clone(),
            rate: line.rate.clone(),
        };
        for line in lines {
            if line.supply == Some(Supply::Margin) {
                let rule = self.margin.as_ref().ok_or_else(|| unmapped(line))?;
                if self.margin_export(region) {
                    let export = rule.export_base.as_deref();
                    if let Some(grid) = direction.pick(export, rule.credit_base.as_deref()) {
                        add(&mut grids, grid, &direction.signed(&line.net));
                    }
                    continue;
                }
                let margin = match &line.margin {
                    Some(posted) => posted.clone(),
                    None => {
                        let vat = self.margin_vat(line).ok_or_else(|| unmapped(line))?;
                        MarginPosted {
                            base: vat.base,
                            vat: vat.vat,
                            purchase: line.margin_cost.clone().unwrap_or_default(),
                        }
                    }
                };
                // Grid 00 has no credit-note grid: a credit note takes its
                // share of the purchase price off it.
                if let Some(grid) = rule.purchase.as_deref() {
                    let amount = if direction.own_grids {
                        -margin.purchase.clone()
                    } else {
                        direction.signed(&margin.purchase)
                    };
                    add(&mut grids, grid, &amount);
                }
                if let Some(grid) = direction.pick(Some(&rule.base), rule.credit_base.as_deref()) {
                    add(&mut grids, grid, &direction.signed(&margin.base));
                }
                if let Some(grid) = direction.pick(Some(&rule.vat), rule.credit_vat.as_deref()) {
                    add(&mut grids, grid, &direction.signed(&margin.vat));
                }
                continue;
            }
            let rule = self.sale_rule(line, region).ok_or_else(|| unmapped(line))?;
            if let Some(grid) = direction.pick(rule.base.as_deref(), rule.credit_base.as_deref()) {
                add(&mut grids, grid, &direction.signed(&line.net));
            }
        }
        for (tax_id, amount) in vat {
            if amount.is_zero() {
                continue;
            }
            let Some(line) = lines
                .iter()
                .find(|l| l.tax_id == *tax_id && l.supply != Some(Supply::Margin))
            else {
                continue;
            };
            let rule = self.sale_rule(line, region).ok_or_else(|| unmapped(line))?;
            match direction.pick(rule.vat.as_deref(), rule.credit_vat.as_deref()) {
                Some(grid) => add(&mut grids, grid, &direction.signed(amount)),
                None => return Err(unmapped(line)),
            }
        }
        Ok(grids)
    }

    /// A margin-scheme sale to `region` is an export (no VAT on the margin).
    pub fn margin_export(&self, region: Region) -> bool {
        region == Region::NonEu
            && self
                .margin
                .as_ref()
                .is_some_and(|m| m.export_base.is_some())
    }

    /// The margin rate of the pack, in percent.
    pub fn margin_rate(&self) -> Option<BigDecimal> {
        BigDecimal::from_str(&self.margin.as_ref()?.rate).ok()
    }

    /// The VAT on the margin of a margin-scheme line at the pack's margin
    /// rate; `None` when the pack has no margin scheme.
    pub fn margin_vat(&self, line: &SaleLineFacts) -> Option<MarginVat> {
        let rule = self.margin.as_ref()?;
        let rate = BigDecimal::from_str(&rule.rate).ok()?;
        let cost = line.margin_cost.clone().unwrap_or_default();
        Some(margin_vat(&rate, &line.net, &cost))
    }

    /// Grids of the import VAT of a customs declaration; `None` when the
    /// VAT is deferred (reverse-charged) and the pack has no rule for it.
    pub fn import_grids(&self, facts: &ImportFacts) -> Option<Grids> {
        let mut grids = Grids::new();
        if facts.deferred {
            let rule = self.imports.as_ref()?;
            add(&mut grids, &rule.deferred_base, &facts.vat_base);
            add(&mut grids, &rule.deferred_vat, &facts.vat);
        }
        add(
            &mut grids,
            &self.purchases.deductible_vat,
            &facts.deductible_vat,
        );
        Some(grids)
    }

    /// The cost grid of an expense account. The Belgian rules end with the
    /// prefix "" (grid 82), so every account has one there.
    fn cost_grid(&self, account_code: &str) -> Option<&str> {
        self.purchases
            .cost_grids
            .iter()
            .find(|c| account_code.starts_with(&c.account_prefix))
            .map(|c| c.grid.as_str())
    }

    /// Goods or services for a reverse-charge purchase line: the supply
    /// kind of its tax, goods for category K, otherwise by the account
    /// (merchandise, raw materials and fixed assets are goods).
    fn purchase_supply(&self, line: &PurchaseLineFacts) -> Supply {
        if let Some(supply) = line
            .supply
            .filter(|s| !matches!(s, Supply::ExemptOther | Supply::Margin))
        {
            return supply;
        }
        if line.category == "K" {
            return Supply::Goods;
        }
        if self
            .purchases
            .goods_account_prefixes
            .iter()
            .any(|p| line.account_code.starts_with(p.as_str()))
        {
            Supply::Goods
        } else {
            Supply::Services
        }
    }

    fn reverse_charge_rule(&self, region: Region, supply: Supply) -> Option<&ReverseChargeRule> {
        self.purchases
            .reverse_charge
            .iter()
            .find(|r| r.region.is_none_or(|w| w == region) && r.supply.is_none_or(|w| w == supply))
    }

    /// Grids of a purchase invoice or credit note.
    pub fn purchase_grids(&self, facts: &PurchaseFacts) -> Grids {
        let mut grids = Grids::new();
        let p = &self.purchases;
        let direction = Direction::of(self.credit_notes, facts.credit_note);
        for (account_code, amount) in &facts.costs {
            if direction.own_grids {
                // A credit note received goes to 85 only (84 under reverse
                // charge, below); grids 81-83 are not lowered.
                if let (false, Some(grid)) = (facts.reverse_charge, p.credit_grid.as_deref()) {
                    add(&mut grids, grid, amount);
                }
            } else if let Some(grid) = self.cost_grid(account_code) {
                add(&mut grids, grid, &direction.signed(amount));
            }
        }
        let mut vat_rule: Option<&ReverseChargeRule> = None;
        if facts.reverse_charge {
            for line in &facts.lines {
                let supply = self.purchase_supply(line);
                let Some(rule) = self.reverse_charge_rule(facts.region, supply) else {
                    continue;
                };
                vat_rule.get_or_insert(rule);
                if let Some(grid) = direction.pick(Some(&rule.base), rule.credit_base.as_deref()) {
                    add(&mut grids, grid, &direction.signed(&line.net));
                }
            }
        }
        if let Some(rule) = vat_rule
            && let Some(grid) = direction.pick(Some(&rule.vat), rule.credit_vat.as_deref())
        {
            add(&mut grids, grid, &direction.signed(&facts.total_vat));
        }
        let deductible =
            direction.pick(Some(&p.deductible_vat), p.credit_deductible_vat.as_deref());
        if let Some(grid) = deductible {
            add(
                &mut grids,
                grid,
                &direction.signed(&facts.total_deductible_vat),
            );
        }
        grids
    }
}

/// The import VAT of a final customs declaration.
#[derive(Clone, Debug)]
pub struct ImportFacts {
    /// Reverse-charged on the return instead of paid to customs.
    pub deferred: bool,
    pub vat_base: BigDecimal,
    pub vat: BigDecimal,
    pub deductible_vat: BigDecimal,
}

/// A purchase line as far as VAT is concerned.
#[derive(Clone, Debug)]
pub struct PurchaseLineFacts {
    pub category: String,
    pub supply: Option<Supply>,
    pub account_code: String,
    pub net: BigDecimal,
}

#[derive(Clone, Debug)]
pub struct PurchaseFacts {
    pub credit_note: bool,
    pub reverse_charge: bool,
    pub region: Region,
    /// Cost per expense account code: nets plus non-deductible VAT.
    pub costs: Vec<(String, BigDecimal)>,
    pub lines: Vec<PurchaseLineFacts>,
    pub total_vat: BigDecimal,
    pub total_deductible_vat: BigDecimal,
}

/// The sums of a return: computed grids per form grid, plus the manual
/// grids, the totals and the balance (71 or 72).
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnTotals {
    /// Every grid with an amount, by form grid ("00".."91").
    pub grids: BTreeMap<String, BigDecimal>,
    pub due: BigDecimal,
    pub deductible: BigDecimal,
}

impl Pack {
    /// Adds manual grids to the computed sums and works out XX, YY and the
    /// balance grid.
    pub fn totals(
        &self,
        computed: &BTreeMap<String, BigDecimal>,
        manual: &BTreeMap<String, BigDecimal>,
    ) -> ReturnTotals {
        let mut grids: BTreeMap<String, BigDecimal> = BTreeMap::new();
        for (code, amount) in computed {
            let sum = grids
                .entry(self.form_grid(code).to_string())
                .or_insert_with(BigDecimal::zero);
            *sum += amount;
        }
        for (code, amount) in manual {
            if self.form.manual.contains(code) && !amount.is_zero() {
                grids.insert(code.clone(), amount.clone());
            }
        }
        grids.retain(|_, v| !v.is_zero());
        let sum = |codes: &[String]| -> BigDecimal {
            codes
                .iter()
                .filter_map(|c| grids.get(c))
                .fold(BigDecimal::zero(), |s, v| s + v)
        };
        let due = sum(&self.form.due).with_scale(2);
        let deductible = sum(&self.form.deductible).with_scale(2);
        grids.remove(&self.form.balance_due);
        grids.remove(&self.form.balance_recoverable);
        if due >= deductible {
            grids.insert(
                self.form.balance_due.clone(),
                (&due - &deductible).with_scale(2),
            );
        } else {
            grids.insert(
                self.form.balance_recoverable.clone(),
                (&deductible - &due).with_scale(2),
            );
        }
        ReturnTotals {
            grids,
            due,
            deductible,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn grids(pairs: &[(&str, &str)]) -> Grids {
        pairs.iter().map(|(g, a)| (g.to_string(), d(a))).collect()
    }

    fn sale(
        category: &str,
        rate: Option<&str>,
        supply: Option<Supply>,
        net: &str,
    ) -> SaleLineFacts {
        SaleLineFacts {
            tax_id: Uuid::from_u128(
                rate.map_or(0, |r| r.len() as u128) + category.len() as u128 * 100,
            ),
            category: category.into(),
            rate: rate.map(d),
            supply,
            net: d(net),
            margin_cost: None,
            margin: None,
        }
    }

    #[test]
    fn test_pack_parses() {
        assert_eq!(be_test_pack().country, "BE");
    }

    #[test]
    fn test_sales_standard_rates_and_credit_note() {
        let lines = vec![
            sale("S", Some("21"), None, "100.00"),
            sale("S", Some("6"), None, "50.00"),
        ];
        let vat = vec![(lines[0].tax_id, d("21.00")), (lines[1].tax_id, d("3.00"))];
        assert_eq!(
            be_test_pack()
                .sale_grids(false, Region::Home, &lines, &vat)
                .unwrap(),
            grids(&[("01", "50.00"), ("03", "100.00"), ("54", "24.00")])
        );
        assert_eq!(
            be_test_pack()
                .sale_grids(true, Region::Home, &lines, &vat)
                .unwrap(),
            grids(&[("49", "150.00"), ("64", "24.00")])
        );
    }

    #[test]
    fn test_sales_exempt_and_intra_community() {
        let zero = |c: &str, s| sale(c, Some("0"), s, "10.00");
        let cases = [
            (zero("Z", None), Region::Home, "00", "49"),
            (zero("E", None), Region::Home, "00", "49"),
            (
                zero("E", Some(Supply::ExemptOther)),
                Region::Home,
                "47",
                "49",
            ),
            (zero("K", Some(Supply::Goods)), Region::Eu, "46L", "48L"),
            (zero("K", None), Region::Eu, "46L", "48L"),
            (
                zero("K", Some(Supply::Triangular)),
                Region::Eu,
                "46T",
                "48T",
            ),
            (zero("AE", Some(Supply::Services)), Region::Eu, "44", "48S"),
            (zero("AE", None), Region::Eu, "44", "48S"),
            (zero("AE", Some(Supply::Goods)), Region::Eu, "46L", "48L"),
            (zero("AE", None), Region::Home, "45", "49"),
            (zero("AE", None), Region::NonEu, "47", "49"),
            (zero("G", None), Region::NonEu, "47", "49"),
        ];
        for (line, region, base, credit) in cases {
            let lines = vec![line];
            assert_eq!(
                be_test_pack()
                    .sale_grids(false, region, &lines, &[])
                    .unwrap(),
                grids(&[(base, "10.00")]),
                "{} {:?}",
                lines[0].category,
                region
            );
            assert_eq!(
                be_test_pack()
                    .sale_grids(true, region, &lines, &[])
                    .unwrap(),
                grids(&[(credit, "10.00")])
            );
        }
        let outside = vec![sale("O", None, None, "10.00")];
        assert_eq!(
            be_test_pack()
                .sale_grids(false, Region::Home, &outside, &[])
                .unwrap(),
            Grids::new()
        );
    }

    #[test]
    fn test_unknown_rate_is_refused() {
        let lines = vec![sale("S", Some("7"), None, "10.00")];
        assert_eq!(
            be_test_pack().sale_grids(false, Region::Home, &lines, &[]),
            Err(Unmapped {
                category: "S".into(),
                rate: Some(d("7"))
            })
        );
    }

    fn purchase(
        credit_note: bool,
        reverse_charge: bool,
        region: Region,
        lines: Vec<PurchaseLineFacts>,
        costs: &[(&str, &str)],
        vat: &str,
        deductible: &str,
    ) -> Grids {
        be_test_pack().purchase_grids(&PurchaseFacts {
            credit_note,
            reverse_charge,
            region,
            costs: costs.iter().map(|(a, v)| (a.to_string(), d(v))).collect(),
            lines,
            total_vat: d(vat),
            total_deductible_vat: d(deductible),
        })
    }

    fn pline(category: &str, account: &str, net: &str) -> PurchaseLineFacts {
        PurchaseLineFacts {
            category: category.into(),
            supply: None,
            account_code: account.into(),
            net: d(net),
        }
    }

    #[test]
    fn test_domestic_purchases_by_account_class() {
        let g = purchase(
            false,
            false,
            Region::Home,
            vec![],
            &[
                ("604000", "100.00"),
                ("612000", "50.00"),
                ("230000", "1000.00"),
            ],
            "241.50",
            "241.50",
        );
        assert_eq!(
            g,
            grids(&[
                ("59", "241.50"),
                ("81", "100.00"),
                ("82", "50.00"),
                ("83", "1000.00")
            ])
        );
    }

    #[test]
    fn test_non_deductible_vat_counts_in_the_base_grid() {
        // Car costs: 100 net, 21 VAT of which 50 % deductible; the other
        // 10.50 is cost and is reported in 82 with the net.
        let g = purchase(
            false,
            false,
            Region::Home,
            vec![],
            &[("6130", "110.50")],
            "21.00",
            "10.50",
        );
        assert_eq!(g, grids(&[("59", "10.50"), ("82", "110.50")]));
    }

    #[test]
    fn test_domestic_purchase_credit_note() {
        let g = purchase(
            true,
            false,
            Region::Home,
            vec![],
            &[("604", "100.00")],
            "21.00",
            "21.00",
        );
        assert_eq!(g, grids(&[("63", "21.00"), ("85", "100.00")]));
    }

    #[test]
    fn test_reverse_charge_eu_goods_and_services() {
        let lines = vec![pline("S", "604", "100.00"), pline("S", "6120", "50.00")];
        let g = purchase(
            false,
            true,
            Region::Eu,
            lines.clone(),
            &[("604", "100.00"), ("6120", "50.00")],
            "31.50",
            "31.50",
        );
        assert_eq!(
            g,
            grids(&[
                ("55", "31.50"),
                ("59", "31.50"),
                ("81", "100.00"),
                ("82", "50.00"),
                ("86", "100.00"),
                ("88", "50.00")
            ])
        );
        let credit = purchase(
            true,
            true,
            Region::Eu,
            lines,
            &[("604", "100.00"), ("6120", "50.00")],
            "31.50",
            "31.50",
        );
        assert_eq!(
            credit,
            grids(&[("63", "31.50"), ("64", "31.50"), ("84", "150.00")])
        );
    }

    #[test]
    fn test_reverse_charge_outside_the_eu_and_supply_kind_of_tax() {
        let g = purchase(
            false,
            true,
            Region::NonEu,
            vec![pline("S", "6130", "200.00")],
            &[("6130", "200.00")],
            "42.00",
            "42.00",
        );
        assert_eq!(
            g,
            grids(&[
                ("56", "42.00"),
                ("59", "42.00"),
                ("82", "200.00"),
                ("87", "200.00")
            ])
        );
        let mut goods = pline("AE", "6130", "10.00");
        goods.supply = Some(Supply::Goods);
        let g = purchase(
            false,
            true,
            Region::Eu,
            vec![goods],
            &[("6130", "10.00")],
            "0",
            "0",
        );
        assert_eq!(g, grids(&[("82", "10.00"), ("86", "10.00")]));
        let credit = purchase(
            true,
            true,
            Region::NonEu,
            vec![pline("S", "6130", "200.00")],
            &[("6130", "200.00")],
            "42.00",
            "42.00",
        );
        assert_eq!(
            credit,
            grids(&[("63", "42.00"), ("64", "42.00"), ("85", "200.00")])
        );
    }

    #[test]
    fn test_totals_and_balance() {
        let computed = grids(&[
            ("03", "1000.00"),
            ("54", "210.00"),
            ("59", "50.00"),
            ("46L", "5.00"),
            ("46T", "5.00"),
        ]);
        let manual = grids(&[("61", "10.00"), ("62", "0"), ("12", "1.00")]);
        let t = be_test_pack().totals(&computed, &manual);
        assert_eq!(t.due, d("220.00"));
        assert_eq!(t.deductible, d("50.00"));
        assert_eq!(t.grids.get("71"), Some(&d("170.00")));
        assert_eq!(t.grids.get("72"), None);
        assert_eq!(t.grids.get("46"), Some(&d("10.00")));
        assert_eq!(t.grids.get("12"), None);
        let t = be_test_pack().totals(&grids(&[("59", "30.00")]), &Grids::new());
        assert_eq!(t.grids.get("72"), Some(&d("30.00")));
        // Nothing at all: grid 71 is 0.00 (a "nihil" return).
        let t = be_test_pack().totals(&Grids::new(), &Grids::new());
        assert_eq!(t.grids.get("71"), Some(&d("0.00")));
    }

    /// A pack where a credit note lowers the grids of the invoice, as in the
    /// Dutch return (turnover and VAT of a rubriek apart, e.g. 1a and 1aB);
    /// a cost grid for one prefix only, so other costs are not reported.
    fn negative_pack() -> Pack {
        let mut pack: serde_json::Value = be_test_pack_json();
        pack["credit_notes"] = "negative".into();
        pack["sales"] = serde_json::json!([
            { "category": "S", "rate": "21", "base": "1a", "vat": "1aB" },
            { "category": "AE", "region": "HOME", "base": "2a" }
        ]);
        pack["purchases"] = serde_json::json!({
            "cost_grids": [{ "account_prefix": "70", "grid": "X1" }],
            "deductible_vat": "5b",
            "goods_account_prefixes": ["70"],
            "reverse_charge": [{ "region": "EU", "base": "4b", "vat": "4bB" }]
        });
        let form = &mut pack["form"];
        form["listing_suffix"] = false.into();
        form["due"] = serde_json::json!(["1aB", "4bB"]);
        form["deductible"] = serde_json::json!(["5b"]);
        form["balance_due"] = "9a".into();
        form["balance_recoverable"] = "9b".into();
        form["form_grids"] = serde_json::json!({ "X1": "4x" });
        // The Belgian margin scheme has credit-note grids of its own.
        pack.as_object_mut().unwrap().remove("margin");
        Pack::parse(&pack.to_string()).expect("a negative pack")
    }

    #[test]
    fn test_negative_pack_totals_keep_the_columns_apart() {
        let pack = negative_pack();
        let computed = grids(&[
            ("1a", "100.00"),
            ("1aB", "21.00"),
            ("4b", "-50.00"),
            ("4bB", "-10.50"),
            ("5b", "-10.50"),
            ("X1", "-50.00"),
        ]);
        let totals = pack.totals(&computed, &BTreeMap::new());
        assert_eq!(
            totals.grids,
            grids(&[
                ("1a", "100.00"),
                ("1aB", "21.00"),
                ("4b", "-50.00"),
                ("4bB", "-10.50"),
                ("4x", "-50.00"),
                ("5b", "-10.50"),
                ("9a", "21.00"),
            ])
        );
        assert_eq!(totals.due, d("10.50"));
        assert_eq!(totals.deductible, d("-10.50"));
    }

    #[test]
    fn test_form_grid_per_pack() {
        let be = be_test_pack();
        for (code, grid) in [("46L", "46"), ("48S", "48"), ("03", "03"), ("54", "54")] {
            assert_eq!(be.form_grid(code), grid);
        }
        let nl = negative_pack();
        for (code, grid) in [("1a", "1a"), ("1aB", "1aB"), ("X1", "4x"), ("46L", "46L")] {
            assert_eq!(nl.form_grid(code), grid);
        }
    }

    #[test]
    fn test_validate_credit_fields_follow_the_mode() {
        assert_eq!(be_test_pack().validate(), Ok(()));
        let mut be = be_test_pack_json();
        be["purchases"]
            .as_object_mut()
            .unwrap()
            .remove("credit_deductible_vat");
        let error = Pack::parse(&be.to_string()).unwrap_err();
        assert!(error.0.contains("credit_deductible_vat"), "{error}");
        let mut be = be_test_pack_json();
        be["purchases"]["reverse_charge"][0]
            .as_object_mut()
            .unwrap()
            .remove("credit_vat");
        assert!(Pack::parse(&be.to_string()).is_err());

        let mut nl = be_test_pack_json();
        nl["credit_notes"] = "negative".into();
        let error = Pack::parse(&nl.to_string()).unwrap_err();
        assert!(error.0.contains("not used with negative"), "{error}");
        let mut pack = negative_pack();
        pack.sales[0].credit_vat = Some("1aB".into());
        assert!(pack.validate().is_err());
    }

    /// Grid 91 (the December advance) is abolished (issue #6): not a grid of
    /// the returns from the fourth quarter of 2021; an older return keeps
    /// it, so a stored amount stays visible.
    #[test]
    fn grid_91_only_in_returns_before_its_abolition() {
        let day = |y, m| NaiveDate::from_ymd_opt(y, m, 1).unwrap();
        let manual = grids(&[("61", "10.00"), ("91", "99.00")]);
        for (start, kept) in [
            (day(2020, 12), true),
            (day(2021, 7), true),
            (day(2021, 10), false),
            (day(2021, 12), false),
            (day(2025, 10), false),
            (day(2025, 12), false),
            (day(2026, 10), false),
            (day(2026, 12), false),
        ] {
            let pack = crate::countries::be::vat_return_pack(start).unwrap();
            assert_eq!(
                pack.form.manual.contains(&"91".to_string()),
                kept,
                "{start}"
            );
            let totals = pack.totals(&Grids::new(), &manual);
            assert_eq!(totals.grids.contains_key("91"), kept, "{start}");
            assert_eq!(totals.grids.get("61"), Some(&d("10.00")), "{start}");
            // Never in the XML (not in the XSD of 2023).
            assert!(!pack.form.xml_grids.contains(&"91".to_string()), "{start}");
        }
    }

    /// Issue #7: the fields typed in come from the pack version of the
    /// period: 61 and 62 editable everywhere, 91 only in returns before its
    /// abolition and there read-only; labels in the four languages.
    #[test]
    fn manual_fields_follow_the_period() {
        let older =
            crate::countries::be::vat_return_pack(NaiveDate::from_ymd_opt(2021, 7, 1).unwrap())
                .unwrap()
                .form
                .manual_definition();
        let current = be_test_pack().form.manual_definition();
        let codes = |fields: &[ManualField]| -> Vec<(String, bool)> {
            fields
                .iter()
                .map(|f| (f.code.clone(), f.editable))
                .collect()
        };
        assert_eq!(
            codes(&current),
            vec![("61".into(), true), ("62".into(), true)]
        );
        assert_eq!(
            codes(&older),
            vec![
                ("61".into(), true),
                ("62".into(), true),
                ("91".into(), false)
            ]
        );
        for field in current.iter().chain(&older) {
            assert!(!field.signed, "{}", field.code);
            for lang in ["nl", "fr", "en", "hu"] {
                assert!(
                    field.label.get(lang).is_some_and(|l| !l.is_empty()),
                    "{} {lang}",
                    field.code
                );
            }
        }
    }

    /// A grid of `manual` without a rule gets the defaults; a rule for a
    /// grid that is not typed in is refused.
    #[test]
    fn manual_field_rules_are_checked() {
        let mut json = be_test_pack_json();
        json["form"]["manual_fields"] = serde_json::json!([{ "code": "62", "signed": true }]);
        let pack = Pack::parse(&json.to_string()).unwrap();
        let fields = pack.form.manual_definition();
        assert_eq!(fields[0].code, "61");
        assert!(fields[0].editable && !fields[0].signed && fields[0].label.is_empty());
        assert!(fields[1].editable && fields[1].signed);
        json["form"]["manual_fields"] = serde_json::json!([{ "code": "54" }]);
        assert!(Pack::parse(&json.to_string()).is_err());
        json["form"]["manual_fields"] = serde_json::json!([{ "code": "61", "colour": "red" }]);
        assert!(Pack::parse(&json.to_string()).is_err());
    }

    fn be_test_pack_json() -> serde_json::Value {
        let file =
            crate::countries::be::vat_return_grids(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        serde_json::from_str(file).expect("BE pack JSON")
    }

    #[test]
    fn test_be_credit_notes_use_own_grids() {
        assert_eq!(be_test_pack().credit_notes, CreditNotes::OwnGrids);
    }

    #[test]
    fn test_negative_credit_notes_lower_the_invoice_grids() {
        let pack = negative_pack();
        let lines = vec![
            sale("S", Some("21"), None, "100.00"),
            sale("AE", None, None, "40.00"),
        ];
        let vat = vec![(lines[0].tax_id, d("21.00"))];
        assert_eq!(
            pack.sale_grids(false, Region::Home, &lines, &vat).unwrap(),
            grids(&[("1a", "100.00"), ("1aB", "21.00"), ("2a", "40.00")])
        );
        assert_eq!(
            pack.sale_grids(true, Region::Home, &lines, &vat).unwrap(),
            grids(&[("1a", "-100.00"), ("1aB", "-21.00"), ("2a", "-40.00")])
        );
        let facts = |credit_note| PurchaseFacts {
            credit_note,
            reverse_charge: true,
            region: Region::Eu,
            costs: vec![("7000".into(), d("100.00")), ("4000".into(), d("5.00"))],
            lines: vec![pline("S", "7000", "100.00")],
            total_vat: d("21.00"),
            total_deductible_vat: d("21.00"),
        };
        assert_eq!(
            pack.purchase_grids(&facts(false)),
            grids(&[
                ("4b", "100.00"),
                ("4bB", "21.00"),
                ("5b", "21.00"),
                ("X1", "100.00")
            ])
        );
        assert_eq!(
            pack.purchase_grids(&facts(true)),
            grids(&[
                ("4b", "-100.00"),
                ("4bB", "-21.00"),
                ("5b", "-21.00"),
                ("X1", "-100.00")
            ])
        );
    }

    #[test]
    fn test_party_country_and_region() {
        assert_eq!(
            party_country(Some("be 0123.456.789"), None).as_deref(),
            Some("BE")
        );
        assert_eq!(
            party_country(Some("0123456789"), Some("nl")).as_deref(),
            Some("NL")
        );
        assert_eq!(party_country(None, Some("GR")).as_deref(), Some("EL"));
        assert_eq!(party_country(None, None), None);
        let on = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        assert_eq!(region("BE", Some("BE"), on), Region::Home);
        assert_eq!(region("BE", Some("FR"), on), Region::Eu);
        assert_eq!(region("BE", Some("US"), on), Region::NonEu);
        assert_eq!(region("BE", None, on), Region::Home);
        // EU VAT rules applied to the United Kingdom until 31 December 2020.
        let before = NaiveDate::from_ymd_opt(2019, 6, 1).unwrap();
        assert_eq!(region("BE", Some("GB"), on), Region::NonEu);
        assert_eq!(region("BE", Some("GB"), before), Region::Eu);
    }

    // ------------------------------------------------ special VAT regimes
    // Sources: FPS Finance, "Toelichting bij het invullen van de periodieke
    // btw-aangiften" (form 625, 2019), and the page on the licence ET 14.000
    // (https://finance.belgium.be/en/enterprises/certificates/authorisation-et14000).

    /// Form 625 Kader II D, grid 45: "de werken in onroerende staat ...
    /// artikel 20 KB nr. 1" sold to a Belgian taxable person, VAT due by
    /// the co-contractor; credit note 49 (Kader II G).
    #[test]
    fn test_co_contractor_sale_art_20_kb1_grid_45() {
        for supply in [None, Some(Supply::ImmovableWorks), Some(Supply::Services)] {
            let lines = vec![sale("AE", Some("0"), supply, "1000.00")];
            let pack = be_test_pack();
            assert_eq!(
                pack.sale_grids(false, Region::Home, &lines, &[]).unwrap(),
                grids(&[("45", "1000.00")])
            );
            assert_eq!(
                pack.sale_grids(true, Region::Home, &lines, &[]).unwrap(),
                grids(&[("49", "1000.00")])
            );
        }
    }

    /// Form 625 Kader III D, grid 87 ("de werken in onroerende staat ...
    /// artikel 20 van het K.B. nr. 1"), VAT due in 56 (Kader IV A), deducted
    /// in 59 (Kader V A), the cost in 81-83 (Kader III A); a credit note in
    /// 85 (Kader III B) with the VAT due back in 64 and the deduction in 63.
    #[test]
    fn test_co_contractor_purchase_art_51_2_5_grids_87_56_59() {
        let mut line = pline("AE", "2210", "10000.00");
        line.supply = Some(Supply::ImmovableWorks);
        let g = purchase(
            false,
            true,
            Region::Home,
            vec![line.clone()],
            &[("2210", "10000.00")],
            "2100.00",
            "2100.00",
        );
        assert_eq!(
            g,
            grids(&[
                ("56", "2100.00"),
                ("59", "2100.00"),
                ("83", "10000.00"),
                ("87", "10000.00")
            ])
        );
        // An ordinary rate with the flag gives the same (the supply kind
        // only chooses the mention).
        let plain = purchase(
            false,
            true,
            Region::Home,
            vec![pline("S", "2210", "10000.00")],
            &[("2210", "10000.00")],
            "2100.00",
            "2100.00",
        );
        assert_eq!(plain, g);
        line.net = d("1000.00");
        let credit = purchase(
            true,
            true,
            Region::Home,
            vec![line],
            &[("2210", "1000.00")],
            "210.00",
            "210.00",
        );
        assert_eq!(
            credit,
            grids(&[("63", "210.00"), ("64", "210.00"), ("85", "1000.00")])
        );
    }

    /// Import paid to customs: only the deductible VAT, grid 59 (Kader V A);
    /// the goods are in 81-83 from the supplier's invoice.
    #[test]
    fn test_import_paid_to_customs_grid_59() {
        let facts = ImportFacts {
            deferred: false,
            vat_base: d("1210.00"),
            vat: d("254.10"),
            deductible_vat: d("254.10"),
        };
        assert_eq!(
            be_test_pack().import_grids(&facts).unwrap(),
            grids(&[("59", "254.10")])
        );
    }

    /// Import with reverse charge (licence ET 14.000, art. 5 §3 KB nr. 7):
    /// base in 87 (Kader III D: "de invoer van goederen afkomstig van niet
    /// lidstaten ... met verlegging van de heffing"), VAT in 57 (Kader IV B),
    /// deductible in 59; FPS Finance ET 14.000: "You enter the VAT due on
    /// imports in the grid 57", "the tax base in the grids 81/82/83 ... and
    /// 87", "the deductible VAT in the grid 59".
    #[test]
    fn test_import_deferred_et_14000_grids_87_57_59() {
        let facts = ImportFacts {
            deferred: true,
            vat_base: d("1210.00"),
            vat: d("254.10"),
            deductible_vat: d("254.10"),
        };
        assert_eq!(
            be_test_pack().import_grids(&facts).unwrap(),
            grids(&[("57", "254.10"), ("59", "254.10"), ("87", "1210.00")])
        );
        let totals = be_test_pack().totals(
            &be_test_pack().import_grids(&facts).unwrap(),
            &BTreeMap::new(),
        );
        assert_eq!(totals.due, d("254.10"));
        assert_eq!(totals.deductible, d("254.10"));
        assert_eq!(totals.grids.get("71"), Some(&d("0.00")));
    }

    /// Margin scheme (art. 58 §4 WBTW): grid 00 "het bedrag van de verkochte
    /// goederen gewaardeerd tegen aanschaffingsprijs" (Kader II A), the
    /// margin without VAT in 03 and the VAT in 54 (Kader II B, IV A); the
    /// invoice itself shows no VAT.
    #[test]
    fn test_margin_scheme_art_58_4_grids_00_03_54() {
        let mut line = sale("E", None, Some(Supply::Margin), "1500.00");
        line.margin_cost = Some(d("1000.00"));
        let lines = vec![line.clone()];
        let vat = vec![(line.tax_id, d("0.00"))];
        let pack = be_test_pack();
        assert_eq!(
            pack.sale_grids(false, Region::Home, &lines, &vat).unwrap(),
            grids(&[("00", "1000.00"), ("03", "413.22"), ("54", "86.78")])
        );
        // Credit note: 49 and 64 (Kader II G, V C); grid 00 has no
        // credit-note grid and is reduced.
        assert_eq!(
            pack.sale_grids(true, Region::Home, &lines, &vat).unwrap(),
            grids(&[("00", "-1000.00"), ("49", "413.22"), ("64", "86.78")])
        );
        // A price reduction of 100 on that sale (stored at finalization):
        // 100 × 21/121 = 17.36 back, 00 reduced by 1000 × 100/1500.
        let mut reduction = line.clone();
        reduction.net = d("100.00");
        reduction.margin = Some(MarginPosted {
            base: d("82.64"),
            vat: d("17.36"),
            purchase: d("66.67"),
        });
        assert_eq!(
            pack.sale_grids(true, Region::Home, &[reduction], &vat)
                .unwrap(),
            grids(&[("00", "-66.67"), ("49", "82.64"), ("64", "17.36")])
        );
        // Sold at a loss: only the purchase price in 00.
        let mut loss = line;
        loss.net = d("900.00");
        assert_eq!(
            pack.sale_grids(false, Region::Home, &[loss], &[]).unwrap(),
            grids(&[("00", "1000.00")])
        );
    }

    /// Art. 39 WBTW: second-hand goods sold under the margin scheme to a
    /// customer outside the EU are exported, exempt, in grid 47 (credit
    /// note 49); no VAT on the margin and nothing in 00. To another EU
    /// country the margin scheme stays taxed in Belgium (no intra-Community
    /// exemption, art. 39bis does not apply): grids 00/03/54 as at home.
    #[test]
    fn test_margin_scheme_export_art_39_grid_47() {
        let mut line = sale("E", None, Some(Supply::Margin), "1500.00");
        line.margin_cost = Some(d("1000.00"));
        let pack = be_test_pack();
        assert!(pack.margin_export(Region::NonEu));
        assert_eq!(
            pack.sale_grids(false, Region::NonEu, std::slice::from_ref(&line), &[])
                .unwrap(),
            grids(&[("47", "1500.00")])
        );
        assert_eq!(
            pack.sale_grids(true, Region::NonEu, std::slice::from_ref(&line), &[])
                .unwrap(),
            grids(&[("49", "1500.00")])
        );
        assert!(!pack.margin_export(Region::Eu));
        assert_eq!(
            pack.sale_grids(false, Region::Eu, &[line], &[]).unwrap(),
            grids(&[("00", "1000.00"), ("03", "413.22"), ("54", "86.78")])
        );
    }

    /// A margin line in a pack without a margin scheme cannot be posted.
    #[test]
    fn test_margin_without_rule_is_unmapped() {
        let mut pack = be_test_pack().clone();
        pack.margin = None;
        let mut line = sale("E", None, Some(Supply::Margin), "10.00");
        line.margin_cost = Some(d("5.00"));
        assert!(pack.sale_grids(false, Region::Home, &[line], &[]).is_err());
        pack.imports = None;
        let facts = ImportFacts {
            deferred: true,
            vat_base: d("1.00"),
            vat: d("0.21"),
            deductible_vat: d("0.21"),
        };
        assert!(pack.import_grids(&facts).is_none());
        let paid = ImportFacts {
            deferred: false,
            ..facts
        };
        assert_eq!(pack.import_grids(&paid).unwrap(), grids(&[("59", "0.21")]));
    }
}
