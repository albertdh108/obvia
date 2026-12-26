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

//! The Belgian allocation of the result (MAR, KB 21 October 2018, annex 1:
//! accounts 69 and 79) and the opening entry of the next year, computed
//! from the state of the year. Pure: the preview, the simulation and the
//! closing use the same functions.

use crate::common::i18n::{tr, tr_format};
use crate::tenant::year_end::model::{AccountRef, Check, PlanLine, YearEndState};
use bigdecimal::{BigDecimal, Zero};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const ALREADY_CLOSED: &str = "Az üzleti év már le van zárva";
pub const PREVIOUS_OPEN: &str = "Egy korábbi üzleti év még nyitva van; előbb azt kell lezárni";
pub const NEXT_MISSING: &str =
    "Nincs nyitott következő üzleti év a nyitó tételhez; előbb hozza létre";
pub const DRAFT_ENTRIES: &str = "Az üzleti évben vázlat könyvelési tételek vannak";
pub const DRAFT_SALES: &str = "Az üzleti évben vázlat számlák vagy jóváíró számlák vannak";
pub const DRAFT_PURCHASES: &str = "Az üzleti évben vázlat beszerzési számlák vannak";
pub const DRAFT_BANK_STATEMENTS: &str = "Az üzleti évben könyveletlen bankszámlakivonatok vannak";
pub const OPENING_BALANCE_DRAFT: &str =
    "Az üzleti évnek nem könyvelt nyitómérleg-vázlata van; könyvelje vagy törölje";
pub const ALLOCATION_ACCOUNTS_USED: &str =
    "Az eredményfelosztás számláit (69, 79) már használták az üzleti évben";
pub const ACCOUNT_MISSING: &str = "Hiányzó számla vagy napló: {0}";
pub const VAT_RETURNS_OPEN: &str = "Az üzleti év egyes áfabevallásai még nincsenek lezárva";
pub const SUSPENSE_LINES: &str = "A függő számlán még van egyenleg";
pub const DISTRIBUTION_WITH_LOSS: &str =
    "Veszteség esetén nem lehet osztalékot vagy más kifizetést felosztani";
pub const NOTHING_TO_WITHDRAW: &str = "Ehhez nincs beállított számla";

/// Names of the journals and accounts for a missing-account message.
pub const CLOSING_JOURNAL: &str = "vegyes napló";
pub const OPENING_JOURNAL: &str = "nyitó napló";

/// The amounts of the allocation form (each zero or more).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Allocation {
    pub legal_reserve: BigDecimal,
    pub other_reserves: BigDecimal,
    pub contribution_addition: BigDecimal,
    pub contribution_withdrawal: BigDecimal,
    pub reserves_withdrawal: BigDecimal,
    pub dividend: BigDecimal,
    pub directors: BigDecimal,
    pub employees: BigDecimal,
    pub other_beneficiaries: BigDecimal,
    pub partners_contribution: BigDecimal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub carry_forward: BigDecimal,
    pub allocation_lines: Vec<PlanLine>,
    pub opening_lines: Vec<PlanLine>,
    pub errors: Vec<String>,
}

fn check(code: &str, level: &str, message: String, count: i64) -> Check {
    Check {
        code: code.to_string(),
        level: level.to_string(),
        message,
        count,
    }
}

