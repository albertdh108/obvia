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

//! The aging of open items, without database: the buckets of Odoo's aged
//! balance and the reconciliation with the ledger per partner.

use crate::tenant::partner_reports::model::{AgedItem, AgedPartner, AgedReport, Side};
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Headers of the buckets, in the order of [`bucket`]: not due, 1-30,
/// 31-60, 61-90, 91-120, older.
pub const BUCKETS: [&str; 6] = [
    "Nem esedékes",
    "1-30",
    "31-60",
    "61-90",
    "91-120",
    "Régebbi",
];

/// The bucket of an item `days` past its due date (0 or less: not due).
pub fn bucket(days: i64) -> usize {
    match days {
        ..=0 => 0,
        1..=30 => 1,
        31..=60 => 2,
        61..=90 => 3,
        91..=120 => 4,
        _ => 5,
    }
}

/// An open item as the database gives it (signed: positive is to receive,
/// or to pay for the payables).
#[derive(Clone, Debug)]
pub struct RawItem {
    pub customer_id: Option<Uuid>,
    pub kind: String,
    pub id: Option<Uuid>,
    pub number: String,
    pub date: NaiveDate,
    pub due_date: NaiveDate,
    pub amount: BigDecimal,
    /// An `other` item without a manual entry behind it.
    pub unexplained: bool,
}

/// The balance of a partner on the receivable (payable) accounts, in the
/// sign of the report, and the date of its latest entry that is no
/// document (for what the documents do not explain).
#[derive(Clone, Debug)]
pub struct PartnerBalance {
    pub customer_id: Option<Uuid>,
    pub name: String,
    pub balance: BigDecimal,
    pub other_date: Option<NaiveDate>,
}

fn zero6() -> [BigDecimal; 6] {
    std::array::from_fn(|_| BigDecimal::zero())
}

