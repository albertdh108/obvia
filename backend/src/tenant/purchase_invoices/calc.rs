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

//! The amounts of a purchase document: VAT per rate as for sales, the
//! deductible part of it, the cost per expense account, and the lines of
//! its journal entry.

use crate::countries::eu;
use crate::tenant::journal_entries::dto::user_input::JournalEntryLineInput;
use crate::tenant::sales::calc::{Totals, VatInput, cents, totals};
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use uuid::Uuid;

/// A line as far as the amounts are concerned.
#[derive(Clone, Debug)]
pub struct PurchaseLineAmounts {
    pub tax_id: Uuid,
    pub rate: Option<BigDecimal>,
    pub net: BigDecimal,
    pub deductible_percent: BigDecimal,
    pub expense_account_id: Uuid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseTotals {
    /// Net, VAT and VAT per rate, as for a sales document.
    pub vat: Totals,
    /// The deductible VAT per tax, in the order of `vat.breakdown`.
    pub deductible: Vec<BigDecimal>,
    pub total_deductible_vat: BigDecimal,
    /// What is owed to the supplier: net + VAT, or the net only under
    /// reverse charge (`vat.total` is always net + VAT).
    pub payable: BigDecimal,
    /// Per expense account: the nets plus the non-deductible VAT.
    pub costs: Vec<(Uuid, BigDecimal)>,
}

fn add_to(groups: &mut Vec<(Uuid, BigDecimal)>, key: Uuid, amount: &BigDecimal) {
    match groups.iter_mut().find(|(k, _)| *k == key) {
        Some((_, sum)) => *sum += amount,
        None => groups.push((key, amount.clone())),
    }
}

/// VAT per rate is calculated once on the sum of the nets of that rate. The
/// deductible part is the sum of net × percentage × rate of its lines,
/// rounded to cents per rate; the rest of that VAT is cost, shared over the
/// expense accounts of the rate in proportion to their non-deductible part
/// (in whole cents by the largest remainder).
pub fn purchase_totals(lines: &[PurchaseLineAmounts], reverse_charge: bool) -> PurchaseTotals {
    let hundred = BigDecimal::from(100);
    let vat = totals(
        &lines
            .iter()
            .map(|l| VatInput {
                tax_id: l.tax_id,
                rate: l.rate.clone(),
                net: l.net.clone(),
            })
            .collect::<Vec<_>>(),
    );
    let mut costs: Vec<(Uuid, BigDecimal)> = Vec::new();
    for line in lines {
        add_to(&mut costs, line.expense_account_id, &line.net);
    }
    let mut deductible = Vec::new();
    for tax in &vat.breakdown {
        let of_tax: Vec<&PurchaseLineAmounts> =
            lines.iter().filter(|l| l.tax_id == tax.tax_id).collect();
        let rate = tax.rate.clone().unwrap_or_default();
        let raw: BigDecimal = of_tax
            .iter()
            .map(|l| &l.net * &l.deductible_percent * &rate / (&hundred * &hundred))
            .sum();
        let ded = cents(&raw).min(tax.vat.clone());
        let rest = &tax.vat - &ded;
        deductible.push(ded);
        if rest.is_zero() {
            continue;
        }
        // The weight of each account: its non-deductible share of the nets.
        let mut weights: Vec<(Uuid, BigDecimal)> = Vec::new();
        for l in &of_tax {
            add_to(
                &mut weights,
                l.expense_account_id,
                &(&l.net * (&hundred - &l.deductible_percent)),
            );
        }
        weights.retain(|(_, w)| !w.is_zero());
        if weights.is_empty() {
            add_to(&mut costs, of_tax[0].expense_account_id, &rest);
            continue;
        }
        // Whole cents by the largest remainder: no account gets a share of
        // the other sign (issue #9).
        let shares = crate::common::utils::allocate_cents(
            &rest,
            &weights.iter().map(|(_, w)| w.clone()).collect::<Vec<_>>(),
        );
        for ((account, _), share) in weights.iter().zip(shares) {
            add_to(&mut costs, *account, &share);
        }
    }
    let total_deductible_vat = deductible
        .iter()
        .fold(BigDecimal::zero(), |s, d| s + d)
        .with_scale(2);
    let payable = if reverse_charge {
        vat.total_net.clone()
    } else {
        vat.total.clone()
    };
    let costs = costs
        .into_iter()
        .map(|(a, amount)| (a, amount.with_scale(2)))
        .collect();
    PurchaseTotals {
        vat,
        deductible,
        total_deductible_vat,
        payable,
        costs,
    }
}

/// The accounts a purchase document posts to.
#[derive(Clone, Copy, Debug)]
pub struct PurchaseAccounts {
    pub payable: Uuid,
    pub deductible_vat: Uuid,
    /// The VAT payable account (451), used under reverse charge.
    pub vat_payable: Uuid,
}

/// Cost per account and deductible VAT on the debit, the supplier on the
/// credit (with the contact), and under reverse charge the VAT owed on the
/// credit too. A credit note swaps debit and credit. Lines of zero are left
/// out.
pub fn entry_lines(
    credit_note: bool,
    reverse_charge: bool,
    supplier_id: Uuid,
    accounts: PurchaseAccounts,
    totals: &PurchaseTotals,
) -> Vec<JournalEntryLineInput> {
    let zero = BigDecimal::zero();
    let line = |account_id: Uuid, amount: &BigDecimal, debit: bool, customer_id| {
        let (debit, credit) = if debit != credit_note {
            (amount.clone(), zero.clone())
        } else {
            (zero.clone(), amount.clone())
        };
        JournalEntryLineInput {
            account_id,
            description: String::new(),
            debit,
            credit,
            customer_id,
            amount_currency: None,
        }
    };
    let mut lines = Vec::new();
    for (account, amount) in &totals.costs {
        if !amount.is_zero() {
            lines.push(line(*account, amount, true, None));
        }
    }
    if !totals.total_deductible_vat.is_zero() {
        lines.push(line(
            accounts.deductible_vat,
            &totals.total_deductible_vat,
            true,
            None,
        ));
    }
    if !totals.payable.is_zero() {
        lines.push(line(
            accounts.payable,
            &totals.payable,
            false,
            Some(supplier_id),
        ));
    }
    if reverse_charge && !totals.vat.total_vat.is_zero() {
        lines.push(line(
            accounts.vat_payable,
            &totals.vat.total_vat,
            false,
            None,
        ));
    }
    lines
}

/// Reverse charge by default for a supplier with a VAT number of an EU
/// country other than the company's (`home`, an ISO code) on `on`, the
/// invoice date. A company whose country is unknown counts as Belgian, as
/// before the packs.
pub fn default_reverse_charge(vat_number: Option<&str>, home: Option<&str>, on: NaiveDate) -> bool {
    let prefix: String = vat_number
        .unwrap_or_default()
        .trim()
        .chars()
        .take(2)
        .collect::<String>()
        .to_uppercase();
    // Greece is EL in VAT numbers, GR as a country.
    let country = if prefix == "EL" {
        "GR"
    } else {
        prefix.as_str()
    };
    country != home.unwrap_or("BE") && eu::is_member_vat_prefix(&prefix, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn line(tax: Uuid, rate: &str, net: &str, pct: &str, account: Uuid) -> PurchaseLineAmounts {
        PurchaseLineAmounts {
            tax_id: tax,
            rate: Some(d(rate)),
            net: d(net),
            deductible_percent: d(pct),
            expense_account_id: account,
        }
    }

    fn balance(lines: &[JournalEntryLineInput]) -> (BigDecimal, BigDecimal) {
        (
            lines.iter().map(|l| l.debit.clone()).sum(),
            lines.iter().map(|l| l.credit.clone()).sum(),
        )
    }

    #[test]
    fn test_fully_deductible() {
        let (tax, account) = (Uuid::now_v7(), Uuid::now_v7());
        let t = purchase_totals(&[line(tax, "21", "100.00", "100", account)], false);
        assert_eq!(t.vat.total_vat, d("21.00"));
        assert_eq!(t.total_deductible_vat, d("21.00"));
        assert_eq!(t.payable, d("121.00"));
        assert_eq!(t.costs, vec![(account, d("100.00"))]);
    }

    #[test]
    fn test_partly_deductible_vat_goes_to_cost() {
        let (tax, car, office) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let t = purchase_totals(
            &[
                line(tax, "21", "100.00", "50", car),
                line(tax, "21", "33.33", "100", office),
            ],
            false,
        );
        // VAT 21 % of 133.33 = 28.00; deductible 10.50 + 7.00 = 17.50.
        assert_eq!(t.vat.total_vat, d("28.00"));
        assert_eq!(t.total_deductible_vat, d("17.50"));
        assert_eq!(t.costs, vec![(car, d("110.50")), (office, d("33.33"))]);
        let accounts = PurchaseAccounts {
            payable: Uuid::now_v7(),
            deductible_vat: Uuid::now_v7(),
            vat_payable: Uuid::now_v7(),
        };
        let lines = entry_lines(false, false, Uuid::now_v7(), accounts, &t);
        let (debit, credit) = balance(&lines);
        assert_eq!(debit, credit);
        assert_eq!(credit, d("161.33"));
    }

    /// Issue #9 (the same rounding as landed costs): 0.02 of
    /// non-deductible VAT over four accounts is one cent for two of them,
    /// not 0.01, 0.01, 0.01 and -0.01.
    #[test]
    fn test_non_deductible_vat_share_never_has_the_other_sign() {
        let tax = Uuid::now_v7();
        let accounts: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();
        let lines: Vec<PurchaseLineAmounts> = accounts
            .iter()
            .map(|a| line(tax, "21", "0.02", "0", *a))
            .collect();
        let t = purchase_totals(&lines, false);
        assert_eq!(t.vat.total_vat, d("0.02"));
        assert_eq!(
            t.costs,
            vec![
                (accounts[0], d("0.03")),
                (accounts[1], d("0.03")),
                (accounts[2], d("0.02")),
                (accounts[3], d("0.02")),
            ]
        );
    }

    #[test]
    fn test_reverse_charge_and_credit_note() {
        let (tax, account, supplier) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let t = purchase_totals(&[line(tax, "21", "200.00", "100", account)], true);
        assert_eq!(t.payable, d("200.00"));
        assert_eq!(t.vat.total, d("242.00"));
        let accounts = PurchaseAccounts {
            payable: Uuid::now_v7(),
            deductible_vat: Uuid::now_v7(),
            vat_payable: Uuid::now_v7(),
        };
        let lines = entry_lines(false, true, supplier, accounts, &t);
        assert_eq!(lines.len(), 4);
        let (debit, credit) = balance(&lines);
        assert_eq!((debit.clone(), credit), (d("242.00"), d("242.00")));
        let payable = lines
            .iter()
            .find(|l| l.account_id == accounts.payable)
            .unwrap();
        assert_eq!(
            (payable.credit.clone(), payable.customer_id),
            (d("200.00"), Some(supplier))
        );
        let swapped = entry_lines(true, true, supplier, accounts, &t);
        let payable = swapped
            .iter()
            .find(|l| l.account_id == accounts.payable)
            .unwrap();
        assert_eq!(payable.debit, d("200.00"));
        assert_eq!(balance(&swapped).0, d("242.00"));
    }

    #[test]
    fn test_no_rate_and_zero_percent() {
        let (tax, account) = (Uuid::now_v7(), Uuid::now_v7());
        let mut l = line(tax, "0", "50.00", "0", account);
        l.rate = None;
        let t = purchase_totals(&[l], false);
        assert_eq!(t.total_deductible_vat, d("0.00"));
        assert_eq!(t.costs, vec![(account, d("50.00"))]);
        let t = purchase_totals(&[line(tax, "6", "10.00", "0", account)], false);
        assert_eq!(t.total_deductible_vat, d("0.00"));
        assert_eq!(t.costs, vec![(account, d("10.60"))]);
    }

    #[test]
    fn test_default_reverse_charge() {
        let on = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        let be = Some("BE");
        assert!(default_reverse_charge(Some("NL123456789B01"), be, on));
        assert!(default_reverse_charge(Some("de 123"), be, on));
        assert!(!default_reverse_charge(Some("BE0123456789"), be, on));
        assert!(!default_reverse_charge(Some("GB123"), be, on));
        assert!(!default_reverse_charge(None, be, on));
        // Unknown country: as a Belgian company.
        assert!(!default_reverse_charge(Some("BE0123456789"), None, on));
        assert!(default_reverse_charge(Some("NL123456789B01"), None, on));
        // From the company's country, not from Belgium.
        let hu = Some("HU");
        assert!(default_reverse_charge(Some("BE0123456789"), hu, on));
        assert!(!default_reverse_charge(Some("HU12345678"), hu, on));
        assert!(!default_reverse_charge(Some("EL123456789"), Some("GR"), on));
        assert!(default_reverse_charge(Some("EL123456789"), be, on));
    }
}
