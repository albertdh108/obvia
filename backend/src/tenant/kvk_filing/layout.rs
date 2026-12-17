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

//! The balance sheet for the KvK filing of a micro or small Dutch company,
//! from the books, by the layout in `countries/nl/balance_sheet_nl.json`,
//! and the size class by BW Boek 2 art. 395a, 396 and 398 with the
//! amounts of `countries/nl/size_classes.json`. Pure: no database.

use bigdecimal::{BigDecimal, Zero};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A text in the four languages of Obvia.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Labels {
    pub nl: String,
    pub en: String,
    pub fr: String,
    pub hu: String,
}

impl Labels {
    pub fn get(&self, lang: crate::common::i18n::Lang) -> &str {
        use crate::common::i18n::Lang;
        match lang {
            Lang::Nl => &self.nl,
            Lang::En => &self.en,
            Lang::Fr => &self.fr,
            Lang::Hu => &self.hu,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Accounts by their RGS code.
    #[default]
    Item,
    /// The sum of other lines (`-` before an id subtracts it).
    Total,
    /// A title without an amount.
    Heading,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LineDef {
    pub id: String,
    pub label: Labels,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub level: u8,
    /// RGS prefixes of the accounts on this line.
    #[serde(default)]
    pub rgs: Vec<String>,
    /// A liability or equity line: credit balances are positive.
    #[serde(default)]
    pub credit: bool,
    /// The result of the year (the result accounts) goes on this line.
    #[serde(default)]
    pub result: bool,
    #[serde(default)]
    pub sum: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub left: Vec<String>,
    pub right: Vec<String>,
}

/// Accounts that change sides by their balance (RJ 115/BW2 art. 364 and
/// 375: an asset with a credit balance is a debt and the other way): each
/// account apart, or the `net` balance of the group (the VAT accounts
/// together). A debit balance goes to `debit_to`, a credit balance to
/// `credit_to`; without one, the account stays on its own line. Each year
/// apart.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reclassify {
    pub rgs: Vec<String>,
    #[serde(default)]
    pub net: bool,
    #[serde(default)]
    pub debit_to: Option<String>,
    #[serde(default)]
    pub credit_to: Option<String>,
    pub note: String,
}

impl Reclassify {
    fn matches(&self, rgs: Option<&str>) -> bool {
        rgs.is_some_and(|rgs| self.rgs.iter().any(|p| rgs.starts_with(p.as_str())))
    }

    /// The line of a balance (debit positive), when it moves.
    fn target(&self, amount: &BigDecimal) -> Option<&str> {
        if amount > &BigDecimal::zero() {
            self.debit_to.as_deref()
        } else if amount < &BigDecimal::zero() {
            self.credit_to.as_deref()
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub law: String,
    pub lines: Vec<LineDef>,
    #[serde(default)]
    pub reclassify: Vec<Reclassify>,
    /// The lines whose sum is the value of the assets (art. 395a lid 1 a).
    pub assets: Vec<String>,
    /// The balance sheet balances when both sides are equal.
    pub check: Check,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub note: String,
    pub turnover_rgs: Vec<String>,
    pub result_rgs: Vec<String>,
    pub models: BTreeMap<String, Model>,
}

impl Layout {
    pub fn parse(text: &str) -> Result<Self, String> {
        let layout: Layout = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for (name, model) in &layout.models {
            let mut seen: Vec<&str> = Vec::new();
            for line in &model.lines {
                for id in &line.sum {
                    let id = id.trim_start_matches('-');
                    if !seen.contains(&id) {
                        return Err(format!("{name}: {} sums {id}, not above it", line.id));
                    }
                }
                if seen.contains(&line.id.as_str()) {
                    return Err(format!("{name}: line {} twice", line.id));
                }
                seen.push(&line.id);
            }
            for id in model
                .assets
                .iter()
                .chain(&model.check.left)
                .chain(&model.check.right)
            {
                if !seen.contains(&id.as_str()) {
                    return Err(format!("{name}: unknown line {id}"));
                }
            }
            for rule in &model.reclassify {
                for id in rule.debit_to.iter().chain(&rule.credit_to) {
                    let item = model
                        .lines
                        .iter()
                        .any(|l| l.id == *id && l.kind == Kind::Item);
                    if !item {
                        return Err(format!("{name}: reclassify to {id}, not an item line"));
                    }
                }
                if rule.net && (rule.debit_to.is_none() || rule.credit_to.is_none()) {
                    return Err(format!("{name}: a net group needs both sides"));
                }
            }
            if model.lines.iter().filter(|l| l.result).count() != 1 {
                return Err(format!("{name}: one line takes the result"));
            }
        }
        Ok(layout)
    }

    pub fn is_result(&self, rgs: Option<&str>, code: &str) -> bool {
        match rgs.filter(|r| !r.is_empty()) {
            Some(rgs) => self.result_rgs.iter().any(|p| rgs.starts_with(p.as_str())),
            // Without an RGS code: the Dutch classes 4 to 9.
            None => matches!(code.chars().next(), Some('4'..='9')),
        }
    }

    pub fn is_turnover(&self, rgs: Option<&str>) -> bool {
        rgs.is_some_and(|rgs| {
            self.turnover_rgs
                .iter()
                .any(|p| rgs.starts_with(p.as_str()))
        })
    }
}

/// An account with its balances, debit positive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountBalance {
    pub code: String,
    pub name: String,
    pub rgs: Option<String>,
    /// At the end of the fiscal year.
    pub current: BigDecimal,
    /// At the end of the previous fiscal year (the start of this one).
    pub previous: BigDecimal,
}

/// A balance account that is on no line of the model.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Unmapped {
    pub code: String,
    pub name: String,
    pub amount: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Computed {
    /// Per line id: this year, the previous year.
    pub amounts: BTreeMap<String, (BigDecimal, BigDecimal)>,
    pub unmapped: Vec<Unmapped>,
    /// Left minus right of the check, this year and the previous year.
    pub difference: (BigDecimal, BigDecimal),
    pub assets: (BigDecimal, BigDecimal),
}

/// An amount with two decimals ("0.00" for zero).
pub fn money(amount: &BigDecimal) -> String {
    if amount.is_zero() {
        "0.00".to_string()
    } else {
        amount
            .with_scale_round(2, bigdecimal::RoundingMode::HalfUp)
            .to_string()
    }
}

/// The line of an account: the item line with the longest matching prefix.
fn line_of<'a>(model: &'a Model, rgs: &str) -> Option<&'a LineDef> {
    model
        .lines
        .iter()
        .filter(|l| l.kind == Kind::Item)
        .filter_map(|l| {
            l.rgs
                .iter()
                .filter(|p| rgs.starts_with(p.as_str()))
                .map(|p| p.len())
                .max()
                .map(|len| (len, l))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, l)| l)
}

pub fn compute(layout: &Layout, model: &Model, accounts: &[AccountBalance]) -> Computed {
    let zero = || (BigDecimal::zero(), BigDecimal::zero());
    let mut amounts: BTreeMap<String, (BigDecimal, BigDecimal)> = BTreeMap::new();
    let mut result = zero();
    let mut unmapped = Vec::new();
    // A balance (debit positive) on a line, in the column of the year.
    let mut add = |id: &str, previous: bool, amount: &BigDecimal| {
        let credit = model.lines.iter().any(|l| l.id == id && l.credit);
        let signed = if credit { -amount } else { amount.clone() };
        let entry = amounts.entry(id.to_string()).or_insert_with(zero);
        if previous {
            entry.1 += signed;
        } else {
            entry.0 += signed;
        }
    };
    // The net groups first: their accounts are summed, then placed.
    let mut groups: Vec<(BigDecimal, BigDecimal)> =
        model.reclassify.iter().map(|_| zero()).collect();
    for account in accounts {
        if layout.is_result(account.rgs.as_deref(), &account.code) {
            result.0 -= &account.current;
            result.1 -= &account.previous;
            continue;
        }
        let rgs = account.rgs.as_deref();
        let rule = model.reclassify.iter().position(|r| r.matches(rgs));
        if let Some(index) = rule.filter(|i| model.reclassify[*i].net) {
            groups[index].0 += &account.current;
            groups[index].1 += &account.previous;
            continue;
        }
        match rgs.and_then(|rgs| line_of(model, rgs)) {
            Some(line) => {
                for (previous, amount) in [(false, &account.current), (true, &account.previous)] {
                    let moved = rule.and_then(|i| model.reclassify[i].target(amount));
                    add(moved.unwrap_or(&line.id), previous, amount);
                }
            }
            None if !account.current.is_zero() || !account.previous.is_zero() => {
                unmapped.push(Unmapped {
                    code: account.code.clone(),
                    name: account.name.clone(),
                    amount: money(&account.current),
                })
            }
            None => {}
        }
    }
    for (rule, (current, previous)) in model.reclassify.iter().zip(&groups) {
        for (in_previous, amount) in [(false, current), (true, previous)] {
            if let Some(id) = rule.target(amount) {
                add(id, in_previous, amount);
            }
        }
    }
    for line in &model.lines {
        match line.kind {
            Kind::Item if line.result => {
                let entry = amounts.entry(line.id.clone()).or_insert_with(zero);
                entry.0 += &result.0;
                entry.1 += &result.1;
            }
            Kind::Total => {
                let mut total = zero();
                for id in &line.sum {
                    let (negative, id) = match id.strip_prefix('-') {
                        Some(id) => (true, id),
                        None => (false, id.as_str()),
                    };
                    let (current, previous) = amounts.get(id).cloned().unwrap_or_else(zero);
                    if negative {
                        total.0 -= current;
                        total.1 -= previous;
                    } else {
                        total.0 += current;
                        total.1 += previous;
                    }
                }
                amounts.insert(line.id.clone(), total);
            }
            _ => {}
        }
    }
    let sum = |ids: &[String]| {
        ids.iter().fold(zero(), |(c, p), id| {
            let (current, previous) = amounts.get(id).cloned().unwrap_or_else(zero);
            (c + current, p + previous)
        })
    };
    let (left, right) = (sum(&model.check.left), sum(&model.check.right));
    let assets = sum(&model.assets);
    Computed {
        difference: (left.0 - right.0, left.1 - right.1),
        assets,
        amounts,
        unmapped,
    }
}

/// The limits of a size class.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Thresholds {
    #[schema(value_type = String)]
    pub assets: BigDecimal,
    #[schema(value_type = String)]
    pub turnover: BigDecimal,
    /// The average number of employees must be below this.
    pub employees_below: u32,
}

