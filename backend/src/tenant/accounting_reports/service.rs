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
use crate::tenant::year_end::ledger::Balance;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Debit and credit of a signed amount (debit positive).
fn split(amount: &BigDecimal) -> (BigDecimal, BigDecimal) {
    let zero = BigDecimal::zero().with_scale(2);
    if amount > &zero {
        (amount.with_scale(2), zero)
    } else {
        (zero, (-amount).with_scale(2))
    }
}

/// Adds the provisional opening balances (summed per account) to the rows:
/// as opening_debit/opening_credit and in debit, credit and the balance.
pub fn with_opening(rows: Vec<TrialBalanceRow>, opening: &[Balance]) -> Vec<TrialBalanceRow> {
    let mut by_code: BTreeMap<String, TrialBalanceRow> = rows
        .into_iter()
        .map(|r| (r.account_code.clone(), r))
        .collect();
    let mut per_account: BTreeMap<String, (&Balance, BigDecimal)> = BTreeMap::new();
    for balance in opening {
        per_account
            .entry(balance.account_code.clone())
            .or_insert((balance, BigDecimal::zero()))
            .1 += &balance.amount;
    }
    for (code, (balance, amount)) in per_account {
        if amount.is_zero() {
            continue;
        }
        let zero = BigDecimal::zero().with_scale(2);
        let row = by_code.entry(code).or_insert_with(|| TrialBalanceRow {
            account_id: balance.account_id,
            account_code: balance.account_code.clone(),
            account_name: balance.account_name.clone(),
            debit: zero.clone(),
            credit: zero.clone(),
            balance_debit: zero.clone(),
            balance_credit: zero.clone(),
            opening_debit: zero.clone(),
            opening_credit: zero.clone(),
        });
        let (debit, credit) = split(&amount);
        row.debit = (&row.debit + &debit).with_scale(2);
        row.credit = (&row.credit + &credit).with_scale(2);
        row.opening_debit = debit;
        row.opening_credit = credit;
        let (balance_debit, balance_credit) = split(&(&row.debit - &row.credit));
        row.balance_debit = balance_debit;
        row.balance_credit = balance_credit;
    }
    by_code.into_values().collect()
}

/// Adds the totals to the rows of a trial balance.
pub fn trial_balance_totals(
    fiscal_year_id: Uuid,
    fiscal_year_name: String,
    date_to: Option<NaiveDate>,
    opening_provisional: bool,
    rows: Vec<TrialBalanceRow>,
) -> TrialBalance {
    let (total_debit, total_credit) = totals(rows.iter().map(|r| (&r.debit, &r.credit)));
    let (total_balance_debit, total_balance_credit) =
        totals(rows.iter().map(|r| (&r.balance_debit, &r.balance_credit)));
    TrialBalance {
        fiscal_year_id,
        fiscal_year_name,
        date_to,
        opening_provisional,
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
        let repo = self.module().accounting_reports_repo(tenant)?;
        let rows = repo.trial_balance(fiscal_year_id, date_to).await?;
        let opening = repo.provisional_opening(fiscal_year_id).await?;
        let rows = match &opening {
            Some(balances) => with_opening(rows, balances),
            None => rows,
        };
        Ok(trial_balance_totals(
            year.id,
            year.name,
            date_to,
            opening.is_some(),
            rows,
        ))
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
        let repo = self.module().accounting_reports_repo(tenant)?;
        let mut lines: Vec<GeneralLedgerLine> =
            repo.general_ledger(account_id, fiscal_year_id).await?;
        let opening = repo.provisional_opening(fiscal_year_id).await?;
        let opening_balance: BigDecimal = opening
            .iter()
            .flatten()
            .filter(|b| b.account_id == account_id)
            .map(|b| &b.amount)
            .sum::<BigDecimal>()
            .with_scale(2);
        for line in &mut lines {
            line.running_balance = (&line.running_balance + &opening_balance).with_scale(2);
        }
        let (total_debit, total_credit) = totals(lines.iter().map(|l| (&l.debit, &l.credit)));
        let closing_balance = (&opening_balance + &total_debit - &total_credit).with_scale(2);
        Ok(GeneralLedger {
            account_id: account.id,
            account_code: account.code,
            account_name: account.name,
            fiscal_year_id: year.id,
            fiscal_year_name: year.name,
            opening_provisional: opening.is_some(),
            opening_balance,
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
            balance_credit: if balance < zero {
                -balance
            } else {
                zero.clone()
            },
            opening_debit: zero.clone(),
            opening_credit: zero,
        }
    }

    #[test]
    fn test_trial_balance_totals() {
        let report = trial_balance_totals(
            Uuid::now_v7(),
            "2027".to_string(),
            None,
            false,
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

    fn opening(code: &str, contact: u128, amount: &str) -> Balance {
        Balance {
            account_id: Uuid::from_u128(code.parse().unwrap()),
            account_code: code.to_string(),
            account_name: code.to_string(),
            customer_id: (contact > 0).then(|| Uuid::from_u128(contact)),
            contact_name: None,
            amount: BigDecimal::from_str(amount).unwrap(),
        }
    }

    #[test]
    fn provisional_opening_joins_the_rows() {
        let rows = with_opening(
            vec![
                row("400000", "121.00", "0.00"),
                row("550000", "0.00", "121.00"),
            ],
            &[
                opening("400000", 1, "50.00"),
                opening("400000", 2, "-20.00"),
                opening("14", 0, "-30.00"),
            ],
        );
        let codes: Vec<&str> = rows.iter().map(|r| r.account_code.as_str()).collect();
        assert_eq!(codes, vec!["14", "400000", "550000"]);
        let report = trial_balance_totals(Uuid::now_v7(), "2028".into(), None, true, rows);
        let r = &report.rows[1];
        assert_eq!(r.opening_debit.to_string(), "30.00");
        assert_eq!(r.debit.to_string(), "151.00");
        assert_eq!(r.balance_debit.to_string(), "151.00");
        let r = &report.rows[0];
        assert_eq!(r.opening_credit.to_string(), "30.00");
        assert_eq!(r.balance_credit.to_string(), "30.00");
        assert_eq!(report.total_debit, report.total_credit);
        assert_eq!(report.total_debit.to_string(), "151.00");
    }
}
