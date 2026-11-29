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

use crate::common::AppStateInterface;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::AccountingServiceResult;
use crate::tenant::accounting_reports::model::{
    GeneralLedger, GeneralLedgerLine, TrialBalance, TrialBalanceRow,
};
use crate::tenant::journal_entries::rules::totals;
use chrono::NaiveDate;
use uuid::Uuid;

/// Adds the totals to the rows of a trial balance.
pub fn trial_balance_totals(
    fiscal_year_id: Uuid,
    fiscal_year_name: String,
    date_to: Option<NaiveDate>,
    rows: Vec<TrialBalanceRow>,
) -> TrialBalance {
    let (total_debit, total_credit) = totals(rows.iter().map(|r| (&r.debit, &r.credit)));
    let (total_balance_debit, total_balance_credit) =
        totals(rows.iter().map(|r| (&r.balance_debit, &r.balance_credit)));
    TrialBalance {
        fiscal_year_id,
        fiscal_year_name,
        date_to,
        rows,
        total_debit,
        total_credit,
        total_balance_debit,
        total_balance_credit,
    }
}

pub trait AccountingReportsService {
    fn trial_balance(
        &self,
        fiscal_year_id: Uuid,
        date_to: Option<NaiveDate>,
    ) -> impl Future<Output = AccountingServiceResult<TrialBalance>> + Send;
    fn general_ledger(
        &self,
        account_id: Uuid,
        fiscal_year_id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<GeneralLedger>> + Send;
}

impl<'a, T> AccountingReportsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn trial_balance(
        &self,
        fiscal_year_id: Uuid,
        date_to: Option<NaiveDate>,
    ) -> AccountingServiceResult<TrialBalance> {
        let tenant = self.active_tenant()?;
        let year = self
            .module()
            .fiscal_years_repo(tenant)?
            .get_by_id(fiscal_year_id)
            .await?;
        let rows = self
            .module()
            .accounting_reports_repo(tenant)?
            .trial_balance(fiscal_year_id, date_to)
            .await?;
        Ok(trial_balance_totals(year.id, year.name, date_to, rows))
    }

    async fn general_ledger(
        &self,
        account_id: Uuid,
        fiscal_year_id: Uuid,
    ) -> AccountingServiceResult<GeneralLedger> {
        let tenant = self.active_tenant()?;
        let year = self
            .module()
            .fiscal_years_repo(tenant)?
            .get_by_id(fiscal_year_id)
            .await?;
        let account = self
            .module()
            .accounts_repo(tenant)?
            .get_by_id(account_id)
            .await?;
        let lines: Vec<GeneralLedgerLine> = self
            .module()
            .accounting_reports_repo(tenant)?
            .general_ledger(account_id, fiscal_year_id)
            .await?;
        let (total_debit, total_credit) = totals(lines.iter().map(|l| (&l.debit, &l.credit)));
        let closing_balance = (&total_debit - &total_credit).with_scale(2);
        Ok(GeneralLedger {
            account_id: account.id,
            account_code: account.code,
            account_name: account.name,
            fiscal_year_id: year.id,
            fiscal_year_name: year.name,
            lines,
            total_debit,
            total_credit,
            closing_balance,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn row(code: &str, debit: &str, credit: &str) -> TrialBalanceRow {
        let d = |v: &str| BigDecimal::from_str(v).unwrap();
        let balance = d(debit) - d(credit);
        let zero = BigDecimal::from(0);
        TrialBalanceRow {
            account_id: Uuid::now_v7(),
            account_code: code.to_string(),
            account_name: code.to_string(),
            debit: d(debit),
            credit: d(credit),
            balance_debit: if balance > zero {
                balance.clone()
            } else {
                zero.clone()
            },
            balance_credit: if balance < zero { -balance } else { zero },
        }
    }

    #[test]
    fn test_trial_balance_totals() {
        let report = trial_balance_totals(
            Uuid::now_v7(),
            "2027".to_string(),
            None,
            vec![
                row("400000", "121.00", "0.00"),
                row("451000", "0.00", "21.00"),
                row("700000", "0.00", "100.00"),
            ],
        );
        assert_eq!(report.total_debit.to_string(), "121.00");
        assert_eq!(report.total_credit.to_string(), "121.00");
        assert_eq!(report.total_balance_debit.to_string(), "121.00");
        assert_eq!(report.total_balance_credit.to_string(), "121.00");
    }
}
