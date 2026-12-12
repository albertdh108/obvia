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
}

impl Supply {
    pub fn parse(text: &str) -> Option<Supply> {
        match text {
            "goods" => Some(Supply::Goods),
            "services" => Some(Supply::Services),
            "triangular" => Some(Supply::Triangular),
            "exempt_other" => Some(Supply::ExemptOther),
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
}

#[derive(Clone, Debug, Deserialize)]
pub struct Pack {
    pub country: String,
    #[serde(default)]
    pub credit_notes: CreditNotes,
    pub sales: Vec<SaleRule>,
    pub purchases: PurchaseRules,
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

/// The form grid of a stored grid code: `46L` counts in grid 46.
pub fn form_grid(code: &str) -> &str {
    code.get(..2).unwrap_or(code)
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

impl Pack {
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
            let rule = self.sale_rule(line, region).ok_or_else(|| unmapped(line))?;
            if let Some(grid) = direction.pick(rule.base.as_deref(), rule.credit_base.as_deref()) {
                add(&mut grids, grid, &direction.signed(&line.net));
            }
        }
        for (tax_id, amount) in vat {
            if amount.is_zero() {
                continue;
            }
            let Some(line) = lines.iter().find(|l| l.tax_id == *tax_id) else {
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
        if let Some(supply) = line.supply.filter(|s| *s != Supply::ExemptOther) {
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
                .entry(form_grid(code).to_string())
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
        let manual = grids(&[
            ("61", "10.00"),
            ("62", "0"),
            ("91", "99.00"),
            ("12", "1.00"),
        ]);
        let t = be_test_pack().totals(&computed, &manual);
        assert_eq!(t.due, d("220.00"));
        assert_eq!(t.deductible, d("50.00"));
        assert_eq!(t.grids.get("71"), Some(&d("170.00")));
        assert_eq!(t.grids.get("72"), None);
        assert_eq!(t.grids.get("46"), Some(&d("10.00")));
        assert_eq!(t.grids.get("91"), Some(&d("99.00")));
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
        serde_json::from_value(pack).expect("a negative pack")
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
}
