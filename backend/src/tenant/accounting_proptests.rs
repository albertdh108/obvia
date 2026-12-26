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

//! Property-based tests of the money helpers, the VAT calculation and the
//! entries of sales and purchase documents (docs/security.md,
//! "Accounting integrity"): for any lines, rates and discounts, the
//! amounts are in cents, the totals add up and every entry is balanced.

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use proptest::prelude::*;
use uuid::Uuid;

use crate::tenant::invoices::repository::entry_lines as sales_entry_lines;
use crate::tenant::journal_entries::dto::user_input::JournalEntryLineInput;
use crate::tenant::journal_entries::rules::check_postable;
use crate::tenant::purchase_invoices::calc::{
    PurchaseAccounts, PurchaseLineAmounts, entry_lines as purchase_entry_lines, purchase_totals,
};
use crate::tenant::sales::calc::{Discount, VatInput, cents, incl_vat_at, line_net, totals};

fn amount(cents: i64) -> BigDecimal {
    BigDecimal::new(cents.into(), 2)
}

/// The fixed ids the strategies pick from: a few taxes and accounts, so
/// lines share them.
fn id(n: u8) -> Uuid {
    Uuid::from_u128(0x1000 + u128::from(n))
}

fn rate() -> impl Strategy<Value = Option<BigDecimal>> {
    prop_oneof![
        Just(None),
        Just(Some(BigDecimal::from(0))),
        Just(Some(BigDecimal::from(6))),
        Just(Some(BigDecimal::from(12))),
        Just(Some(BigDecimal::from(21))),
        // Any rate with two decimals up to 30 %.
        (0i64..=3000).prop_map(|r| Some(BigDecimal::new(r.into(), 2))),
    ]
}

/// One tax id per rate, as on a real document.
fn tax_of(rate: &Option<BigDecimal>) -> Uuid {
    match rate {
        None => id(0),
        Some(r) => Uuid::from_u128(
            0x2000
                + (r * BigDecimal::from(100))
                    .round(0)
                    .to_string()
                    .parse::<u128>()
                    .unwrap(),
        ),
    }
}

fn vat_line() -> impl Strategy<Value = VatInput> {
    (rate(), -50_000_000i64..=50_000_000).prop_map(|(rate, net)| VatInput {
        tax_id: tax_of(&rate),
        rate,
        net: amount(net),
    })
}

fn sum<'a>(values: impl IntoIterator<Item = &'a BigDecimal>) -> BigDecimal {
    values.into_iter().fold(BigDecimal::zero(), |s, v| s + v)
}

/// Debit minus credit is zero on every account and contact.
fn nets_to_zero(lines: &[JournalEntryLineInput]) -> bool {
    let mut net: std::collections::BTreeMap<(Uuid, Option<Uuid>), BigDecimal> =
        std::collections::BTreeMap::new();
    for l in lines {
        *net.entry((l.account_id, l.customer_id))
            .or_insert_with(BigDecimal::zero) += &l.debit - &l.credit;
    }
    net.values().all(|v| v.is_zero())
}

fn balanced(lines: &[JournalEntryLineInput]) -> bool {
    sum(lines.iter().map(|l| &l.debit)) == sum(lines.iter().map(|l| &l.credit))
}

/// `n` cases, unless `PROPTEST_CASES` asks for another number (a longer
/// run: `PROPTEST_CASES=20000 cargo test proptests`).
fn cases_or_env(n: u32) -> ProptestConfig {
    let mut config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = n;
    }
    config
}

