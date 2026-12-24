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

//! Late-payment interest and indemnity of an overdue item, from the rules
//! of the country pack (`countries::late_payment`). Shown on the follow-up
//! when the level asks for it; booking them is a separate, explicit step
//! (a draft sales invoice).
//!
//! Between enterprises (Belgium: law of 2 August 2002, art. 5 and 6):
//! interest by law from the day after the due date, at the rate of each
//! half year, simple interest on 365 days; plus the fixed indemnity per
//! invoice. For a consumer (Belgium: Code of Economic Law, book XIX) only
//! when the contract has a damages clause, never on the first (free)
//! reminder and only after the waiting period that starts after it:
//! interest at most the same rate, and a lump sum by tiers with a maximum.
//! The interest is computed on today's open amount (partial payments in
//! between are not split out). What an earlier interest invoice charged
//! is not charged again: the interest starts the day after the day it
//! ran to, the indemnity is charged once.

use crate::countries::late_payment::{ConsumerDamages, LatePaymentRules};
use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::{Days, NaiveDate};
use serde::Serialize;
use std::str::FromStr;

/// Who owes: an enterprise or a consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Debtor {
    Enterprise,
    Consumer,
}

/// The first reminder of an item, for the waiting period of a consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstReminder {
    pub sent: NaiveDate,
    /// Sent as a letter (the waiting period starts later).
    pub letter: bool,
}

/// What earlier interest invoices charged on an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Invoiced {
    /// The interest was invoiced up to this day (inclusive).
    pub interest_until: Option<NaiveDate>,
    /// The indemnity (lump sum) was invoiced.
    pub indemnity: bool,
}

/// What may be charged on an item today.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Charges {
    /// The interest runs from this date (inclusive).
    pub interest_from: Option<NaiveDate>,
    pub days: i64,
    #[serde(serialize_with = "crate::common::types::amount::serialize_money")]
    #[schema(value_type = String)]
    pub interest: BigDecimal,
    /// The fixed indemnity (enterprises) or lump sum (consumers).
    #[serde(serialize_with = "crate::common::types::amount::serialize_money")]
    #[schema(value_type = String)]
    pub indemnity: BigDecimal,
    /// The rate(s) used, e.g. "10.5".
    pub rates: Vec<String>,
    /// The rate is not known from this date on (the pack needs the new
    /// half year): the interest stops the day before.
    pub rate_missing_from: Option<NaiveDate>,
    /// Nothing charged yet: a consumer in the waiting period; the date
    /// from which charges may follow.
    pub waiting_until: Option<NaiveDate>,
    /// Interest already invoiced up to this day (not charged again).
    pub invoiced_until: Option<NaiveDate>,
    /// The indemnity was already invoiced (not charged again).
    pub indemnity_invoiced: bool,
}

impl Charges {
    fn none() -> Self {
        Charges {
            interest_from: None,
            days: 0,
            interest: BigDecimal::zero(),
            indemnity: BigDecimal::zero(),
            rates: Vec::new(),
            rate_missing_from: None,
            waiting_until: None,
            invoiced_until: None,
            indemnity_invoiced: false,
        }
    }

    pub fn total(&self) -> BigDecimal {
        &self.interest + &self.indemnity
    }
}

fn dec(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap_or_default()
}

