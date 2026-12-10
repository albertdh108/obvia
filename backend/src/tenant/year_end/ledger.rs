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

//! Balances carried over the years. The opening entries of the year-end
//! closing repeat the balances of the year before, so they are left out and
//! the balances are summed from the first entry; the opening balance from
//! earlier software is the start and counts. Results (classes 6 and 7) of
//! the years before `results_from` that were not allocated are added to the
//! carried-forward account, as the opening entry of the next year would.

use crate::common::error::RepositoryResult;
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

/// A balance of an account (and contact): debit minus credit.
#[derive(Clone, Debug, PartialEq, FromRow, Serialize)]
pub struct Balance {
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub customer_id: Option<Uuid>,
    pub contact_name: Option<String>,
    pub amount: BigDecimal,
}

/// The carried-forward account: the setting, else account 14 of the chart;
/// only when it can be booked on (postable and active).
pub async fn carried_forward_account(
    conn: &mut PgConnection,
) -> RepositoryResult<Option<(Uuid, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT a.id, a.code, a.name FROM accounting_accounts a
         WHERE a.id = coalesce((SELECT carried_forward_account_id FROM invoicing_settings
                                ORDER BY id LIMIT 1),
                               (SELECT id FROM accounting_accounts
                                WHERE code = '14' AND allows_posting AND is_active))
           AND a.allows_posting AND a.is_active",
    )
    .fetch_optional(&mut *conn)
    .await?)
}

/// Balances of the classes 0 to 5 per account and contact up to `until`,
/// with the unallocated results dated before `results_from` on the
/// carried-forward account (when there is one). Zero balances are left out.
/// The allocation entries from `results_from` on are left out too: the
/// balances are those before the allocation of that year (also once the
/// year is closed).
pub async fn balances_until(
    conn: &mut PgConnection,
    until: NaiveDate,
    results_from: NaiveDate,
) -> RepositoryResult<Vec<Balance>> {
    let carried = carried_forward_account(conn).await?.map(|(id, _, _)| id);
    Ok(sqlx::query_as::<_, Balance>(
        "WITH moves AS (
             SELECT CASE WHEN left(a.code, 1) IN ('6', '7') THEN $3 ELSE l.account_id END
                        AS account_id,
                    CASE WHEN left(a.code, 1) IN ('6', '7') THEN NULL ELSE l.customer_id END
                        AS customer_id,
                    l.debit - l.credit AS amount
             FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id
             JOIN accounting_accounts a ON a.id = l.account_id
             WHERE e.status = 'posted' AND e.entry_date <= $1
               AND e.kind IS DISTINCT FROM 'opening'
               AND NOT (e.kind IS NOT DISTINCT FROM 'allocation' AND e.entry_date >= $2)
               AND (left(a.code, 1) BETWEEN '0' AND '5'
                    OR (left(a.code, 1) IN ('6', '7') AND e.entry_date < $2 AND $3::UUID IS NOT NULL))
         )
         SELECT m.account_id, a.code AS account_code, a.name AS account_name, m.customer_id,
                c.name AS contact_name, sum(m.amount)::NUMERIC(15, 2) AS amount
         FROM moves m
         JOIN accounting_accounts a ON a.id = m.account_id
         LEFT JOIN customers c ON c.id = m.customer_id
         GROUP BY m.account_id, a.code, a.name, m.customer_id, c.name
         HAVING sum(m.amount) <> 0
         ORDER BY a.code, c.name NULLS FIRST, m.customer_id",
    )
    .bind(until)
    .bind(results_from)
    .bind(carried)
    .fetch_all(&mut *conn)
    .await?)
}

/// Whether the year needs provisional opening balances: it has no opening
/// entry (nor opening balance) while something was posted before it.
pub async fn needs_provisional_opening(
    conn: &mut PgConnection,
    fiscal_year_id: Uuid,
    start_date: NaiveDate,
) -> RepositoryResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM accounting_entries
                            WHERE fiscal_year_id = $1 AND status = 'posted'
                              AND kind IN ('opening', 'opening_balance'))
            AND EXISTS (SELECT 1 FROM accounting_entries
                        WHERE status = 'posted' AND entry_date < $2)",
    )
    .bind(fiscal_year_id)
    .bind(start_date)
    .fetch_one(&mut *conn)
    .await?)
}
