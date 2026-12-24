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

//! The Belgian public holidays (wet van 4 januari 1974 betreffende de
//! feestdagen, art. 1): New Year, Easter Monday, Labour Day, Ascension,
//! Whit Monday, the national holiday (21 July), Assumption, All Saints,
//! Armistice (11 November) and Christmas. The movable ones follow Easter
//! (the Gregorian computus). Used for working days, e.g. the waiting
//! period of book XIX for consumers.

use chrono::{Datelike, Days, NaiveDate};

/// Easter Sunday of `year` (Gregorian, the "anonymous" algorithm of
/// Meeus/Jones/Butcher).
pub fn easter(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).unwrap_or(NaiveDate::MIN)
}

/// The public holidays of `year`, in date order.
pub fn public_holidays(year: i32) -> Vec<NaiveDate> {
    let fixed = |month: u32, day: u32| NaiveDate::from_ymd_opt(year, month, day);
    let easter = easter(year);
    let after = |days: u64| easter.checked_add_days(Days::new(days));
    let mut out: Vec<NaiveDate> = [
        fixed(1, 1),
        after(1),
        fixed(5, 1),
        after(39),
        after(50),
        fixed(7, 21),
        fixed(8, 15),
        fixed(11, 1),
        fixed(11, 11),
        fixed(12, 25),
    ]
    .into_iter()
    .flatten()
    .collect();
    out.sort();
    out
}

/// Whether `date` is a Belgian public holiday.
pub fn public_holiday(date: NaiveDate) -> bool {
    public_holidays(date.year()).contains(&date)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn easter_of_known_years() {
        assert_eq!(easter(2024), d("2024-03-31"));
        assert_eq!(easter(2025), d("2025-04-20"));
        assert_eq!(easter(2026), d("2026-04-05"));
        assert_eq!(easter(2027), d("2027-03-28"));
        assert_eq!(easter(2038), d("2038-04-25"));
    }

    /// 2027: Easter Monday 29 March, Ascension 6 May, Whit Monday 17 May.
    #[test]
    fn the_holidays_of_2027() {
        assert_eq!(
            public_holidays(2027),
            [
                "2027-01-01",
                "2027-03-29",
                "2027-05-01",
                "2027-05-06",
                "2027-05-17",
                "2027-07-21",
                "2027-08-15",
                "2027-11-01",
                "2027-11-11",
                "2027-12-25"
            ]
            .map(d)
        );
        assert!(public_holiday(d("2026-12-25")));
        assert!(!public_holiday(d("2026-12-24")));
    }
}
