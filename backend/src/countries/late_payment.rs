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

//! The rules of a country on late payment, as dated data
//! (`countries/<cc>/late_payment.json`): the interest rate between
//! enterprises per period, the fixed indemnity per invoice and the limits
//! for consumers. The follow-up (`tenant::followup::interest`) computes
//! with them; a country without them gets no interest lines.

use crate::countries::dated::DatedList;
use serde::Deserialize;

/// The interest rate for late payment between enterprises, in percent per
/// year.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rate {
    pub rate: String,
}

/// A fixed amount per late invoice.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Indemnity {
    pub amount: String,
}

/// One tier of the lump sum for consumers: `base` plus `percent` of the
/// part above `above`, for a debt up to `up_to` (none: no upper end).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tier {
    #[serde(default)]
    pub up_to: Option<String>,
    pub base: String,
    pub percent: String,
    pub above: String,
}

/// What may be charged to a consumer, after a free first reminder and a
/// waiting period.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ConsumerDamages {
    /// Calendar days after the first reminder before anything is charged.
    pub waiting_days: u32,
    /// The waiting period starts on this working day after an e-mail
    /// (1: the next working day) ...
    pub email_working_days: u32,
    /// ... and on this working day after a letter (3: the third).
    pub letter_working_days: u32,
    pub tiers: Vec<Tier>,
    pub max: String,
}

/// The late-payment rules of a country.
pub struct LatePaymentRules {
    pub rates: DatedList<Rate>,
    pub indemnity: DatedList<Indemnity>,
    pub consumer: DatedList<ConsumerDamages>,
    /// The public holidays of the country (for working days); the pack
    /// sets it, none by default.
    pub public_holiday: fn(chrono::NaiveDate) -> bool,
}

impl LatePaymentRules {
    /// A working day: not a Saturday, Sunday or public holiday.
    pub fn working_day(&self, date: chrono::NaiveDate) -> bool {
        use chrono::Datelike;
        !matches!(date.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun)
            && !(self.public_holiday)(date)
    }

    /// The `n`-th working day after `date` (`n` = 0: `date` itself).
    pub fn working_days_after(&self, date: chrono::NaiveDate, n: u32) -> chrono::NaiveDate {
        let mut day = date;
        let mut left = n;
        while left > 0 {
            let Some(next) = day.succ_opt() else {
                return day;
            };
            day = next;
            if self.working_day(day) {
                left -= 1;
            }
        }
        day
    }
}

impl LatePaymentRules {
    /// The rules from the JSON text of a `late_payment.json`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let list = |name: &str| json.get(name).cloned().unwrap_or_default().to_string();
        Ok(LatePaymentRules {
            rates: DatedList::parse(&list("commercial_rates")).map_err(|e| e.join("; "))?,
            indemnity: DatedList::parse(&list("fixed_indemnity")).map_err(|e| e.join("; "))?,
            consumer: DatedList::parse(&list("consumer_damages")).map_err(|e| e.join("; "))?,
            public_holiday: |_| false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_belgian_rules_parse() {
        let rules =
            LatePaymentRules::parse(include_str!("../../../countries/be/late_payment.json"))
                .unwrap();
        let on = |d: &str| d.parse().unwrap();
        assert_eq!(
            rules
                .rates
                .value_at("commercial_rate", on("2024-03-01"))
                .unwrap()
                .rate,
            "12.5"
        );
        assert_eq!(
            rules
                .indemnity
                .value_at("fixed_indemnity", on("2026-12-01"))
                .unwrap()
                .amount,
            "40"
        );
        let consumer = rules
            .consumer
            .value_at("consumer_damages", on("2026-12-01"))
            .unwrap();
        assert_eq!(consumer.waiting_days, 14);
        assert_eq!(consumer.tiers.len(), 3);
        assert!(
            rules
                .consumer
                .value_at("consumer_damages", on("2023-08-31"))
                .is_none()
        );
    }
}
