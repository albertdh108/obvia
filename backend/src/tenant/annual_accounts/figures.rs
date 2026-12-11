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

//! From the account totals of a fiscal year to the rubric amounts of a
//! model. Pure functions: the database side is in `repository.rs`.
//!
//! Balance sheet accounts (classes 1-5) count with their balance at the end
//! of the year, income statement accounts (6-7) with the movements of the
//! year. Results of earlier years that were never allocated are added to the
//! carried-forward result (14). A year that is not closed has no allocation
//! entry yet: its result is shown as carried forward (provisional), through
//! the same accounts the closing would book (790/690 and 693/793).

use crate::tenant::annual_accounts::pack::{MAPPING, Model, Period, Spec};
use bigdecimal::{BigDecimal, Signed, Zero};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The postings on one account: its balance at the start of the year and
/// the debits and credits of the year (opening entries left out).
#[derive(Clone, Debug, PartialEq, sqlx::FromRow)]
pub struct AccountTotal {
    pub code: String,
    pub name: String,
    pub before: BigDecimal,
    pub debit: BigDecimal,
    pub credit: BigDecimal,
}

impl AccountTotal {
    pub fn end(&self) -> BigDecimal {
        &self.before + &self.debit - &self.credit
    }

    fn class(&self) -> char {
        self.code.chars().next().unwrap_or('0')
    }

    fn is_result(&self) -> bool {
        matches!(self.class(), '6' | '7')
    }
}

/// The books of one fiscal year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Books {
    pub accounts: Vec<AccountTotal>,
    /// The year was closed (its allocation is booked).
    pub closed: bool,
}

/// Rubric code to amount.
pub type Figures = BTreeMap<String, BigDecimal>;

fn zero() -> BigDecimal {
    BigDecimal::zero().with_scale(2)
}

/// Debit-signed amounts per account code, as the mapping reads them; with
/// the synthetic carried-forward and allocation amounts.
pub fn balances(books: &Books) -> BTreeMap<String, BigDecimal> {
    let mut out: BTreeMap<String, BigDecimal> = BTreeMap::new();
    let mut add = |code: &str, amount: BigDecimal| {
        if !amount.is_zero() {
            *out.entry(code.to_string()).or_insert_with(zero) += amount;
        }
    };
    let mut earlier_results = zero();
    let mut year_result = zero();
    let mut carried = zero();
    for a in &books.accounts {
        match a.class() {
            '1'..='5' => {
                // Each bank account keeps its own sign (no compensation:
                // an overdraft is a debt, 430/8). Only the MAR siblings of
                // a current account 55x0, issued cheques 55x1 and
                // write-downs 55x9, belong to it and are netted with it.
                let sibling = netted_with(&a.code);
                let code = sibling.as_deref().unwrap_or(a.code.as_str());
                add(code, a.end());
                if a.code.starts_with("14") {
                    carried += a.end();
                }
            }
            '6' | '7' => {
                add(&a.code, &a.debit - &a.credit);
                earlier_results += &a.before;
                year_result += &a.debit - &a.credit;
            }
            _ => {}
        }
    }
    add("14", earlier_results.clone());
    if !books.closed {
        // Credit-positive: what was carried forward at the start, and after
        // this year's result.
        let brought = -(carried + earlier_results);
        let to_carry = &brought - &year_result;
        add("14", year_result);
        add(if brought.is_negative() { "690" } else { "790" }, -brought);
        add(if to_carry.is_negative() { "793" } else { "693" }, to_carry);
    }
    out
}

/// The current account 55x0 that 55x1 (issued cheques) or 55x9
/// (write-downs) belongs to; other accounts stand alone.
fn netted_with(code: &str) -> Option<String> {
    let b = code.as_bytes();
    (b.len() == 4 && code.starts_with("55") && b[2].is_ascii_digit() && matches!(b[3], b'1' | b'9'))
        .then(|| format!("{}0", &code[..3]))
}

fn matches(code: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|p| code.starts_with(p.as_str()))
}

fn accounts_amount(spec: &Spec, balances: &BTreeMap<String, BigDecimal>) -> BigDecimal {
    let mut total = zero();
    for (code, amount) in balances {
        if matches(code, &spec.except) {
            continue;
        }
        if matches(code, &spec.debit) {
            total += amount;
        }
        if matches(code, &spec.credit) {
            total -= amount;
        }
        if matches(code, &spec.debit_positive) && amount.is_positive() {
            total += amount;
        }
        if matches(code, &spec.credit_positive) && amount.is_negative() {
            total -= amount;
        }
    }
    total
}