/// The figures of one balance date; `None` when not known.
#[derive(Clone, Debug, PartialEq)]
pub struct YearFigures {
    pub assets: BigDecimal,
    pub turnover: Option<BigDecimal>,
    pub employees: Option<u32>,
}

/// Two or three of the three conditions: `None` when that depends on a
/// figure that is not known.
pub fn meets(limits: &Thresholds, figures: &YearFigures) -> Option<bool> {
    let checks = [
        Some(figures.assets <= limits.assets),
        figures.turnover.as_ref().map(|t| t <= &limits.turnover),
        figures.employees.map(|e| e < limits.employees_below),
    ];
    let met = checks.iter().filter(|c| **c == Some(true)).count();
    let failed = checks.iter().filter(|c| **c == Some(false)).count();
    if met >= 2 {
        Some(true)
    } else if failed >= 2 {
        Some(false)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SizeClass {
    Micro,
    Small,
    /// Medium-sized or large: not covered by this screen.
    Larger,
}

/// The smallest class whose conditions the figures meet; `None` when a
/// missing figure decides.
pub fn class_of(
    micro: &Thresholds,
    small: &Thresholds,
    figures: &YearFigures,
) -> Option<SizeClass> {
    match meets(micro, figures)? {
        true => Some(SizeClass::Micro),
        false => match meets(small, figures)? {
            true => Some(SizeClass::Small),
            false => Some(SizeClass::Larger),
        },
    }
}

/// Why the class is what it is, and whether the user must confirm it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClassReason {
    /// The same class on this and the previous balance date.
    TwoYears,
    /// The first fiscal year: its balance date decides (art. 398 lid 1).
    FirstYear,
    /// The second fiscal year, its balance date of another class than the
    /// first: the first balance date still decides (art. 398 lid 1), the
    /// class changes only after two balance dates in a row.
    FirstBalanceDate,
    /// No figures of the previous year in Obvia: confirm.
    NoPreviousYear,
    /// The two balance dates differ: the class changes only after two
    /// balance dates in a row, so the previous year's class stays; confirm
    /// it (earlier years decide what that class was).
    ClassesDiffer,
    /// The average number of employees decides: enter it.
    EmployeesMissing,
}

impl ClassReason {
    pub fn confirmed(self) -> bool {
        matches!(
            self,
            ClassReason::TwoYears | ClassReason::FirstYear | ClassReason::FirstBalanceDate
        )
    }
}

/// The class of this year from this year's class and the previous year's
/// (`None` outside: no previous year in the books; `Some(None)`: not
/// decided by the figures known). `previous_first`: the previous year was
/// the company's first. A class changes only when two balance dates in a
/// row are of another class (BW2 art. 395a lid 1, 396 lid 1); until then
/// the previous class stays.
pub fn decide(
    current: Option<SizeClass>,
    previous: Option<Option<SizeClass>>,
    first_year: bool,
    previous_first: bool,
) -> (Option<SizeClass>, ClassReason) {
    if first_year {
        return match current {
            Some(current) => (Some(current), ClassReason::FirstYear),
            None => (None, ClassReason::EmployeesMissing),
        };
    }
    match (current, previous) {
        (Some(current), None) => (Some(current), ClassReason::NoPreviousYear),
        (Some(current), Some(Some(previous))) if previous == current => {
            (Some(current), ClassReason::TwoYears)
        }
        // One balance date of another class: the previous class stays,
        // the first balance date's in the second year.
        (_, Some(Some(previous))) if previous_first => {
            (Some(previous), ClassReason::FirstBalanceDate)
        }
        (Some(_), Some(Some(previous))) => (Some(previous), ClassReason::ClassesDiffer),
        (None, _) | (Some(_), Some(None)) => (None, ClassReason::EmployeesMissing),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::str::FromStr;

    pub fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    pub fn layout() -> Layout {
        Layout::parse(include_str!(
            "../../../../countries/nl/balance_sheet_nl.json"
        ))
        .unwrap()
    }

    fn account(code: &str, rgs: Option<&str>, current: &str, previous: &str) -> AccountBalance {
        AccountBalance {
            code: code.into(),
            name: format!("Account {code}"),
            rgs: rgs.map(str::to_string),
            current: d(current),
            previous: d(previous),
        }
    }

    pub fn books() -> Vec<AccountBalance> {
        vec![
            account("0100", Some("BMvaTerVvp"), "10000", "10000"),
            account("1010", Some("BLimBanRba"), "15000", "8000"),
            account("1300", Some("BVorDebHad"), "1210", "0"),
            account("0500", Some("BEivGokGea"), "-18000", "-18000"),
            account("0540", Some("BEivOvrOrs"), "0", "0"),
            account("0800", Some("BLasSakLvl"), "-5000", "0"),
            account("1500", Some("BSchBepBla"), "-210", "0"),
            account("8000", Some("WOmzNopOlh"), "-4000", "0"),
            account("4000", None, "1000", "0"),
        ]
    }

    fn amount(c: &Computed, id: &str) -> (String, String) {
        let (a, b) = c.amounts.get(id).cloned().unwrap_or_default();
        (money(&a), money(&b))
    }

    #[test]
    fn test_layout_parses_and_checks() {
        let layout = layout();
        assert_eq!(layout.models.keys().collect::<Vec<_>>(), ["micro", "small"]);
        let mut json: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../countries/nl/balance_sheet_nl.json"
        ))
        .unwrap();
        json["models"]["micro"]["lines"][2]["sum"][0] = "XX".into();
        assert!(Layout::parse(&json.to_string()).unwrap_err().contains("XX"));
        json["models"]["micro"]["lines"][2]["sum"][0] = "VA".into();
        json["models"]["micro"]["lines"][4]["result"] = true.into();
        assert!(Layout::parse(&json.to_string()).is_err());
    }

    #[test]
    fn test_small_model_c() {
        let layout = layout();
        let c = compute(&layout, &layout.models["small"], &books());
        assert_eq!(amount(&c, "A.II"), ("10000.00".into(), "10000.00".into()));
        assert_eq!(amount(&c, "B.V"), ("16210.00".into(), "8000.00".into()));
        assert_eq!(amount(&c, "C"), ("210.00".into(), "0.00".into()));
        assert_eq!(amount(&c, "D"), ("16000.00".into(), "8000.00".into()));
        assert_eq!(amount(&c, "E"), ("26000.00".into(), "18000.00".into()));
        assert_eq!(amount(&c, "F"), ("5000.00".into(), "0.00".into()));
        assert_eq!(amount(&c, "H.I"), ("18000.00".into(), "18000.00".into()));
        // The result: 4000 turnover less 1000 costs (an account without RGS
        // code in class 4).
        assert_eq!(amount(&c, "H.VI"), ("3000.00".into(), "0.00".into()));
        assert_eq!(amount(&c, "H.T"), ("21000.00".into(), "18000.00".into()));
        assert!(c.difference.0.is_zero() && c.difference.1.is_zero());
        assert_eq!(c.assets.0, d("26210"));
        assert!(c.unmapped.is_empty());
    }

    #[test]
    fn test_micro_and_unmapped() {
        let layout = layout();
        let mut books = books();
        books.push(account("2999", Some("BXyz"), "5", "0"));
        books.push(account("2998", None, "0", "0"));
        let c = compute(&layout, &layout.models["micro"], &books);
        assert_eq!(amount(&c, "TA"), ("26210.00".into(), "18000.00".into()));
        assert_eq!(amount(&c, "EV"), ("21000.00".into(), "18000.00".into()));
        assert_eq!(amount(&c, "S1"), ("210.00".into(), "0.00".into()));
        assert_eq!(amount(&c, "S"), ("5210.00".into(), "0.00".into()));
        assert_eq!(c.unmapped.len(), 1);
        assert_eq!(c.unmapped[0].code, "2999");
        // The 5 is on no line, so the check does not see it: the list of
        // unmapped accounts is what reports it.
        assert_eq!(c.difference.0, d("0"));
        assert_eq!(c.assets.0, d("26210"));
    }

    fn limits(assets: &str, turnover: &str, employees: u32) -> Thresholds {
        Thresholds {
            assets: d(assets),
            turnover: d(turnover),
            employees_below: employees,
        }
    }

    fn figures(assets: &str, turnover: Option<&str>, employees: Option<u32>) -> YearFigures {
        YearFigures {
            assets: d(assets),
            turnover: turnover.map(d),
            employees,
        }
    }

    #[test]
    fn test_size_classes() {
        let micro = limits("450000", "900000", 10);
        let small = limits("7500000", "15000000", 50);
        let class = |f| class_of(&micro, &small, &f);
        assert_eq!(
            class(figures("450000", Some("900000"), None)),
            Some(SizeClass::Micro)
        );
        assert_eq!(
            class(figures("450001", Some("100"), Some(9))),
            Some(SizeClass::Micro)
        );
        assert_eq!(
            class(figures("450001", Some("900001"), Some(9))),
            Some(SizeClass::Small)
        );
        assert_eq!(class(figures("500000", Some("100"), None)), None);
        assert_eq!(
            class(figures("8000000", Some("16000000"), Some(3))),
            Some(SizeClass::Larger)
        );
        assert_eq!(class(figures("8000000", None, Some(3))), None);
    }

    #[test]
    fn test_decide() {
        use SizeClass::*;
        assert_eq!(
            decide(Some(Micro), Some(Some(Micro)), false, false),
            (Some(Micro), ClassReason::TwoYears)
        );
        assert_eq!(
            decide(Some(Micro), None, true, false),
            (Some(Micro), ClassReason::FirstYear)
        );
        assert_eq!(
            decide(Some(Micro), None, false, false),
            (Some(Micro), ClassReason::NoPreviousYear)
        );
        // Another class on one balance date: the previous class stays.
        assert_eq!(
            decide(Some(Micro), Some(Some(Small)), false, false),
            (Some(Small), ClassReason::ClassesDiffer)
        );
        assert_eq!(
            decide(Some(Small), Some(Some(Micro)), false, false),
            (Some(Micro), ClassReason::ClassesDiffer)
        );
        // The second year: the first balance date still decides, also when
        // a figure of this year is missing.
        assert_eq!(
            decide(Some(Small), Some(Some(Micro)), false, true),
            (Some(Micro), ClassReason::FirstBalanceDate)
        );
        assert_eq!(
            decide(None, Some(Some(Micro)), false, true),
            (Some(Micro), ClassReason::FirstBalanceDate)
        );
        assert_eq!(
            decide(Some(Small), Some(Some(Small)), false, true),
            (Some(Small), ClassReason::TwoYears)
        );
        assert_eq!(
            decide(Some(Small), Some(None), false, false),
            (None, ClassReason::EmployeesMissing)
        );
        assert_eq!(
            decide(None, Some(Some(Micro)), false, false),
            (None, ClassReason::EmployeesMissing)
        );
        assert!(ClassReason::FirstYear.confirmed() && !ClassReason::ClassesDiffer.confirmed());
        assert!(ClassReason::FirstBalanceDate.confirmed());
    }

    #[test]
    fn test_sides_by_balance() {
        let layout = layout();
        let mut books = books();
        // The bank in credit this year; a credit card in credit last year.
        books[1] = account("1010", Some("BLimBanRba"), "-300", "8000");
        books.push(account("1070", Some("BLimKruCra"), "0", "-40"));
        // VAT: 210 to pay, 500 to deduct, 100 settled on 1550: a net
        // debit of 390 this year; last year nothing.
        books.push(account("1540", Some("BSchBepBoo"), "500", "0"));
        books.push(account("1550", Some("BSchBepBaf"), "100", "0"));
        // Balance the books again (equity takes the difference).
        books[3] = account("0500", Some("BEivGokGea"), "-3300", "-17960");
        let c = compute(&layout, &layout.models["small"], &books);
        assert_eq!(amount(&c, "B.IV"), ("0.00".into(), "8000.00".into()));
        assert_eq!(amount(&c, "B.II"), ("1600.00".into(), "0.00".into()));
        // Debts: the bank 300 this year, the credit card 40 last year.
        assert_eq!(amount(&c, "C"), ("300.00".into(), "40.00".into()));
        assert!(c.difference.0.is_zero(), "{:?}", c.difference);
        assert!(c.difference.1.is_zero(), "{:?}", c.difference);
        // The assets: without the bank in credit, with the VAT receivable.
        assert_eq!(c.assets, (d("11600"), d("18000")));
        let micro = compute(&layout, &layout.models["micro"], &books);
        assert_eq!(amount(&micro, "VLA"), ("1600.00".into(), "8000.00".into()));
        assert_eq!(amount(&micro, "S1"), ("300.00".into(), "40.00".into()));
        assert!(micro.difference.0.is_zero() && micro.difference.1.is_zero());
    }
}
