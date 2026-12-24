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

use crate::common::error::RepositoryResult;
use crate::tenant::accounting_reports::model::{GeneralLedgerLine, TrialBalanceRow};
use crate::tenant::year_end::ledger::{Balance, balances_until, needs_provisional_opening};
use async_trait::async_trait;
use chrono::NaiveDate;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait AccountingReportsRepository: Send + Sync {
    /// Posted totals per account in a fiscal year, up to `date_to`.
    async fn trial_balance(
        &self,
        fiscal_year_id: Uuid,
        date_to: Option<NaiveDate>,
    ) -> RepositoryResult<Vec<TrialBalanceRow>>;
    /// Posted lines of an account in a fiscal year, in date order.
    async fn general_ledger(
        &self,
        account_id: Uuid,
        fiscal_year_id: Uuid,
    ) -> RepositoryResult<Vec<GeneralLedgerLine>>;
    /// The provisional opening balances of a year without opening entry
    /// (per account and contact), or None when it needs none or they are
    /// all zero.
    async fn provisional_opening(
        &self,
        fiscal_year_id: Uuid,
    ) -> RepositoryResult<Option<Vec<Balance>>>;
}

#[async_trait]
impl AccountingReportsRepository for PgPool {
    async fn trial_balance(
        &self,
        fiscal_year_id: Uuid,
        date_to: Option<NaiveDate>,
    ) -> RepositoryResult<Vec<TrialBalanceRow>> {
        Ok(sqlx::query_as::<_, TrialBalanceRow>(
            "SELECT a.id as account_id, a.code as account_code, a.name as account_name,
                    sum(l.debit)::NUMERIC(15, 2) as debit,
                    sum(l.credit)::NUMERIC(15, 2) as credit,
                    greatest(sum(l.debit) - sum(l.credit), 0)::NUMERIC(15, 2) as balance_debit,
                    greatest(sum(l.credit) - sum(l.debit), 0)::NUMERIC(15, 2) as balance_credit
             FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id
             JOIN accounting_accounts a ON a.id = l.account_id
             WHERE e.status = 'posted'
               AND e.fiscal_year_id = $1
               AND ($2::DATE IS NULL OR e.entry_date <= $2)
             GROUP BY a.id, a.code, a.name
             ORDER BY a.code",
        )
        .bind(fiscal_year_id)
        .bind(date_to)
        .fetch_all(self)
        .await?)
    }

    async fn general_ledger(
        &self,
        account_id: Uuid,
        fiscal_year_id: Uuid,
    ) -> RepositoryResult<Vec<GeneralLedgerLine>> {
        Ok(sqlx::query_as::<_, GeneralLedgerLine>(
            "SELECT e.id as entry_id,
                    j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0') as display_number,
                    e.entry_date as entry_date,
                    coalesce(nullif(l.description, ''), e.description) as description,
                    l.debit as debit,
                    l.credit as credit,
                    sum(l.debit - l.credit) OVER (
                        ORDER BY e.entry_date, j.code, e.number, l.line_no
                    )::NUMERIC(15, 2) as running_balance
             FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id
             JOIN accounting_journals j ON j.id = e.journal_id
             JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
             WHERE e.status = 'posted' AND l.account_id = $1 AND e.fiscal_year_id = $2
             ORDER BY e.entry_date, j.code, e.number, l.line_no",
        )
        .bind(account_id)
        .bind(fiscal_year_id)
        .fetch_all(self)
        .await?)
    }

    async fn provisional_opening(
        &self,
        fiscal_year_id: Uuid,
    ) -> RepositoryResult<Option<Vec<Balance>>> {
        let mut tx = self.begin().await?;
        let start: NaiveDate =
            sqlx::query_scalar("SELECT start_date FROM accounting_fiscal_years WHERE id = $1")
                .bind(fiscal_year_id)
                .fetch_one(&mut *tx)
                .await?;
        if !needs_provisional_opening(&mut tx, fiscal_year_id, start).await? {
            return Ok(None);
        }
        let Some(until) = start.pred_opt() else {
            return Ok(None);
        };
        let balances = balances_until(&mut tx, until, start).await?;
        tx.commit().await?;
        // Nothing carried over (e.g. only results that net to zero): no
        // provisional opening to flag.
        Ok((!balances.is_empty()).then_some(balances))
    }
}