/// The amount of one rubric, `None` when the mapping does not know it.
pub fn rubric(
    model: Model,
    code: &str,
    balances: &BTreeMap<String, BigDecimal>,
) -> Option<BigDecimal> {
    let spec = MAPPING.spec(model, code)?;
    let mut total = accounts_amount(spec, balances);
    for c in &spec.sum {
        total += rubric(model, c, balances).unwrap_or_else(zero);
    }
    for c in &spec.minus {
        total -= rubric(model, c, balances).unwrap_or_else(zero);
    }
    Some(total.with_scale(2))
}

/// Which part of a fixed asset an account of class 2 holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetPart {
    Acquisition,
    Revaluation,
    Depreciation,
    /// Amounts still to be paid up on shares (2801, 2821, 2841).
    Uncalled,
}

/// The group of the fixed-asset note (21, 22/27, 28) and the part, from the
/// digit after the MAR group (or the one after a 0: 230900): 2109 and 239 depreciation, 2208 and 248
/// revaluation, 2801 uncalled; the others acquisition value.
pub fn asset_part(code: &str) -> Option<(&'static str, AssetPart)> {
    let (group, group_len) = match code.get(..2)? {
        "21" => ("21", 3),
        "22" | "25" => ("22/27", 3),
        "23" | "24" | "26" | "27" => ("22/27", 2),
        "28" => ("28", 3),
        _ => return None,
    };
    // 239 or 2309 (six-digit charts: 230900) for the depreciation of 23.
    let digit = match code.chars().nth(group_len) {
        Some('0') => code
            .chars()
            .nth(group_len + 1)
            .filter(|d| matches!(d, '8' | '9'))
            .or(Some('0')),
        other => other,
    };
    let part = match (group, digit) {
        (_, Some('9')) => AssetPart::Depreciation,
        ("21", _) => AssetPart::Acquisition,
        (_, Some('8')) => AssetPart::Revaluation,
        ("28", Some('1')) if matches!(&code[..3], "280" | "282" | "284") => AssetPart::Uncalled,
        _ => AssetPart::Acquisition,
    };
    Some((group, part))
}

/// Codes of one part of the note: at the end of last year, increase,
/// decrease, other movements (left empty), at the end of the year.
struct NoteCodes {
    start: &'static str,
    increase: &'static str,
    decrease: &'static str,
    end: &'static str,
}

fn note_codes(group: &str, part: AssetPart) -> Option<NoteCodes> {
    let c = |start, increase, decrease, end| {
        Some(NoteCodes {
            start,
            increase,
            decrease,
            end,
        })
    };
    match (group, part) {
        ("21", AssetPart::Acquisition) => c("8059P", "8029", "8039", "8059"),
        ("21", AssetPart::Depreciation) => c("8129P", "8079", "8109", "8129"),
        ("22/27", AssetPart::Acquisition) => c("8199P", "8169", "8179", "8199"),
        ("22/27", AssetPart::Revaluation) => c("8259P", "8219", "8239", "8259"),
        ("22/27", AssetPart::Depreciation) => c("8329P", "8279", "8309", "8329"),
        ("28", AssetPart::Acquisition) => c("8395P", "8365", "8375", "8395"),
        ("28", AssetPart::Revaluation) => c("8455P", "8415", "8435", "8455"),
        ("28", AssetPart::Depreciation) => c("8525P", "8475", "8505", "8525"),
        _ => None,
    }
}

/// The note on fixed assets from the class 2 accounts. Acquisitions are the
/// debits of the year on acquisition accounts, disposals their credits;
/// depreciation booked the credits on depreciation accounts, written off
/// their debits. Write-backs, transfers and assets acquired from third
/// parties are not told apart and stay empty.
pub fn fixed_assets(books: &Books) -> Figures {
    let mut out = Figures::new();
    let mut add = |code: &str, amount: &BigDecimal| {
        *out.entry(code.to_string()).or_insert_with(zero) += amount;
    };
    for a in &books.accounts {
        let Some((group, part)) = asset_part(&a.code) else {
            continue;
        };
        if part == AssetPart::Uncalled {
            // Credit-positive; one movement figure.
            add("8555P", &-a.before.clone());
            add("8545", &(&a.credit - &a.debit));
            add("8555", &-a.end());
            continue;
        }
        let Some(codes) = note_codes(group, part) else {
            continue;
        };
        if part == AssetPart::Depreciation {
            add(codes.start, &-a.before.clone());
            add(codes.increase, &a.credit);
            add(codes.decrease, &a.debit);
            add(codes.end, &-a.end());
        } else {
            add(codes.start, &a.before);
            add(codes.increase, &a.debit);
            add(codes.decrease, &a.credit);
            add(codes.end, &a.end());
        }
    }
    out.into_iter().map(|(k, v)| (k, v.with_scale(2))).collect()
}

