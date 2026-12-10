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

//! Periods and the database reads shared by the returns and listings: the
//! grid sums of a period, the declarant and the period of a file.

use crate::common::error::RepositoryResult;
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::sales::document::seller_copy;
use crate::tenant::vat_return::xml::{Declarant, Period};
use bigdecimal::BigDecimal;
use chrono::{Datelike, Months, NaiveDate};
use serde_json::Value;
use sqlx::PgConnection;
use std::collections::BTreeMap;

/// The last day of the month or quarter that starts on `start`; None when
/// `start` does not begin such a period.
pub fn period_end(start: NaiveDate, quarterly: bool) -> Option<NaiveDate> {
    if start.day() != 1 || (quarterly && !(start.month() - 1).is_multiple_of(3)) {
        return None;
    }
    let months = if quarterly { 3 } else { 1 };
    start.checked_add_months(Months::new(months))?.pred_opt()
}

/// The first day of the month or quarter that contains `date`.
pub fn period_start_of(date: NaiveDate, quarterly: bool) -> NaiveDate {
    let month = if quarterly {
        (date.month() - 1) / 3 * 3 + 1
    } else {
        date.month()
    };
    NaiveDate::from_ymd_opt(date.year(), month, 1).unwrap_or(date)
}

/// The Intervat period of a whole month or quarter.
pub fn file_period(start: NaiveDate, end: NaiveDate) -> Option<Period> {
    if period_end(start, false) == Some(end) {
        Some(Period::Month(start.month(), start.year()))
    } else if period_end(start, true) == Some(end) {
        Some(Period::Quarter((start.month() - 1) / 3 + 1, start.year()))
    } else {
        None
    }
}

/// Sum per stored grid code of the posted entries dated in the period.
pub async fn grid_sums(
    conn: &mut PgConnection,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<BTreeMap<String, BigDecimal>> {
    let rows: Vec<(String, BigDecimal)> = sqlx::query_as(
        "SELECT g.grid, sum(g.amount) FROM accounting_line_vat_grids g
         JOIN accounting_entry_lines l ON l.id = g.line_id
         JOIN accounting_entries e ON e.id = l.entry_id
         WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
         GROUP BY g.grid",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The company as declarant, from the owner profile (as on invoices).
pub async fn declarant_on(conn: &mut PgConnection) -> RepositoryResult<Declarant> {
    let settings = settings_on(conn).await?;
    let seller = seller_copy(conn, &settings).await?;
    let text = |pointer: &str| {
        seller
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let street = [
        text("/address_parts/street"),
        text("/address_parts/additional"),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    Ok(Declarant {
        vat_number: text("/vat_number"),
        name: text("/name"),
        street,
        post_code: text("/address_parts/postal_code"),
        city: text("/address_parts/city"),
        country_code: text("/address_parts/country_code"),
        email: text("/email"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn test_periods() {
        assert_eq!(period_end(d("2027-01-01"), true), Some(d("2027-03-31")));
        assert_eq!(period_end(d("2027-10-01"), true), Some(d("2027-12-31")));
        assert_eq!(period_end(d("2027-02-01"), true), None);
        assert_eq!(period_end(d("2027-02-01"), false), Some(d("2027-02-28")));
        assert_eq!(period_end(d("2027-02-02"), false), None);
        assert_eq!(period_start_of(d("2027-05-17"), true), d("2027-04-01"));
        assert_eq!(period_start_of(d("2027-05-17"), false), d("2027-05-01"));
        assert_eq!(
            file_period(d("2027-04-01"), d("2027-06-30")),
            Some(Period::Quarter(2, 2027))
        );
        assert_eq!(
            file_period(d("2027-12-01"), d("2027-12-31")),
            Some(Period::Month(12, 2027))
        );
        assert_eq!(file_period(d("2027-04-01"), d("2027-05-15")), None);
    }
}
