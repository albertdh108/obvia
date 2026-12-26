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
use crate::common::i18n::tr_format;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryLineInput, JournalEntryUserInput,
};
use crate::tenant::journal_entries::model::JournalEntry;
use crate::tenant::journal_entries::repository::{insert_lines, number_and_post};
use crate::tenant::year_end::ledger::{balances_until, carried_forward_account};
use crate::tenant::year_end::model::{
    AccountRef, AllocationAccounts, CheckCounts, NextYearRef, PlanLine, ResultAccounts,
    YearEndState, YearRef,
};
use crate::tenant::year_end::rules::{Allocation, blocks, checks, plan};
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const ALLOCATION_DESCRIPTION: &str = "Eredményfelosztás {0}";
pub const OPENING_DESCRIPTION: &str = "Nyitó tétel {0}";

#[derive(Clone, Debug, PartialEq)]
pub enum CloseOutcome {
    Closed {
        allocation_entry_id: Option<Uuid>,
        opening_entry_id: Option<Uuid>,
    },
    /// The fiscal year changed since the preview.
    Changed,
    /// A check with level error (their codes).
    Blocked(Vec<String>),
    /// The allocation cannot be booked (translated messages).
    Invalid(Vec<String>),
    /// The result to allocate is not the one the screen showed.
    ResultChanged,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait YearEndRepository: Send + Sync {
    async fn state(&self, fiscal_year_id: Uuid) -> RepositoryResult<YearEndState>;
    async fn close(
        &self,
        fiscal_year_id: Uuid,
        updated_at: DateTime<Utc>,
        result_to_allocate: BigDecimal,
        allocation: Allocation,
        sub: Uuid,
    ) -> RepositoryResult<CloseOutcome>;
}

/// A postable, active account by id.
async fn account_by_id(
    conn: &mut PgConnection,
    id: Option<Uuid>,
) -> RepositoryResult<Option<AccountRef>> {
    let Some(id) = id else { return Ok(None) };
    Ok(sqlx::query_as::<_, AccountRef>(
        "SELECT id, code, name FROM accounting_accounts
         WHERE id = $1 AND allows_posting AND is_active",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// The first postable, active account among the codes, in their order.
async fn account_by_codes(
    conn: &mut PgConnection,
    codes: &[&str],
) -> RepositoryResult<Option<AccountRef>> {
    let codes: Vec<String> = codes.iter().map(|c| c.to_string()).collect();
    Ok(sqlx::query_as::<_, AccountRef>(
        "SELECT id, code, name FROM accounting_accounts
         WHERE code = ANY($1) AND allows_posting AND is_active
         ORDER BY array_position($1, code::TEXT) LIMIT 1",
    )
    .bind(&codes)
    .fetch_optional(&mut *conn)
    .await?)
}

/// The setting, else the account of the chart with one of the codes.
async fn setting_or_code(
    conn: &mut PgConnection,
    setting: Option<Uuid>,
    codes: &[&str],
) -> RepositoryResult<Option<AccountRef>> {
    match setting {
        Some(id) => account_by_id(conn, Some(id)).await,
        None => account_by_codes(conn, codes).await,
    }
}

#[derive(sqlx::FromRow)]
struct YearEndSettings {
    closing_journal_id: Option<Uuid>,
    opening_journal_id: Option<Uuid>,
    legal_reserve_account_id: Option<Uuid>,
    other_reserves_account_id: Option<Uuid>,
    dividend_account_id: Option<Uuid>,
    directors_account_id: Option<Uuid>,
    employees_account_id: Option<Uuid>,
    other_beneficiaries_account_id: Option<Uuid>,
    suspense_account_id: Option<Uuid>,
    vat_locked_until: Option<NaiveDate>,
}

async fn count(
    conn: &mut PgConnection,
    sql: &'static str,
    year: &YearRef,
) -> RepositoryResult<i64> {
    Ok(sqlx::query_scalar(sql)
        .bind(year.id)
        .bind(year.start_date)
        .bind(year.end_date)
        .fetch_one(&mut *conn)
        .await?)
}

/// Everything about the closing of a fiscal year, read on one connection.
pub async fn state_on(
    conn: &mut PgConnection,
    fiscal_year_id: Uuid,
) -> RepositoryResult<YearEndState> {
    let fiscal_year = sqlx::query_as::<_, YearRef>(
        "SELECT id, name, start_date, end_date, status, updated_at
         FROM accounting_fiscal_years WHERE id = $1",
    )
    .bind(fiscal_year_id)
    .fetch_one(&mut *conn)
    .await?;
    let next_fiscal_year = sqlx::query_as::<_, NextYearRef>(
        "SELECT id, name, start_date FROM accounting_fiscal_years
         WHERE start_date > $1 AND status = 'open' ORDER BY start_date LIMIT 1",
    )
    .bind(fiscal_year.end_date)
    .fetch_optional(&mut *conn)
    .await?;
    let settings = sqlx::query_as::<_, YearEndSettings>(
        "SELECT closing_journal_id, opening_journal_id, legal_reserve_account_id,
             other_reserves_account_id, dividend_account_id, directors_account_id,
             employees_account_id, other_beneficiaries_account_id, suspense_account_id,
             vat_locked_until
         FROM invoicing_settings ORDER BY id LIMIT 1",
    )
    .fetch_one(&mut *conn)
    .await?;

    let closing_journal_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounting_journals
         WHERE journal_type = 'miscellaneous' AND is_active AND ($1::UUID IS NULL OR id = $1)
         ORDER BY (code IN ('DIV', 'OD', 'MISC')) DESC, code LIMIT 1",
    )
    .bind(settings.closing_journal_id)
    .fetch_optional(&mut *conn)
    .await?;
    let opening_journal_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounting_journals
         WHERE journal_type = 'opening' AND is_active AND ($1::UUID IS NULL OR id = $1)
         ORDER BY code LIMIT 1",
    )
    .bind(settings.opening_journal_id)
    .fetch_optional(&mut *conn)
    .await?;

    let carried_forward = carried_forward_account(conn)
        .await?
        .map(|(id, code, name)| AccountRef { id, code, name });
    let accounts = AllocationAccounts {
        carried_forward,
        legal_reserve: setting_or_code(conn, settings.legal_reserve_account_id, &["130"]).await?,
        other_reserves: setting_or_code(conn, settings.other_reserves_account_id, &["133"]).await?,
        contribution: account_by_codes(conn, &["110", "100"]).await?,
        dividend: setting_or_code(conn, settings.dividend_account_id, &["471"]).await?,
        directors: setting_or_code(conn, settings.directors_account_id, &["472"]).await?,
        employees: setting_or_code(conn, settings.employees_account_id, &["473"]).await?,
        other_beneficiaries: setting_or_code(
            conn,
            settings.other_beneficiaries_account_id,
            &["473"],
        )
        .await?,
        partners_contribution: account_by_codes(conn, &["416"]).await?,
    };
    let result_accounts = ResultAccounts {
        loss_brought_forward: account_by_codes(conn, &["690"]).await?,
        profit_brought_forward: account_by_codes(conn, &["790"]).await?,
        contribution_addition: account_by_codes(conn, &["691"]).await?,
        contribution_withdrawal: account_by_codes(conn, &["791"]).await?,
        legal_reserve_addition: account_by_codes(conn, &["6920", "692"]).await?,
        other_reserves_addition: account_by_codes(conn, &["6921", "692"]).await?,
        reserves_withdrawal: account_by_codes(conn, &["792"]).await?,
        profit_to_carry: account_by_codes(conn, &["693"]).await?,
        loss_to_carry: account_by_codes(conn, &["793"]).await?,
        dividend: account_by_codes(conn, &["694"]).await?,
        directors: account_by_codes(conn, &["695"]).await?,
        employees: account_by_codes(conn, &["696"]).await?,
        other_beneficiaries: account_by_codes(conn, &["697"]).await?,
        partners_contribution: account_by_codes(conn, &["794"]).await?,
    };

    let result_of_year: BigDecimal = sqlx::query_scalar(
        "SELECT coalesce(sum(l.credit - l.debit), 0)::NUMERIC(15, 2)
         FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
           AND left(a.code, 1) IN ('6', '7') AND left(a.code, 2) NOT IN ('69', '79')",
    )
    .bind(fiscal_year.start_date)
    .bind(fiscal_year.end_date)
    .fetch_one(&mut *conn)
    .await?;
    let balances = balances_until(conn, fiscal_year.end_date, fiscal_year.start_date).await?;
    let carried_forward = match &accounts.carried_forward {
        Some(account) => -balances
            .iter()
            .filter(|b| b.account_id == account.id)
            .map(|b| b.amount.clone())
            .sum::<BigDecimal>(),
        None => BigDecimal::zero(),
    }
    .with_scale(2);

    let counts = CheckCounts {
        previous_open: count(
            conn,
            "SELECT count(*) FROM accounting_fiscal_years
             WHERE id <> $1 AND end_date < $2 AND status = 'open' AND $3 IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        draft_entries: count(
            conn,
            "SELECT count(*) FROM accounting_entries
             WHERE status = 'draft' AND (fiscal_year_id = $1 OR entry_date BETWEEN $2 AND $3)",
            &fiscal_year,
        )
        .await?,
        draft_sales: count(
            conn,
            "SELECT count(*) FROM invoices
             WHERE status = 'draft' AND invoice_date BETWEEN $2 AND $3 AND $1 IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        draft_purchases: count(
            conn,
            "SELECT count(*) FROM purchase_invoices
             WHERE status = 'draft' AND invoice_date BETWEEN $2 AND $3 AND $1 IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        draft_bank_statements: count(
            conn,
            "SELECT count(*) FROM bank_statements
             WHERE status = 'draft' AND old_balance_date <= $3 AND new_balance_date >= $2
               AND $1 IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        opening_balance_draft: count(
            conn,
            "SELECT count(*) FROM opening_balances
             WHERE fiscal_year_id = $1 AND status = 'draft' AND $2::DATE IS NOT NULL
               AND $3::DATE IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        allocation_accounts_used: count(
            conn,
            "SELECT count(*) FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id
             JOIN accounting_accounts a ON a.id = l.account_id
             WHERE e.status = 'posted' AND e.entry_date BETWEEN $2 AND $3
               AND e.kind IS DISTINCT FROM 'allocation'
               AND left(a.code, 2) IN ('69', '79') AND $1 IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        vat_returns_open: count(
            conn,
            "SELECT count(*) FROM vat_returns
             WHERE status = 'draft' AND period_start <= $3 AND period_end >= $2
               AND $1 IS NOT NULL",
            &fiscal_year,
        )
        .await?,
        // VAT was recorded in the year after the last closed return.
        vat_period_open: sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM accounting_line_vat_grids g
                            JOIN accounting_entry_lines l ON l.id = g.line_id
                            JOIN accounting_entries e ON e.id = l.entry_id
                            WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
                              AND ($3::DATE IS NULL OR e.entry_date > $3))",
        )
        .bind(fiscal_year.start_date)
        .bind(fiscal_year.end_date)
        .bind(settings.vat_locked_until)
        .fetch_one(&mut *conn)
        .await?,
        suspense_lines: sqlx::query_scalar(
            "WITH suspense AS (
                 SELECT coalesce($3::UUID, (SELECT id FROM accounting_accounts WHERE code = '499'))
                     AS id
             )
             SELECT CASE WHEN coalesce(sum(l.debit - l.credit), 0) = 0 THEN 0 ELSE count(*) END
             FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id
             WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
               AND l.account_id = (SELECT id FROM suspense)",
        )
        .bind(fiscal_year.start_date)
        .bind(fiscal_year.end_date)
        .bind(settings.suspense_account_id)
        .fetch_one(&mut *conn)
        .await?,
    };
    // The entries booked by the closing, for links once the year is closed.
    let allocation_entry_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounting_entries
         WHERE fiscal_year_id = $1 AND kind = 'allocation' ORDER BY entry_date LIMIT 1",
    )
    .bind(fiscal_year.id)
    .fetch_optional(&mut *conn)
    .await?;
    let opening_entry_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT e.id FROM accounting_entries e
         JOIN accounting_fiscal_years y ON y.id = e.fiscal_year_id
         WHERE e.kind = 'opening' AND y.start_date = $1 + 1
         ORDER BY e.entry_date LIMIT 1",
    )
    .bind(fiscal_year.end_date)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(YearEndState {
        fiscal_year,
        next_fiscal_year,
        counts,
        allocation_entry_id,
        opening_entry_id,
        result_of_year,
        carried_forward,
        accounts,
        result_accounts,
        closing_journal_id,
        opening_journal_id,
        balances,
    })
}

fn entry_lines(lines: &[PlanLine]) -> Vec<JournalEntryLineInput> {
    lines
        .iter()
        .map(|l| JournalEntryLineInput {
            account_id: l.account_id,
            description: String::new(),
            debit: l.debit.clone(),
            credit: l.credit.clone(),
            customer_id: l.customer_id,
            amount_currency: None,
        })
        .collect()
}

/// Inserts and posts an entry of the year-end closing.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn post_kind_entry(
    conn: &mut PgConnection,
    kind: &str,
    journal_id: Uuid,
    fiscal_year_id: Uuid,
    date: NaiveDate,
    description: String,
    lines: Vec<JournalEntryLineInput>,
    sub: Uuid,
) -> RepositoryResult<JournalEntry> {
    // Lock the journal before the INSERT (its foreign key takes a share
    // lock that number_and_post would upgrade).
    sqlx::query("SELECT id FROM accounting_journals WHERE id = $1 FOR UPDATE")
        .bind(journal_id)
        .execute(&mut *conn)
        .await?;
    let entry = sqlx::query_as::<_, JournalEntry>(
        "INSERT INTO accounting_entries
             (journal_id, fiscal_year_id, entry_date, description, kind, created_by_id)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
    )
    .bind(journal_id)
    .bind(fiscal_year_id)
    .bind(date)
    .bind(&description)
    .bind(kind)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await?;
    let input = JournalEntryUserInput {
        id: Some(entry.id),
        journal_id,
        entry_date: date,
        description,
        lines,
    };
    insert_lines(conn, entry.id, &input).await?;
    number_and_post(conn, &entry, sub).await
}

#[async_trait]
impl YearEndRepository for PgPool {
    async fn state(&self, fiscal_year_id: Uuid) -> RepositoryResult<YearEndState> {
        let mut tx = self.begin().await?;
        let state = state_on(&mut tx, fiscal_year_id).await?;
        tx.commit().await?;
        Ok(state)
    }

    async fn close(
        &self,
        fiscal_year_id: Uuid,
        updated_at: DateTime<Utc>,
        result_to_allocate: BigDecimal,
        allocation: Allocation,
        sub: Uuid,
    ) -> RepositoryResult<CloseOutcome> {
        let mut tx = self.begin().await?;
        // The VAT lock date with a share lock before any other lock: the
        // lock order of every posting (docs/integrity.md, "Concurrency").
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        // Then the year: postings in it read it FOR SHARE and wait.
        sqlx::query("SELECT id FROM accounting_fiscal_years WHERE id = $1 FOR UPDATE")
            .bind(fiscal_year_id)
            .fetch_one(&mut *tx)
            .await?;
        let state = state_on(&mut tx, fiscal_year_id).await?;
        if state.fiscal_year.updated_at != updated_at {
            return Ok(CloseOutcome::Changed);
        }
        let found = checks(&state);
        if blocks(&found) {
            return Ok(CloseOutcome::Blocked(
                found
                    .into_iter()
                    .filter(|c| c.level == "error")
                    .map(|c| c.code)
                    .collect(),
            ));
        }
        // The screen showed another result: new postings since its preview.
        if (&state.result_of_year + &state.carried_forward).with_scale(2)
            != result_to_allocate.with_scale(2)
        {
            return Ok(CloseOutcome::ResultChanged);
        }
        let plan = plan(&state, &allocation);
        if !plan.errors.is_empty() {
            return Ok(CloseOutcome::Invalid(plan.errors));
        }
        let (Some(closing_journal), Some(opening_journal), Some(next)) = (
            state.closing_journal_id,
            state.opening_journal_id,
            state.next_fiscal_year.as_ref(),
        ) else {
            return Ok(CloseOutcome::Blocked(vec!["accounts_missing".into()]));
        };
        // The next year stays open while its opening entry is written.
        sqlx::query("SELECT id FROM accounting_fiscal_years WHERE id = $1 FOR SHARE")
            .bind(next.id)
            .execute(&mut *tx)
            .await?;

        let mut allocation_entry_id = None;
        if !plan.allocation_lines.is_empty() {
            let entry = post_kind_entry(
                &mut tx,
                "allocation",
                closing_journal,
                fiscal_year_id,
                state.fiscal_year.end_date,
                tr_format(ALLOCATION_DESCRIPTION, &state.fiscal_year.name),
                entry_lines(&plan.allocation_lines),
                sub,
            )
            .await?;
            allocation_entry_id = Some(entry.id);
        }
        sqlx::query(
            "UPDATE accounting_fiscal_years
             SET status = 'closed', closed_at = now(), closed_by_id = $2
             WHERE id = $1 AND status = 'open'",
        )
        .bind(fiscal_year_id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        let mut opening_entry_id = None;
        if !plan.opening_lines.is_empty() {
            let entry = post_kind_entry(
                &mut tx,
                "opening",
                opening_journal,
                next.id,
                next.start_date,
                tr_format(OPENING_DESCRIPTION, &next.name),
                entry_lines(&plan.opening_lines),
                sub,
            )
            .await?;
            opening_entry_id = Some(entry.id);
        }
        tx.commit().await?;
        Ok(CloseOutcome::Closed {
            allocation_entry_id,
            opening_entry_id,
        })
    }
}