/// Every rubric of the model that the books give, this year: from the
/// mapping and the fixed-asset note. The note's codes ending in P (end of
/// last year) are in it too.
pub fn from_books(model: Model, books: &Books) -> Figures {
    let pack = model.pack();
    let bal = balances(books);
    let mut out = Figures::new();
    let codes: BTreeSet<&str> = pack.cells.iter().map(|c| c.code.as_str()).collect();
    for code in &codes {
        if let Some(amount) = rubric(model, code, &bal) {
            out.insert(code.to_string(), amount);
        }
    }
    for (code, amount) in fixed_assets(books) {
        if codes.contains(code.as_str()) {
            out.insert(code, amount);
        }
    }
    out
}

/// The codes the books give in a model (for both periods); the others are
/// typed in.
pub fn book_codes(model: Model) -> BTreeSet<String> {
    let notes = [
        "8059P", "8029", "8039", "8059", "8129P", "8079", "8109", "8129", "8199P", "8169", "8179",
        "8199", "8259P", "8219", "8239", "8259", "8329P", "8279", "8309", "8329", "8395P", "8365",
        "8375", "8395", "8455P", "8415", "8435", "8455", "8525P", "8475", "8505", "8525", "8555P",
        "8545", "8555", "8049", "8089", "8099", "8119", "8189", "8229", "8249", "8289", "8299",
        "8319", "8385", "8386", "8425", "8445", "8485", "8495", "8515",
    ];
    model
        .pack()
        .cells
        .iter()
        .map(|c| c.code.as_str())
        .filter(|c| MAPPING.spec(model, c).is_some() || notes.contains(c))
        .map(str::to_string)
        .collect()
}

/// An account with a balance (or movements) that no rubric of the model
/// takes.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct UnmappedAccount {
    pub code: String,
    pub name: String,
    pub amount: String,
}

pub fn unmapped(model: Model, books: &Books) -> Vec<UnmappedAccount> {
    let pack = model.pack();
    let specs: Vec<&Spec> = pack
        .cells
        .iter()
        .filter_map(|c| MAPPING.spec(model, &c.code))
        .filter(|s| s.has_accounts() && !s.total)
        .collect();
    books
        .accounts
        .iter()
        .filter(|a| matches!(a.class(), '1'..='7'))
        .filter_map(|a| {
            let amount = if a.is_result() {
                &a.debit - &a.credit
            } else {
                a.end()
            };
            if amount.is_zero() {
                return None;
            }
            let taken = specs.iter().any(|s| {
                !matches(&a.code, &s.except)
                    && (matches(&a.code, &s.debit)
                        || matches(&a.code, &s.credit)
                        || matches(&a.code, &s.debit_positive)
                        || matches(&a.code, &s.credit_positive))
            });
            (!taken).then(|| UnmappedAccount {
                code: a.code.clone(),
                name: a.name.clone(),
                amount: amount.with_scale(2).to_string(),
            })
        })
        .collect()
}

/// The value of a previous-year cell from last year's figures: the same
/// code; for a code ending in P that has no cell this year (8059P, 1003P)
/// last year's code without it (8059, 1003).
pub fn previous_value<'a, V>(
    model: Model,
    code: &str,
    last_year: &'a BTreeMap<String, V>,
) -> Option<&'a V> {
    if model.pack().cell(code, Period::Current).is_none()
        && let Some(stripped) = code.strip_suffix('P')
    {
        return last_year.get(stripped);
    }
    last_year.get(code)
}

/// Which period a code is filled in for, per cell of the model.
pub fn cells_of(model: Model, period: Period) -> BTreeSet<String> {
    model
        .pack()
        .cells_in(period)
        .map(|c| c.code.clone())
        .collect()
}
