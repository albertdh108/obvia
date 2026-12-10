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

//! The VAT period lock: after a return is closed nothing is posted, made
//! final or imported with a date on or before `vat_locked_until`. The
//! database refuses postings itself (trigger `accounting_entries_vat_lock`,
//! SQLSTATE OBV01); the checks here give the same refusal earlier, for
//! imports that only create drafts.

use crate::common::error::{RepositoryError, RepositoryResult};
use chrono::NaiveDate;
use sqlx::PgConnection;

pub const PERIOD_LOCKED: &str =
    "Ez a dátum egy lezárt áfaidőszakba esik; javítsa egy későbbi bevallásban";

/// A late purchase document would be booked on the first open day, and
/// there is no open fiscal year for that day.
pub const LATE_BOOKING_NO_FISCAL_YEAR: &str = "A bizonylat dátuma egy lezárt áfaidőszakba esik, ezért a következő nyitott napon kerülne könyvelésre, de arra a napra nincs nyitott üzleti év";

/// The SQLSTATE the lock triggers raise.
pub const LOCKED_SQLSTATE: &str = "OBV01";

/// The lock date, read with a share lock on the settings row: a posting or
/// import that checked the date and a closing (which updates the row) wait
/// for each other, so nothing slips into a period while it is closed.
pub async fn locked_until(conn: &mut PgConnection) -> RepositoryResult<Option<NaiveDate>> {
    Ok(sqlx::query_scalar::<_, Option<NaiveDate>>(
        "SELECT vat_locked_until FROM invoicing_settings ORDER BY id LIMIT 1 FOR SHARE",
    )
    .fetch_optional(&mut *conn)
    .await?
    .flatten())
}

/// Whether `date` falls in a closed VAT period.
pub fn is_locked(locked_until: Option<NaiveDate>, date: NaiveDate) -> bool {
    locked_until.is_some_and(|until| date <= until)
}

/// The date a purchase document dated `invoice_date` is booked on: its own
/// date, or the first day after the lock when it falls in a closed period.
pub fn booking_date(locked_until: Option<NaiveDate>, invoice_date: NaiveDate) -> NaiveDate {
    match locked_until {
        Some(until) if invoice_date <= until => until.succ_opt().unwrap_or(invoice_date),
        _ => invoice_date,
    }
}

/// Refuses `date` when it falls in a closed VAT period.
pub async fn ensure_open(conn: &mut PgConnection, date: NaiveDate) -> RepositoryResult<()> {
    if is_locked(locked_until(conn).await?, date) {
        return Err(RepositoryError::VatRule(PERIOD_LOCKED));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_locked() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert!(!is_locked(None, d("2026-01-01")));
        assert!(is_locked(Some(d("2026-03-31")), d("2026-03-31")));
        assert!(!is_locked(Some(d("2026-03-31")), d("2026-04-01")));
        assert_eq!(booking_date(None, d("2026-02-10")), d("2026-02-10"));
        assert_eq!(
            booking_date(Some(d("2026-03-31")), d("2026-02-10")),
            d("2026-04-01")
        );
        assert_eq!(
            booking_date(Some(d("2026-03-31")), d("2026-04-02")),
            d("2026-04-02")
        );
    }
}