proptest! {
    #![proptest_config(cases_or_env(512))]

    #[test]
    fn cents_rounds_half_away_from_zero_and_is_idempotent(
        units in -10_000_000_000i64..=10_000_000_000, scale in 0i64..=6
    ) {
        let x = BigDecimal::new(units.into(), scale);
        let c = cents(&x);
        prop_assert_eq!(c.fractional_digit_count(), 2);
        prop_assert_eq!(cents(&c), c.clone());
        prop_assert!((&c - &x).abs() <= BigDecimal::new(5.into(), 3));
        prop_assert_eq!(cents(&-x.clone()), -c.clone());
        prop_assert_eq!(c, x.with_scale_round(2, RoundingMode::HalfUp));
    }

    #[test]
    fn a_line_net_is_in_cents_and_never_negative(
        qty in 0i64..=10_000_000, price in 0i64..=100_000_000,
        percent in 0i64..=10_000, fixed in 0i64..=1_000_000
    ) {
        let quantity = BigDecimal::new(qty.into(), 3);
        let unit_price = BigDecimal::new(price.into(), 4);
        let gross = cents(&(&quantity * &unit_price));
        let none = line_net(&quantity, &unit_price, Discount::None, &BigDecimal::zero()).unwrap();
        prop_assert_eq!(&none, &gross);
        let pct = BigDecimal::new(percent.into(), 2);
        let with_pct = line_net(&quantity, &unit_price, Discount::Percent, &pct).unwrap();
        prop_assert!(with_pct >= BigDecimal::zero() && with_pct <= none);
        prop_assert_eq!(with_pct.fractional_digit_count(), 2);
        let full = line_net(&quantity, &unit_price, Discount::Percent, &BigDecimal::from(100)).unwrap();
        prop_assert!(full.is_zero());
        match line_net(&quantity, &unit_price, Discount::Amount, &amount(fixed)) {
            Ok(net) => prop_assert!(net >= BigDecimal::zero()),
            Err(_) => prop_assert!(cents(&(&quantity * &unit_price - amount(fixed))) < BigDecimal::zero()),
        }
    }

    #[test]
    fn document_totals_add_up(lines in prop::collection::vec(vat_line(), 0..25)) {
        let t = totals(&lines);
        prop_assert_eq!(&t.total, &(&t.total_net + &t.total_vat));
        prop_assert_eq!(&t.total_net, &sum(lines.iter().map(|l| &l.net)).with_scale(2));
        prop_assert_eq!(&t.total_vat, &sum(t.breakdown.iter().map(|b| &b.vat)).with_scale(2));
        for b in &t.breakdown {
            let want = match &b.rate {
                Some(r) => cents(&(&b.base * r / BigDecimal::from(100))),
                None => BigDecimal::zero(),
            };
            prop_assert_eq!(&b.vat, &want);
        }
        // VAT once per rate differs from VAT per line by at most half a
        // cent per line.
        let per_line = sum(
            lines.iter().filter_map(|l| l.rate.as_ref().map(|r| cents(&(&l.net * r / BigDecimal::from(100))))).collect::<Vec<_>>().iter(),
        );
        let n = BigDecimal::from(lines.len() as i64);
        prop_assert!((&t.total_vat - per_line).abs() <= BigDecimal::new(5.into(), 3) * (n + BigDecimal::from(1)));
    }

    #[test]
    fn document_totals_do_not_depend_on_the_line_order(
        lines in prop::collection::vec(vat_line(), 0..15), seed in any::<u64>()
    ) {
        let mut shuffled = lines.clone();
        // A deterministic permutation from the seed.
        let len = shuffled.len();
        for i in (1..len).rev() {
            let j = (seed.wrapping_mul(6364136223846793005).wrapping_add(i as u64) % (i as u64 + 1)) as usize;
            shuffled.swap(i, j);
        }
        let (a, b) = (totals(&lines), totals(&shuffled));
        prop_assert_eq!((a.total_net, a.total_vat, a.total), (b.total_net, b.total_vat, b.total));
    }

    #[test]
    fn a_price_including_vat_is_rounded_to_the_asked_decimals(
        units in 0i64..=1_000_000_000, r in rate(), decimals in prop_oneof![Just(2i64), Just(4i64)]
    ) {
        let x = BigDecimal::new(units.into(), 4);
        let with = incl_vat_at(&x, r.as_ref(), decimals);
        prop_assert!(with.fractional_digit_count() <= decimals);
        prop_assert!(with >= x.with_scale_round(decimals, RoundingMode::HalfUp));
    }

    /// The entry of a sales invoice or credit note, built as finalizing
    /// does: revenue per account, VAT per rate, the total on the
    /// receivable. It is balanced and passes the posting rule.
    #[test]
    fn a_sales_entry_is_balanced(
        lines in prop::collection::vec((vat_line(), 0u8..4), 1..20), credit_note in any::<bool>()
    ) {
        let inputs: Vec<VatInput> = lines.iter().map(|(l, _)| l.clone()).collect();
        let t = totals(&inputs);
        let mut revenue: Vec<(Uuid, BigDecimal)> = Vec::new();
        for (line, account) in &lines {
            match revenue.iter_mut().find(|(a, _)| *a == id(10 + account)) {
                Some((_, s)) => *s += &line.net,
                None => revenue.push((id(10 + account), line.net.clone())),
            }
        }
        let vat: Vec<(Uuid, BigDecimal)> = t.breakdown.iter().map(|b| (id(20), b.vat.clone())).collect();
        let entry = sales_entry_lines(credit_note, id(1), id(2), &t.total, &revenue, &vat);
        prop_assert!(balanced(&entry));
        for l in &entry {
            prop_assert!(l.debit >= BigDecimal::zero() && l.credit >= BigDecimal::zero());
            prop_assert!(l.debit.is_zero() || l.credit.is_zero());
        }
        if !t.total.is_zero() && entry.len() >= 2 {
            prop_assert!(check_postable(entry.iter().map(|l| (&l.debit, &l.credit))).is_ok());
        }
    }

    /// A purchase document with deductible percentages, under reverse
    /// charge or not: the deductible VAT never exceeds the VAT, the costs
    /// and the deductible VAT add up to the VAT-inclusive total, and the
    /// entry is balanced.
    #[test]
    fn a_purchase_entry_is_balanced(
        lines in prop::collection::vec(
            (rate(), 0i64..=50_000_000, 0i64..=10_000, 0u8..4), 1..20
        ),
        reverse_charge in any::<bool>(), credit_note in any::<bool>()
    ) {
        let amounts: Vec<PurchaseLineAmounts> = lines
            .iter()
            .map(|(rate, net, pct, account)| PurchaseLineAmounts {
                tax_id: tax_of(rate),
                rate: rate.clone(),
                net: amount(*net),
                deductible_percent: BigDecimal::new((*pct).into(), 2),
                expense_account_id: id(30 + account),
            })
            .collect();
        let t = purchase_totals(&amounts, reverse_charge);
        for (ded, b) in t.deductible.iter().zip(&t.vat.breakdown) {
            prop_assert!(ded <= &b.vat && ded >= &BigDecimal::zero());
        }
        let costs = sum(t.costs.iter().map(|(_, c)| c));
        prop_assert_eq!(&(&costs + &t.total_deductible_vat), &t.vat.total);
        let accounts = PurchaseAccounts { payable: id(40), deductible_vat: id(41), vat_payable: id(42) };
        let entry = purchase_entry_lines(credit_note, reverse_charge, id(1), accounts, &t);
        prop_assert!(balanced(&entry));
    }

    /// The posting rule (also the trigger `accounting_entries_guard`)
    /// accepts exactly the entries with two lines or more whose debit
    /// equals the credit: every posted entry balances.
    #[test]
    fn only_balanced_entries_are_postable(
        raw in prop::collection::vec((0i64..=1_000_000, 0i64..=1_000_000, any::<bool>()), 0..12),
        balance_it in any::<bool>()
    ) {
        let mut lines: Vec<(BigDecimal, BigDecimal)> = raw
            .iter()
            .map(|(a, _, debit)| if *debit { (amount(*a), BigDecimal::zero()) } else { (BigDecimal::zero(), amount(*a)) })
            .collect();
        if balance_it && lines.len() >= 2 {
            let debit = sum(lines.iter().map(|l| &l.0));
            let credit = sum(lines.iter().map(|l| &l.1));
            let gap = &debit - &credit;
            let last = lines.last_mut().unwrap();
            if gap > BigDecimal::zero() {
                last.1 += &gap;
            } else {
                last.0 -= &gap;
            }
        }
        let debit = sum(lines.iter().map(|l| &l.0));
        let credit = sum(lines.iter().map(|l| &l.1));
        let ok = check_postable(lines.iter().map(|(d, c)| (d, c))).is_ok();
        prop_assert_eq!(ok, lines.len() >= 2 && debit == credit);
    }

    /// A credit note of the same lines nets its invoice to zero on every
    /// account and contact: sales (`invoices::repository::entry_lines`)
    /// and purchases (`purchase_invoices::calc::entry_lines`).
    #[test]
    fn an_invoice_and_its_credit_note_net_to_zero(
        lines in prop::collection::vec((vat_line(), 0u8..4), 1..20),
        purchase in prop::collection::vec(
            (rate(), 0i64..=50_000_000, 0i64..=10_000, 0u8..4), 1..20
        ),
        reverse_charge in any::<bool>()
    ) {
        let inputs: Vec<VatInput> = lines.iter().map(|(l, _)| l.clone()).collect();
        let t = totals(&inputs);
        let mut revenue: Vec<(Uuid, BigDecimal)> = Vec::new();
        for (line, account) in &lines {
            match revenue.iter_mut().find(|(a, _)| *a == id(10 + account)) {
                Some((_, s)) => *s += &line.net,
                None => revenue.push((id(10 + account), line.net.clone())),
            }
        }
        let vat: Vec<(Uuid, BigDecimal)> = t.breakdown.iter().map(|b| (id(20), b.vat.clone())).collect();
        let mut both = sales_entry_lines(false, id(1), id(2), &t.total, &revenue, &vat);
        both.extend(sales_entry_lines(true, id(1), id(2), &t.total, &revenue, &vat));
        prop_assert!(nets_to_zero(&both));

        let amounts: Vec<PurchaseLineAmounts> = purchase
            .iter()
            .map(|(rate, net, pct, account)| PurchaseLineAmounts {
                tax_id: tax_of(rate),
                rate: rate.clone(),
                net: amount(*net),
                deductible_percent: BigDecimal::new((*pct).into(), 2),
                expense_account_id: id(30 + account),
            })
            .collect();
        let pt = purchase_totals(&amounts, reverse_charge);
        let accounts = PurchaseAccounts { payable: id(40), deductible_vat: id(41), vat_payable: id(42) };
        let mut both = purchase_entry_lines(false, reverse_charge, id(1), accounts, &pt);
        both.extend(purchase_entry_lines(true, reverse_charge, id(1), accounts, &pt));
        prop_assert!(nets_to_zero(&both));
    }
}