/// The checks before closing, in the language of the request.
pub fn checks(state: &YearEndState) -> Vec<Check> {
    let c = &state.counts;
    let mut found = Vec::new();
    if state.fiscal_year.status != "open" {
        found.push(check("already_closed", "error", tr(ALREADY_CLOSED), 0));
    }
    if c.previous_open > 0 {
        found.push(check(
            "previous_open",
            "error",
            tr(PREVIOUS_OPEN),
            c.previous_open,
        ));
    }
    if state.next_fiscal_year.is_none() {
        found.push(check("next_missing", "error", tr(NEXT_MISSING), 0));
    }
    for (code, count, message) in [
        ("draft_entries", c.draft_entries, DRAFT_ENTRIES),
        ("draft_sales", c.draft_sales, DRAFT_SALES),
        ("draft_purchases", c.draft_purchases, DRAFT_PURCHASES),
        (
            "draft_bank_statements",
            c.draft_bank_statements,
            DRAFT_BANK_STATEMENTS,
        ),
        (
            "opening_balance_draft",
            c.opening_balance_draft,
            OPENING_BALANCE_DRAFT,
        ),
        (
            "allocation_accounts_used",
            c.allocation_accounts_used,
            ALLOCATION_ACCOUNTS_USED,
        ),
    ] {
        if count > 0 {
            found.push(check(code, "error", tr(message), count));
        }
    }
    let mut missing = Vec::new();
    if state.closing_journal_id.is_none() {
        missing.push(tr(CLOSING_JOURNAL));
    }
    if state.opening_journal_id.is_none() {
        missing.push(tr(OPENING_JOURNAL));
    }
    let r = &state.result_accounts;
    for (account, code) in [
        (&state.accounts.carried_forward.as_ref(), "14"),
        (&r.profit_to_carry.as_ref(), "693"),
        (&r.loss_to_carry.as_ref(), "793"),
        (&r.loss_brought_forward.as_ref(), "690"),
        (&r.profit_brought_forward.as_ref(), "790"),
    ] {
        if account.is_none() {
            missing.push(code.to_string());
        }
    }
    if !missing.is_empty() {
        found.push(check(
            "accounts_missing",
            "error",
            tr_format(ACCOUNT_MISSING, missing.join(", ")),
            i64::try_from(missing.len()).unwrap_or(i64::MAX),
        ));
    }
    if c.vat_period_open {
        found.push(check(
            "vat_returns_open",
            "warning",
            tr(VAT_RETURNS_OPEN),
            c.vat_returns_open,
        ));
    }
    if c.suspense_lines > 0 {
        found.push(check(
            "suspense_lines",
            "warning",
            tr(SUSPENSE_LINES),
            c.suspense_lines,
        ));
    }
    found
}

/// Whether a check blocks the closing.
pub fn blocks(checks: &[Check]) -> bool {
    checks.iter().any(|c| c.level == "error")
}

/// Sort key of a line: account code, contact name, account id, contact id.
type LineKey = (String, Option<String>, Uuid, Option<Uuid>);

/// Lines per account (and contact): debit minus credit, summed.
struct Lines(BTreeMap<LineKey, (String, BigDecimal)>);

impl Lines {
    fn new() -> Self {
        Self(BTreeMap::new())
    }

    fn add(
        &mut self,
        account: &AccountRef,
        customer: Option<(Uuid, Option<String>)>,
        amount: &BigDecimal,
    ) {
        let (customer_id, contact_name) = match customer {
            Some((id, name)) => (Some(id), name),
            None => (None, None),
        };
        let key = (account.code.clone(), contact_name, account.id, customer_id);
        let slot = self
            .0
            .entry(key)
            .or_insert_with(|| (account.name.clone(), BigDecimal::zero()));
        slot.1 += amount;
    }

    fn into_plan_lines(self) -> Vec<PlanLine> {
        let zero = BigDecimal::zero();
        self.0
            .into_iter()
            .filter(|(_, (_, amount))| !amount.is_zero())
            .map(
                |((code, contact_name, account_id, customer_id), (name, amount))| PlanLine {
                    account_id,
                    customer_id,
                    account_code: code,
                    account_name: name,
                    contact_name,
                    debit: if amount > zero {
                        amount.with_scale(2)
                    } else {
                        zero.with_scale(2)
                    },
                    credit: if amount < zero {
                        (-amount).with_scale(2)
                    } else {
                        zero.with_scale(2)
                    },
                },
            )
            .collect()
    }
}

