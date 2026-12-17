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

//! The account balances of a fiscal year and of the year before it.

use crate::common::error::RepositoryResult;
use crate::tenant::annual_accounts::model::FiscalYearRef;
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use chrono::{Days, NaiveDate};
#[cfg(test)]
use mockall::automock;
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool};
use uuid::Uuid;

/// An account with its balance at the start of the year (debit positive)
/// and its movement in the year.
#[derive(Clone, Debug, Default, FromRow, PartialEq)]
pub struct AccountRow {
    pub code: String,
    pub name: String,
    pub reference_code: Option<String>,
    pub before: BigDecimal,
    pub movement: BigDecimal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KvkBooks {
    pub year: FiscalYearRef,
    /// The fiscal year ending the day before, when it is in Obvia.
    pub previous_year: Option<FiscalYearRef>,
    pub accounts: Vec<AccountRow>,
    /// The accounts of the previous fiscal year (for its turnover).
    pub previous_accounts: Vec<AccountRow>,
    /// Entries before the start or an opening balance: not the first
    /// fiscal year of the company.
    pub has_history: bool,
    /// The previous fiscal year is in Obvia and was the company's first
    /// (nothing before it, no opening balance from earlier software).
    pub previous_is_first: bool,
    pub company: String,
    pub kvk_number: Option<String>,
}

#[cfg_attr(test, automock)]
#[async_trait]
pub trait KvkFilingRepository: Send + Sync {
    /// `None` when the fiscal year does not exist.
    async fn books(&self, fiscal_year_id: Uuid) -> RepositoryResult<Option<KvkBooks>>;
}

#[async_trait]
impl KvkFilingRepository for PgPool {
    async fn books(&self, fiscal_year_id: Uuid) -> RepositoryResult<Option<KvkBooks>> {
        let mut conn = self.acquire().await?;
        books_on(&mut conn, fiscal_year_id).await
    }
}

const YEAR: &str = "SELECT id, name, start_date, end_date, status FROM accounting_fiscal_years";

/// Balances by the rule of the annual accounts: before the start, or an
/// opening balance from earlier software; never the opening entries of
/// the year-end closing, which repeat the balances.
async fn accounts_on(
    conn: &mut PgConnection,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<Vec<AccountRow>> {
    Ok(sqlx::query_as::<_, AccountRow>(
        "SELECT a.code, a.name, a.reference_code,
             coalesce(sum(l.debit - l.credit)
                      FILTER (WHERE e.entry_date < $1 OR e.kind = 'opening_balance'), 0)
                 ::NUMERIC(15, 2) AS before,
             coalesce(sum(l.debit - l.credit)
                      FILTER (WHERE e.entry_date >= $1
                              AND e.kind IS DISTINCT FROM 'opening_balance'), 0)
                 ::NUMERIC(15, 2) AS movement
         FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE e.status = 'posted' AND e.entry_date <= $2
           AND e.kind IS DISTINCT FROM 'opening'
         GROUP BY a.code, a.name, a.reference_code
         ORDER BY a.code",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *conn)
    .await?)
}

pub async fn books_on(
    conn: &mut PgConnection,
    fiscal_year_id: Uuid,
) -> RepositoryResult<Option<KvkBooks>> {
    let Some(year) =
        sqlx::query_as::<_, FiscalYearRef>(AssertSqlSafe(format!("{YEAR} WHERE id = $1")))
            .bind(fiscal_year_id)
            .fetch_optional(&mut *conn)
            .await?
    else {
        return Ok(None);
    };
    let day_before = year.start_date - Days::new(1);
    let previous_year =
        sqlx::query_as::<_, FiscalYearRef>(AssertSqlSafe(format!("{YEAR} WHERE end_date = $1")))
            .bind(day_before)
            .fetch_optional(&mut *conn)
            .await?;
    let accounts = accounts_on(conn, year.start_date, year.end_date).await?;
    let previous_accounts = match &previous_year {
        Some(p) => accounts_on(conn, p.start_date, p.end_date).await?,
        None => Vec::new(),
    };
    let (history,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM accounting_entries
                        WHERE status = 'posted'
                          AND (entry_date < $1 OR kind = 'opening_balance'))",
    )
    .bind(year.start_date)
    .fetch_one(&mut *conn)
    .await?;
    let previous_is_first = match &previous_year {
        Some(previous) => {
            let (earlier,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM accounting_entries
                                WHERE status = 'posted'
                                  AND (entry_date < $1
                                       OR (kind = 'opening_balance' AND entry_date < $2)))",
            )
            .bind(previous.start_date)
            .bind(year.start_date)
            .fetch_one(&mut *conn)
            .await?;
            !earlier
        }
        None => false,
    };
    let (company, kvk_number): (String, Option<String>) = sqlx::query_as(
        "SELECT name, nullif(trim(registration_number), '') FROM owner_profile
         ORDER BY created_at LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default();
    Ok(Some(KvkBooks {
        has_history: history || previous_year.is_some(),
        previous_is_first,
        year,
        previous_year,
        accounts,
        previous_accounts,
        company,
        kvk_number,
    }))
}