fn round(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

fn next_day(date: NaiveDate) -> NaiveDate {
    date.succ_opt().unwrap_or(date)
}

/// Simple interest on `amount` from `from` to `to` (both included) at the
/// rate of each day's half year; the rates used and the first day without
/// a known rate.
pub fn interest(
    rules: &LatePaymentRules,
    amount: &BigDecimal,
    from: NaiveDate,
    to: NaiveDate,
) -> (BigDecimal, Vec<String>, Option<NaiveDate>) {
    let mut total = BigDecimal::zero();
    let mut rates = Vec::new();
    let mut day = from;
    while day <= to {
        let Some(entry) = rules.rates.at("commercial_rate", day) else {
            return (round(&total), rates, Some(day));
        };
        // The end of this version: its own, else the day before the next.
        let next_start = rules
            .rates
            .entries()
            .iter()
            .filter(|e| e.key == entry.key && e.valid_from > day)
            .map(|e| e.valid_from)
            .min();
        let end = entry
            .valid_to
            .or_else(|| next_start.and_then(|d| d.pred_opt()))
            .unwrap_or(to)
            .min(to);
        let days = (end - day).num_days() + 1;
        total +=
            amount * dec(&entry.value.rate) * BigDecimal::from(days) / BigDecimal::from(36_500);
        if !rates.contains(&entry.value.rate) {
            rates.push(entry.value.rate.clone());
        }
        day = next_day(end);
        if end == to {
            break;
        }
    }
    (round(&total), rates, None)
}

/// The lump sum for a consumer on `amount` (tiers, capped).
pub fn consumer_lump_sum(rule: &ConsumerDamages, amount: &BigDecimal) -> BigDecimal {
    let tier = rule
        .tiers
        .iter()
        .find(|t| t.up_to.as_deref().is_none_or(|up| amount <= &dec(up)))
        .or(rule.tiers.last());
    let Some(tier) = tier else {
        return BigDecimal::zero();
    };
    let above = (amount - dec(&tier.above)).max(BigDecimal::zero());
    let sum = dec(&tier.base) + above * dec(&tier.percent) / BigDecimal::from(100);
    round(&sum.min(dec(&rule.max)))
}

/// The first day of the waiting period of a consumer after his first
/// reminder: the working day after an e-mail, the third working day after
/// a letter (book XIX, art. XIX.2).
pub fn waiting_starts(
    rules: &LatePaymentRules,
    rule: &ConsumerDamages,
    first: FirstReminder,
) -> NaiveDate {
    let n = if first.letter {
        rule.letter_working_days
    } else {
        rule.email_working_days
    };
    rules.working_days_after(first.sent, n)
}

/// An overdue item as the charges need it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item<'a> {
    pub due_date: NaiveDate,
    pub open_amount: &'a BigDecimal,
    pub first: Option<FirstReminder>,
    pub invoiced: Invoiced,
}

/// The charges on an overdue item on `today`, less what was invoiced.
///
/// `clause`: the company's terms contain a damages clause for consumers
/// (without it nothing is charged to a consumer).
pub fn charges(
    rules: &LatePaymentRules,
    debtor: Debtor,
    item: &Item,
    today: NaiveDate,
    clause: bool,
) -> Charges {
    let due_date = item.due_date;
    let open_amount = item.open_amount;
    if due_date >= today || open_amount <= &BigDecimal::zero() {
        return Charges::none();
    }
    let (start, indemnity) = match debtor {
        Debtor::Enterprise => {
            let indemnity = rules
                .indemnity
                .value_at("fixed_indemnity", due_date)
                .map(|i| dec(&i.amount))
                .unwrap_or_default();
            (next_day(due_date), indemnity)
        }
        Debtor::Consumer => {
            let Some(rule) = rules.consumer.value_at("consumer_damages", today) else {
                return Charges::none();
            };
            if !clause {
                return Charges::none();
            }
            let Some(first) = item.first else {
                return Charges::none();
            };
            // The period of `waiting_days` calendar days starts on a
            // working day after the reminder; charges from the day after.
            let start = waiting_starts(rules, rule, first);
            let from = start
                .checked_add_days(Days::new(u64::from(rule.waiting_days)))
                .unwrap_or(start);
            if from > today {
                let mut none = Charges::none();
                none.waiting_until = Some(from);
                return none;
            }
            (from, consumer_lump_sum(rule, open_amount))
        }
    };
    let from = match item.invoiced.interest_until {
        Some(until) => start.max(next_day(until)),
        None => start,
    };
    let (interest, rates, missing) = if from <= today {
        interest(rules, open_amount, from, today)
    } else {
        (BigDecimal::zero(), Vec::new(), None)
    };
    Charges {
        interest_from: (from <= today).then_some(from),
        days: if from <= today {
            (today - from).num_days() + 1
        } else {
            0
        },
        interest,
        indemnity: if item.invoiced.indemnity {
            BigDecimal::zero()
        } else {
            indemnity
        },
        rates,
        rate_missing_from: missing,
        waiting_until: None,
        invoiced_until: item.invoiced.interest_until,
        indemnity_invoiced: item.invoiced.indemnity,
    }
}