/// The allocation entry, the profit or loss carried forward and the
/// opening entry of the next year for an allocation.
pub fn plan(state: &YearEndState, allocation: &Allocation) -> Plan {
    let zero = BigDecimal::zero();
    let a = allocation;
    let accounts = &state.accounts;
    let r = &state.result_accounts;
    let mut errors: Vec<String> = Vec::new();
    let result_to_allocate = &state.result_of_year + &state.carried_forward;
    let additions = &a.legal_reserve
        + &a.other_reserves
        + &a.contribution_addition
        + &a.dividend
        + &a.directors
        + &a.employees
        + &a.other_beneficiaries;
    let withdrawals =
        &a.contribution_withdrawal + &a.reserves_withdrawal + &a.partners_contribution;
    let carry_forward = (&result_to_allocate - &additions + &withdrawals).with_scale(2);
    let distributed = &a.dividend + &a.directors + &a.employees + &a.other_beneficiaries;
    if distributed > zero && carry_forward < zero {
        errors.push(tr(DISTRIBUTION_WITH_LOSS));
    }

    let mut lines = Lines::new();
    let mut missing: Vec<&str> = Vec::new();
    // Debit `debit` and credit `credit` with `amount` when it is not zero.
    let mut pair = |debit: Option<&AccountRef>,
                    debit_code: &'static str,
                    credit: Option<&AccountRef>,
                    credit_code: &'static str,
                    amount: &BigDecimal| {
        if amount.is_zero() {
            return;
        }
        match (debit, credit) {
            (Some(d), Some(c)) => {
                lines.add(d, None, amount);
                lines.add(c, None, &-amount.clone());
            }
            (d, c) => {
                if d.is_none() {
                    missing.push(debit_code);
                }
                if c.is_none() {
                    missing.push(credit_code);
                }
            }
        }
    };
    let carried = &state.carried_forward;
    if carried > &zero {
        pair(
            accounts.carried_forward.as_ref(),
            "14",
            r.profit_brought_forward.as_ref(),
            "790",
            carried,
        );
    } else if carried < &zero {
        pair(
            r.loss_brought_forward.as_ref(),
            "690",
            accounts.carried_forward.as_ref(),
            "14",
            &-carried.clone(),
        );
    }
    pair(
        r.legal_reserve_addition.as_ref(),
        "6920",
        accounts.legal_reserve.as_ref(),
        "130",
        &a.legal_reserve,
    );
    pair(
        r.other_reserves_addition.as_ref(),
        "6921",
        accounts.other_reserves.as_ref(),
        "133",
        &a.other_reserves,
    );
    pair(
        r.contribution_addition.as_ref(),
        "691",
        accounts.contribution.as_ref(),
        "110",
        &a.contribution_addition,
    );
    pair(
        accounts.contribution.as_ref(),
        "110",
        r.contribution_withdrawal.as_ref(),
        "791",
        &a.contribution_withdrawal,
    );
    pair(
        accounts.other_reserves.as_ref(),
        "133",
        r.reserves_withdrawal.as_ref(),
        "792",
        &a.reserves_withdrawal,
    );
    pair(
        r.dividend.as_ref(),
        "694",
        accounts.dividend.as_ref(),
        "471",
        &a.dividend,
    );
    pair(
        r.directors.as_ref(),
        "695",
        accounts.directors.as_ref(),
        "472",
        &a.directors,
    );
    pair(
        r.employees.as_ref(),
        "696",
        accounts.employees.as_ref(),
        "473",
        &a.employees,
    );
    pair(
        r.other_beneficiaries.as_ref(),
        "697",
        accounts.other_beneficiaries.as_ref(),
        "473",
        &a.other_beneficiaries,
    );
    pair(
        accounts.partners_contribution.as_ref(),
        "416",
        r.partners_contribution.as_ref(),
        "794",
        &a.partners_contribution,
    );
    if carry_forward > zero {
        pair(
            r.profit_to_carry.as_ref(),
            "693",
            accounts.carried_forward.as_ref(),
            "14",
            &carry_forward,
        );
    } else if carry_forward < zero {
        pair(
            accounts.carried_forward.as_ref(),
            "14",
            r.loss_to_carry.as_ref(),
            "793",
            &-carry_forward.clone(),
        );
    }
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        errors.push(tr_format(ACCOUNT_MISSING, missing.join(", ")));
    }
    let allocation_lines = lines.into_plan_lines();

    // The opening entry: the balances of the classes 0 to 5 after the
    // allocation.
    let mut opening = Lines::new();
    for b in &state.balances {
        let account = AccountRef {
            id: b.account_id,
            code: b.account_code.clone(),
            name: b.account_name.clone(),
        };
        let customer = b.customer_id.map(|id| (id, b.contact_name.clone()));
        opening.add(&account, customer, &b.amount);
    }
    for line in &allocation_lines {
        if line
            .account_code
            .starts_with(['0', '1', '2', '3', '4', '5'])
        {
            let account = AccountRef {
                id: line.account_id,
                code: line.account_code.clone(),
                name: line.account_name.clone(),
            };
            opening.add(&account, None, &(&line.debit - &line.credit));
        }
    }
    Plan {
        carry_forward,
        allocation_lines,
        opening_lines: opening.into_plan_lines(),
        errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::TEST_TIME;
    use crate::tenant::year_end::ledger::Balance;
    use crate::tenant::year_end::model::{
        AllocationAccounts, CheckCounts, NextYearRef, ResultAccounts, YearRef,
    };
    use chrono::NaiveDate;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn account(code: &str) -> Option<AccountRef> {
        Some(AccountRef {
            id: Uuid::from_u128(code.parse::<u128>().unwrap()),
            code: code.to_string(),
            name: format!("Account {code}"),
        })
    }

    fn balance(code: &str, contact: Option<(u128, &str)>, amount: &str) -> Balance {
        Balance {
            account_id: Uuid::from_u128(code.parse::<u128>().unwrap()),
            account_code: code.to_string(),
            account_name: format!("Account {code}"),
            customer_id: contact.map(|(id, _)| Uuid::from_u128(id)),
            contact_name: contact.map(|(_, name)| name.to_string()),
            amount: d(amount),
        }
    }

    /// A year with a profit of `result`: a customer owing 121, VAT 231 to
    /// pay, capital 100, `carried` brought from last year and the bank
    /// balancing it all (1210 + carried for a profit of 1000).
    fn state(result: &str, carried: &str) -> YearEndState {
        YearEndState {
            fiscal_year: YearRef {
                id: Uuid::from_u128(1),
                name: "2027".into(),
                start_date: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                end_date: NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
                status: "open".into(),
                updated_at: *TEST_TIME,
            },
            next_fiscal_year: Some(NextYearRef {
                id: Uuid::from_u128(2),
                name: "2028".into(),
                start_date: NaiveDate::from_ymd_opt(2028, 1, 1).unwrap(),
            }),
            allocation_entry_id: None,
            opening_entry_id: None,
            counts: CheckCounts::default(),
            result_of_year: d(result),
            carried_forward: d(carried),
            accounts: AllocationAccounts {
                carried_forward: account("14"),
                legal_reserve: account("130"),
                other_reserves: account("133"),
                contribution: account("110"),
                dividend: account("471"),
                directors: account("472"),
                employees: account("473"),
                other_beneficiaries: account("473"),
                partners_contribution: account("416"),
            },
            result_accounts: ResultAccounts {
                loss_brought_forward: account("690"),
                profit_brought_forward: account("790"),
                contribution_addition: account("691"),
                contribution_withdrawal: account("791"),
                legal_reserve_addition: account("6920"),
                other_reserves_addition: account("6921"),
                reserves_withdrawal: account("792"),
                profit_to_carry: account("693"),
                loss_to_carry: account("793"),
                dividend: account("694"),
                directors: account("695"),
                employees: account("696"),
                other_beneficiaries: account("697"),
                partners_contribution: account("794"),
            },
            closing_journal_id: Some(Uuid::from_u128(10)),
            opening_journal_id: Some(Uuid::from_u128(11)),
            balances: vec![
                balance("100", None, "-100.00"),
                balance("14", None, &format!("-{carried}")),
                balance("400", Some((7, "Klant")), "121.00"),
                balance("451", None, "-231.00"),
                balance(
                    "550",
                    None,
                    &(d("210.00") + d(result) + d(carried)).to_string(),
                ),
            ],
        }
    }

    fn summary(lines: &[PlanLine]) -> Vec<(String, Option<String>, String, String)> {
        lines
            .iter()
            .map(|l| {
                (
                    l.account_code.clone(),
                    l.contact_name.clone(),
                    format!("{:.2}", l.debit),
                    format!("{:.2}", l.credit),
                )
            })
            .collect()
    }

    fn row(
        code: &str,
        contact: Option<&str>,
        debit: &str,
        credit: &str,
    ) -> (String, Option<String>, String, String) {
        (
            code.to_string(),
            contact.map(str::to_string),
            debit.to_string(),
            credit.to_string(),
        )
    }

    #[test]
    fn profit_with_reserve_and_dividend() {
        let state = state("1000.00", "100.00");
        let plan = plan(
            &state,
            &Allocation {
                legal_reserve: d("50"),
                dividend: d("300"),
                ..Default::default()
            },
        );
        assert_eq!(plan.errors, Vec::<String>::new());
        // 1000 + 100 - 50 - 300
        assert_eq!(format!("{:.2}", plan.carry_forward), "750.00");
        assert_eq!(
            summary(&plan.allocation_lines),
            vec![
                row("130", None, "0.00", "50.00"),
                // 100 brought in, 750 carried
                row("14", None, "0.00", "650.00"),
                row("471", None, "0.00", "300.00"),
                row("6920", None, "50.00", "0.00"),
                row("693", None, "750.00", "0.00"),
                row("694", None, "300.00", "0.00"),
                row("790", None, "0.00", "100.00"),
            ]
        );
        // The allocation balances and moves exactly the result: 69 debits
        // minus 79 credits = 1000.
        let debit: BigDecimal = plan.allocation_lines.iter().map(|l| &l.debit).sum();
        let credit: BigDecimal = plan.allocation_lines.iter().map(|l| &l.credit).sum();
        assert_eq!(debit, credit);
        assert_eq!(
            summary(&plan.opening_lines),
            vec![
                row("100", None, "0.00", "100.00"),
                row("130", None, "0.00", "50.00"),
                row("14", None, "0.00", "750.00"),
                row("400", Some("Klant"), "121.00", "0.00"),
                row("451", None, "0.00", "231.00"),
                row("471", None, "0.00", "300.00"),
                row("550", None, "1310.00", "0.00"),
            ]
        );
        let debit: BigDecimal = plan.opening_lines.iter().map(|l| &l.debit).sum();
        let credit: BigDecimal = plan.opening_lines.iter().map(|l| &l.credit).sum();
        assert_eq!(debit, credit);
    }

    #[test]
    fn loss_with_a_loss_brought_forward() {
        let mut state = state("-300.00", "0");
        state.carried_forward = d("-200.00");
        state.balances = vec![
            balance("100", None, "-100.00"),
            balance("14", None, "200.00"),
            balance("550", None, "-400.00"),
        ];
        let plan = plan(&state, &Allocation::default());
        assert_eq!(format!("{:.2}", plan.carry_forward), "-500.00");
        assert_eq!(
            summary(&plan.allocation_lines),
            vec![
                row("14", None, "300.00", "0.00"),
                row("690", None, "200.00", "0.00"),
                row("793", None, "0.00", "500.00"),
            ]
        );
        assert_eq!(
            summary(&plan.opening_lines),
            vec![
                row("100", None, "0.00", "100.00"),
                row("14", None, "500.00", "0.00"),
                row("550", None, "0.00", "400.00"),
            ]
        );
    }

    #[test]
    fn a_distribution_needs_a_profit() {
        let plan = plan(
            &state("-300.00", "0"),
            &Allocation {
                dividend: d("10"),
                ..Default::default()
            },
        );
        assert_eq!(plan.errors, vec![DISTRIBUTION_WITH_LOSS.to_string()]);
        // A partner covering the loss is fine.
        let plan = super::plan(
            &state("-300.00", "0"),
            &Allocation {
                partners_contribution: d("300"),
                ..Default::default()
            },
        );
        assert_eq!(plan.errors, Vec::<String>::new());
        assert_eq!(format!("{:.2}", plan.carry_forward), "0.00");
        assert_eq!(
            summary(&plan.allocation_lines),
            vec![
                row("416", None, "300.00", "0.00"),
                row("794", None, "0.00", "300.00"),
            ]
        );
    }

    #[test]
    fn nothing_to_allocate() {
        let mut state = state("0", "0");
        state.balances = vec![
            balance("100", None, "-100.00"),
            balance("550", None, "100.00"),
        ];
        let plan = plan(&state, &Allocation::default());
        assert!(plan.allocation_lines.is_empty());
        assert_eq!(plan.opening_lines.len(), 2);
    }

    #[test]
    fn missing_accounts_are_named() {
        let mut state = state("1000.00", "0");
        state.accounts.dividend = None;
        state.result_accounts.directors = None;
        let plan = plan(
            &state,
            &Allocation {
                dividend: d("10"),
                directors: d("10"),
                ..Default::default()
            },
        );
        assert_eq!(plan.errors, vec!["Hiányzó számla vagy napló: 471, 695"]);
    }

    #[test]
    fn checks_list_errors_and_warnings() {
        let mut state = state("0", "0");
        assert_eq!(checks(&state), Vec::<Check>::new());
        state.fiscal_year.status = "closed".into();
        state.next_fiscal_year = None;
        state.counts.draft_sales = 2;
        state.counts.opening_balance_draft = 1;
        state.counts.vat_period_open = true;
        state.counts.vat_returns_open = 1;
        state.opening_journal_id = None;
        state.result_accounts.loss_to_carry = None;
        let found = checks(&state);
        let codes: Vec<(&str, &str, i64)> = found
            .iter()
            .map(|c| (c.code.as_str(), c.level.as_str(), c.count))
            .collect();
        assert_eq!(
            codes,
            vec![
                ("already_closed", "error", 0),
                ("next_missing", "error", 0),
                ("draft_sales", "error", 2),
                ("opening_balance_draft", "error", 1),
                ("accounts_missing", "error", 2),
                ("vat_returns_open", "warning", 1),
            ]
        );
        assert_eq!(
            found[4].message,
            "Hiányzó számla vagy napló: nyitó napló, 793"
        );
        assert!(blocks(&found));
    }

    fn cents_of(n: i64) -> BigDecimal {
        BigDecimal::new(n.into(), 2)
    }

    fn total(lines: &[PlanLine]) -> (BigDecimal, BigDecimal) {
        lines
            .iter()
            .fold((BigDecimal::zero(), BigDecimal::zero()), |(d, c), l| {
                (d + &l.debit, c + &l.credit)
            })
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig {
            cases: if std::env::var_os("PROPTEST_CASES").is_some() {
                proptest::prelude::ProptestConfig::default().cases
            } else {
                256
            },
            ..proptest::prelude::ProptestConfig::default()
        })]

        /// docs/integrity.md: for any result, carried-forward balance,
        /// allocation and balance sheet whose classes 0 to 5 add up to the
        /// result, the allocation entry and the opening entry of the next
        /// year balance, in cents, with debit or credit per line.
        #[test]
        fn the_allocation_and_the_opening_entry_balance(
            result in -1_000_000_000i64..=1_000_000_000,
            carried in -100_000_000i64..=100_000_000,
            parts in proptest::collection::vec(
                proptest::prop_oneof![proptest::strategy::Just(0i64), 0i64..=10_000_000],
                10,
            ),
            extra in proptest::collection::vec(
                (0usize..5, -50_000_000i64..=50_000_000),
                0..8,
            ),
        ) {
            let mut s = state("0.00", "0.00");
            s.result_of_year = cents_of(result);
            s.carried_forward = cents_of(carried);
            let codes = ["220", "400", "440", "451", "489"];
            let mut balances = vec![
                balance("100", None, "-100.00"),
                balance("14", None, &cents_of(-carried).to_string()),
            ];
            let mut sheet = cents_of(-10_000 - carried);
            for (i, (code, amount)) in extra.iter().enumerate() {
                let contact = (codes[*code] == "400").then_some((100 + i as u128, "Klant"));
                balances.push(balance(codes[*code], contact, &cents_of(*amount).to_string()));
                sheet += cents_of(*amount);
            }
            // The bank closes the balance sheet on the result.
            balances.push(balance("550", None, &(cents_of(result) - &sheet).to_string()));
            s.balances = balances;
            let a = Allocation {
                legal_reserve: cents_of(parts[0]),
                other_reserves: cents_of(parts[1]),
                contribution_addition: cents_of(parts[2]),
                contribution_withdrawal: cents_of(parts[3]),
                reserves_withdrawal: cents_of(parts[4]),
                dividend: cents_of(parts[5]),
                directors: cents_of(parts[6]),
                employees: cents_of(parts[7]),
                other_beneficiaries: cents_of(parts[8]),
                partners_contribution: cents_of(parts[9]),
            };
            let p = plan(&s, &a);
            for lines in [&p.allocation_lines, &p.opening_lines] {
                let (debit, credit) = total(lines);
                proptest::prop_assert_eq!(&debit, &credit);
                for l in lines.iter() {
                    proptest::prop_assert!(l.debit >= BigDecimal::zero() && l.credit >= BigDecimal::zero());
                    proptest::prop_assert!(l.debit.is_zero() || l.credit.is_zero());
                    proptest::prop_assert!(l.debit.fractional_digit_count() <= 2);
                    proptest::prop_assert!(l.credit.fractional_digit_count() <= 2);
                }
            }
            proptest::prop_assert_eq!(p.carry_forward.fractional_digit_count(), 2);
        }
    }
}