/// The aged balance: the items per partner in buckets, plus an item
/// "other" for what the ledger holds beyond the documents, so the total
/// equals the ledger. `names` gives the partners without balance.
pub fn build(
    side: Side,
    as_of: NaiveDate,
    items: Vec<RawItem>,
    balances: Vec<PartnerBalance>,
    names: &BTreeMap<Option<Uuid>, String>,
) -> AgedReport {
    let mut per: BTreeMap<Option<Uuid>, Vec<RawItem>> = BTreeMap::new();
    for item in items.into_iter().filter(|i| !i.amount.is_zero()) {
        per.entry(item.customer_id).or_default().push(item);
    }
    let mut ledger: BTreeMap<Option<Uuid>, PartnerBalance> = BTreeMap::new();
    for b in balances {
        ledger.insert(b.customer_id, b);
    }
    let keys: std::collections::BTreeSet<Option<Uuid>> =
        per.keys().chain(ledger.keys()).copied().collect();
    let mut partners = Vec::new();
    let mut ledger_total = BigDecimal::zero();
    for key in keys {
        let mut raw = per.remove(&key).unwrap_or_default();
        let balance = ledger.get(&key);
        let ledger_amount = balance.map(|b| b.balance.clone()).unwrap_or_default();
        ledger_total += &ledger_amount;
        let documents: BigDecimal = raw.iter().map(|i| &i.amount).sum();
        let rest = &ledger_amount - documents;
        if !rest.is_zero() {
            let other_date = balance.and_then(|b| b.other_date);
            let date = other_date.unwrap_or(as_of);
            raw.push(RawItem {
                customer_id: key,
                kind: "other".to_string(),
                id: None,
                number: String::new(),
                date,
                due_date: date,
                amount: rest,
                unexplained: other_date.is_none(),
            });
        }
        if raw.is_empty() {
            continue;
        }
        raw.sort_by(|a, b| (a.due_date, &a.number).cmp(&(b.due_date, &b.number)));
        let mut buckets = zero6();
        let items: Vec<AgedItem> = raw
            .into_iter()
            .map(|i| {
                let days = (as_of - i.due_date).num_days();
                let bucket = bucket(days);
                buckets[bucket] += &i.amount;
                AgedItem {
                    kind: i.kind,
                    id: i.id,
                    number: i.number,
                    date: i.date,
                    due_date: i.due_date,
                    days,
                    bucket,
                    amount: i.amount,
                    unexplained: i.unexplained,
                }
            })
            .collect();
        let total: BigDecimal = buckets.iter().sum();
        let name = balance
            .map(|b| b.name.clone())
            .or_else(|| names.get(&key).cloned())
            .unwrap_or_default();
        partners.push(AgedPartner {
            customer_id: key,
            name,
            buckets,
            total,
            items,
        });
    }
    partners.retain(|p| !p.total.is_zero() || p.items.iter().any(|i| !i.amount.is_zero()));
    partners.sort_by(|a, b| {
        (a.customer_id.is_none(), a.name.to_lowercase())
            .cmp(&(b.customer_id.is_none(), b.name.to_lowercase()))
    });
    let mut buckets = zero6();
    for p in &partners {
        for (sum, value) in buckets.iter_mut().zip(&p.buckets) {
            *sum += value;
        }
    }
    let total = buckets.iter().sum();
    let others = || {
        partners
            .iter()
            .flat_map(|p| &p.items)
            .filter(|i| i.kind == "other")
    };
    let other_total = others().map(|i| &i.amount).sum();
    let unexplained = others().filter(|i| i.unexplained).count();
    AgedReport {
        side,
        as_of,
        partners,
        buckets,
        total,
        ledger_total,
        other_total,
        unexplained,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn m(s: &str) -> BigDecimal {
        s.parse().unwrap()
    }

    fn item(customer: Uuid, number: &str, due: &str, amount: &str) -> RawItem {
        RawItem {
            customer_id: Some(customer),
            kind: "invoice".to_string(),
            id: Some(Uuid::now_v7()),
            number: number.to_string(),
            date: d(due),
            due_date: d(due),
            amount: m(amount),
            unexplained: false,
        }
    }

    #[test]
    fn the_buckets_of_odoo() {
        let cases = [
            (-5, 0),
            (0, 0),
            (1, 1),
            (30, 1),
            (31, 2),
            (60, 2),
            (61, 3),
            (90, 3),
            (91, 4),
            (120, 4),
            (121, 5),
            (900, 5),
        ];
        for (days, expected) in cases {
            assert_eq!(bucket(days), expected, "{days} days");
        }
    }

    #[test]
    fn items_go_in_their_bucket_and_the_totals_add_up() {
        let a = Uuid::now_v7();
        let b = Uuid::now_v7();
        let items = vec![
            item(a, "2026/00001", "2026-12-31", "100.00"),
            item(a, "2026/00002", "2026-11-30", "50.00"),
            item(a, "2026/00003", "2026-06-30", "25.00"),
            item(b, "2026/00004", "2026-10-15", "-10.00"),
        ];
        let balances = vec![
            PartnerBalance {
                customer_id: Some(a),
                name: "Alfa".to_string(),
                balance: m("175.00"),
                other_date: None,
            },
            PartnerBalance {
                customer_id: Some(b),
                name: "Beta".to_string(),
                balance: m("-10.00"),
                other_date: None,
            },
        ];
        let report = build(
            Side::Receivable,
            d("2026-12-23"),
            items,
            balances,
            &BTreeMap::new(),
        );
        assert_eq!(report.partners.len(), 2);
        let alfa = &report.partners[0];
        assert_eq!(alfa.name, "Alfa");
        assert_eq!(alfa.items.len(), 3);
        assert_eq!(alfa.buckets[0], m("100.00"));
        assert_eq!(alfa.buckets[1], m("50.00"));
        assert_eq!(alfa.buckets[5], m("25.00"));
        assert_eq!(alfa.items[0].days, 176);
        assert_eq!(report.partners[1].buckets[3], m("-10.00"));
        assert_eq!(report.total, m("165.00"));
        assert_eq!(report.ledger_total, m("165.00"));
        assert_eq!(report.other_total, m("0"));
        assert_eq!(report.unexplained, 0);
    }

    #[test]
    fn what_the_documents_do_not_explain_is_an_other_item() {
        let a = Uuid::now_v7();
        let items = vec![item(a, "2026/00001", "2026-12-01", "100.00")];
        let balances = vec![
            PartnerBalance {
                customer_id: Some(a),
                name: "Alfa".to_string(),
                balance: m("80.00"),
                other_date: Some(d("2026-12-10")),
            },
            PartnerBalance {
                customer_id: None,
                name: String::new(),
                balance: m("5.00"),
                other_date: None,
            },
        ];
        let report = build(
            Side::Receivable,
            d("2026-12-23"),
            items,
            balances,
            &BTreeMap::new(),
        );
        let alfa = &report.partners[0];
        assert_eq!(alfa.items.len(), 2);
        assert_eq!(alfa.items[1].kind, "other");
        assert_eq!(alfa.items[1].amount, m("-20.00"));
        assert_eq!(alfa.items[1].days, 13);
        assert_eq!(alfa.total, m("80.00"));
        // The lines without partner come last, not due on the report date.
        let unknown = &report.partners[1];
        assert_eq!(unknown.customer_id, None);
        assert_eq!(unknown.buckets[0], m("5.00"));
        assert_eq!(report.total, m("85.00"));
        assert_eq!(report.ledger_total, m("85.00"));
        // The sum of "other" apart; the one of Alfa has a manual entry
        // behind it, the one without partner none.
        assert_eq!(report.other_total, m("-15.00"));
        assert!(!alfa.items[1].unexplained);
        assert!(unknown.items[0].unexplained);
        assert_eq!(report.unexplained, 1);
    }

    #[test]
    fn paid_partners_are_left_out() {
        let a = Uuid::now_v7();
        let report = build(
            Side::Payable,
            d("2026-12-23"),
            vec![item(a, "2026/00001", "2026-12-01", "0.00")],
            vec![PartnerBalance {
                customer_id: Some(a),
                name: "Alfa".to_string(),
                balance: m("0.00"),
                other_date: None,
            }],
            &BTreeMap::new(),
        );
        assert!(report.partners.is_empty());
        assert_eq!(report.total, m("0"));
    }
}