/// What a consumer would be charged once the waiting period is over
/// (book XIX: the first reminder states it): the lump sum and the rate.
pub fn consumer_notice(
    rules: &LatePaymentRules,
    open_amount: &BigDecimal,
    today: NaiveDate,
) -> Option<(BigDecimal, String, u32)> {
    let rule = rules.consumer.value_at("consumer_damages", today)?;
    let rate = rules.rates.value_at("commercial_rate", today)?;
    Some((
        consumer_lump_sum(rule, open_amount),
        rate.rate.clone(),
        rule.waiting_days,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::CountryPack;
    use pretty_assertions::assert_eq;

    fn rules() -> &'static LatePaymentRules {
        crate::countries::be::Belgium.late_payment().unwrap()
    }

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn m(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    fn enterprise(due: &str, amount: &str, today: &str, invoiced: Invoiced) -> Charges {
        let amount = m(amount);
        let item = Item {
            due_date: d(due),
            open_amount: &amount,
            first: None,
            invoiced,
        };
        charges(rules(), Debtor::Enterprise, &item, d(today), false)
    }

    /// 1 000 euro, 30 days in the second half of 2024 at 12.5%:
    /// 1000 x 12.5% x 30/365 = 10.27.
    #[test]
    fn interest_between_enterprises_in_one_half_year() {
        let c = enterprise("2024-09-01", "1000", "2024-10-01", Invoiced::default());
        assert_eq!(c.interest_from, Some(d("2024-09-02")));
        assert_eq!(c.days, 30);
        assert_eq!(c.interest, m("10.27"));
        assert_eq!(c.indemnity, m("40"));
        assert_eq!(c.rates, ["12.5"]);
        assert_eq!(c.rate_missing_from, None);
    }

    /// Over a change of half year each part has its own rate: 1 000 euro
    /// from 2 December 2024 to 31 January 2025: 30 days at 12.5% (10.27)
    /// and 31 days at 11.5% (9.77) = 20.04.
    #[test]
    fn interest_follows_the_rate_of_each_half_year() {
        let c = enterprise("2024-12-01", "1000", "2025-01-31", Invoiced::default());
        assert_eq!(c.interest, m("20.04"));
        assert_eq!(c.rates, ["12.5", "11.5"]);
    }

    /// An interest invoice up to 1 October: the next one starts on 2
    /// October, without the indemnity. 1 000 euro, 31 days at 12.5%: 10.62.
    #[test]
    fn what_was_invoiced_is_not_charged_again() {
        let invoiced = Invoiced {
            interest_until: Some(d("2024-10-01")),
            indemnity: true,
        };
        let c = enterprise("2024-09-01", "1000", "2024-11-01", invoiced);
        assert_eq!(c.interest_from, Some(d("2024-10-02")));
        assert_eq!(c.days, 31);
        assert_eq!(c.interest, m("10.62"));
        assert_eq!(c.indemnity, m("0"));
        assert_eq!(c.invoiced_until, Some(d("2024-10-01")));
        assert!(c.indemnity_invoiced);
        // Invoiced up to today: nothing left.
        let c = enterprise("2024-09-01", "1000", "2024-10-01", invoiced);
        assert_eq!(c.total(), m("0"));
        assert_eq!(c.interest_from, None);
    }

    /// After the last half year in the pack the interest stops and says
    /// from when the rate is missing.
    #[test]
    fn an_unknown_rate_is_flagged() {
        let c = enterprise("2026-12-20", "1000", "2027-01-10", Invoiced::default());
        assert_eq!(c.rate_missing_from, Some(d("2027-01-01")));
        // 11 days of December 2026 at 10.5%: 3.16.
        assert_eq!(c.interest, m("3.16"));
    }

    #[test]
    fn nothing_before_the_due_date_passes() {
        let c = enterprise("2026-12-01", "100", "2026-12-01", Invoiced::default());
        assert_eq!(c.total(), m("0"));
        assert_eq!(c.interest_from, None);
    }

    /// Book XIX: up to 150 euro 20 euro; 150.01 to 500: 30 + 10% above
    /// 150; above 500: 65 + 5% above 500, at most 2 000.
    #[test]
    fn the_consumer_lump_sum_by_tiers() {
        let r = rules();
        let rule = r
            .consumer
            .value_at("consumer_damages", d("2026-12-01"))
            .unwrap();
        assert_eq!(consumer_lump_sum(rule, &m("100")), m("20"));
        assert_eq!(consumer_lump_sum(rule, &m("150")), m("20"));
        assert_eq!(consumer_lump_sum(rule, &m("150.01")), m("30"));
        assert_eq!(consumer_lump_sum(rule, &m("400")), m("55"));
        assert_eq!(consumer_lump_sum(rule, &m("500")), m("65"));
        assert_eq!(consumer_lump_sum(rule, &m("1500")), m("115"));
        assert_eq!(consumer_lump_sum(rule, &m("100000")), m("2000"));
    }

    fn consumer(today: &str, first: Option<FirstReminder>, clause: bool) -> Charges {
        let amount = m("400");
        let item = Item {
            due_date: d("2026-10-01"),
            open_amount: &amount,
            first,
            invoiced: Invoiced::default(),
        };
        charges(rules(), Debtor::Consumer, &item, d(today), clause)
    }

    fn reminder(sent: &str, letter: bool) -> Option<FirstReminder> {
        Some(FirstReminder {
            sent: d(sent),
            letter,
        })
    }

    /// A consumer: nothing without a damages clause, nothing without a
    /// first reminder, nothing in the 14 days after it.
    #[test]
    fn a_consumer_pays_nothing_before_the_waiting_period_ends() {
        let first = reminder("2026-10-14", false);
        assert_eq!(consumer("2026-12-01", first, false).total(), m("0"));
        assert_eq!(consumer("2026-12-01", None, true).total(), m("0"));
        // E-mail on Wednesday 14 October: the period runs 15 to 28
        // October.
        let waiting = consumer("2026-10-28", first, true);
        assert_eq!(waiting.total(), m("0"));
        assert_eq!(waiting.waiting_until, Some(d("2026-10-29")));
        let due_now = consumer("2026-10-29", first, true);
        assert_eq!(due_now.interest_from, Some(d("2026-10-29")));
        assert_eq!(due_now.indemnity, m("55"));
        // 1 day at 10.5% on 400: 0.12.
        assert_eq!(due_now.interest, m("0.12"));
    }

    /// The period starts on the third working day after a letter, the
    /// working day after an e-mail: weekends and public holidays skipped.
    #[test]
    fn the_waiting_period_starts_on_a_working_day() {
        let r = rules();
        let rule = r
            .consumer
            .value_at("consumer_damages", d("2026-12-01"))
            .unwrap();
        let starts =
            |sent: &str, letter: bool| waiting_starts(r, rule, reminder(sent, letter).unwrap());
        // A letter on Friday 18 December 2026: Monday 21, Tuesday 22,
        // Wednesday 23.
        assert_eq!(starts("2026-12-18", true), d("2026-12-23"));
        // A letter on Thursday 24 December: Christmas, the weekend, then
        // Monday 28, Tuesday 29, Wednesday 30.
        assert_eq!(starts("2026-12-24", true), d("2026-12-30"));
        // A letter on Thursday 25 March 2027: Friday 26, Easter Monday 29
        // is a holiday, Tuesday 30, Wednesday 31.
        assert_eq!(starts("2027-03-25", true), d("2027-03-31"));
        // An e-mail on Tuesday 10 November 2026: Armistice on the 11th.
        assert_eq!(starts("2026-11-10", false), d("2026-11-12"));
        // An e-mail on a Friday: Monday.
        assert_eq!(starts("2026-12-18", false), d("2026-12-21"));
        // The letter of 18 December: 14 days from 23 December, charges
        // from 6 January.
        assert_eq!(
            consumer("2027-01-05", reminder("2026-12-18", true), true).waiting_until,
            Some(d("2027-01-06"))
        );
    }

    #[test]
    fn the_notice_for_a_consumer() {
        let (lump, rate, days) = consumer_notice(rules(), &m("400"), d("2026-12-01")).unwrap();
        assert_eq!((lump, rate.as_str(), days), (m("55"), "10.5", 14));
    }
}
