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
use crate::tenant::journal_entries::dto::user_input::JournalEntryLineInput;
use crate::tenant::opening_balances::dto::LineData;
use crate::tenant::opening_balances::model::{
    CodeAccount, ImportContact, OpenItem, OpeningBalanceLine, OpeningHeader, OpeningState,
    OpeningYear,
};
use crate::tenant::year_end::repository::post_kind_entry;
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const DESCRIPTION: &str = "Nyitómérleg {0}";

#[derive(Clone, Debug, PartialEq)]
pub enum SaveOutcome {
    Saved,
    /// Changed since the client read it.
    Changed,
    /// Cannot be entered (the reason).
    NotAllowed(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PostOutcome {
    Posted,
    Changed,
    NotAllowed(&'static str),
    /// No draft or no lines.
    Empty,
    Unbalanced,
    /// No active journal of type opening.
    NoJournal,
    /// A line has an account that is inactive, not postable or not of the
    /// balance sheet (any more).
    UnusableAccount,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeleteOutcome {
    Deleted,
    /// There is no draft.
    Missing,
    NotAllowed(&'static str),
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait OpeningBalancesRepository: Send + Sync {
    async fn state(&self, fiscal_year_id: Uuid) -> RepositoryResult<OpeningState>;
    async fn accounts_by_code(&self, codes: Vec<String>) -> RepositoryResult<Vec<CodeAccount>>;
    async fn existing_customers(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Uuid>>;
    async fn import_contacts(&self) -> RepositoryResult<Vec<ImportContact>>;
    /// Replaces the lines of the draft (made when there is none yet).
    async fn save(
        &self,
        fiscal_year_id: Uuid,
        updated_at: Option<DateTime<Utc>>,
        lines: Vec<LineData>,
        sub: Uuid,
    ) -> RepositoryResult<SaveOutcome>;
    /// Books the draft in the opening journal and makes its open items.
    async fn post(
        &self,
        fiscal_year_id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<PostOutcome>;
    async fn delete(&self, fiscal_year_id: Uuid) -> RepositoryResult<DeleteOutcome>;
    async fn open_items(
        &self,
        customer_id: Option<Uuid>,
        open_only: bool,
    ) -> RepositoryResult<Vec<OpenItem>>;
}

/// Reads the year (locked FOR UPDATE when `lock`), the record and its lines.
pub async fn state_on(
    conn: &mut PgConnection,
    fiscal_year_id: Uuid,
    lock: bool,
) -> RepositoryResult<OpeningState> {
    if lock {
        sqlx::query("SELECT id FROM accounting_fiscal_years WHERE id = $1 FOR UPDATE")
            .bind(fiscal_year_id)
            .fetch_one(&mut *conn)
            .await?;
    }
    let year = sqlx::query_as::<_, OpeningYear>(
        "SELECT y.id, y.name, y.start_date, y.status,
                NOT EXISTS (SELECT 1 FROM accounting_fiscal_years o
                            WHERE o.start_date < y.start_date) AS is_first
         FROM accounting_fiscal_years y WHERE y.id = $1",
    )
    .bind(fiscal_year_id)
    .fetch_one(&mut *conn)
    .await?;
    let header = sqlx::query_as::<_, OpeningHeader>(
        "SELECT b.id, b.status, b.entry_id,
                CASE WHEN e.number IS NULL THEN NULL
                     ELSE j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0')
                END AS entry_display_number,
                b.updated_at
         FROM opening_balances b
         LEFT JOIN accounting_entries e ON e.id = b.entry_id
         LEFT JOIN accounting_journals j ON j.id = e.journal_id
         LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
         WHERE b.fiscal_year_id = $1",
    )
    .bind(fiscal_year_id)
    .fetch_optional(&mut *conn)
    .await?;
    let lines = match &header {
        None => Vec::new(),
        Some(header) => {
            sqlx::query_as::<_, OpeningBalanceLine>(
                "SELECT l.id, l.account_id, a.code AS account_code, a.name AS account_name,
                        l.customer_id AS contact_id, c.name AS contact_name, l.debit, l.credit,
                        l.document_number, l.document_date, l.due_date, l.payment_reference,
                        l.currency_code::TEXT AS currency_code, l.amount_currency
                 FROM opening_balance_lines l
                 JOIN accounting_accounts a ON a.id = l.account_id
                 LEFT JOIN customers c ON c.id = l.customer_id
                 WHERE l.opening_balance_id = $1 ORDER BY l.line_no",
            )
            .bind(header.id)
            .fetch_all(&mut *conn)
            .await?
        }
    };
    Ok(OpeningState {
        year,
        header,
        lines,
    })
}

/// Replaces the lines of the draft opening balance inside the caller's
/// transaction; `updated_at` is the version the client read (`None`: not
/// checked, for the data import of `obvia-migration`, which locks the year
/// instead). The caller commits only on [`SaveOutcome::Saved`].
pub async fn save_on(
    conn: &mut PgConnection,
    fiscal_year_id: Uuid,
    updated_at: Option<Option<DateTime<Utc>>>,
    lines: Vec<LineData>,
    sub: Uuid,
) -> RepositoryResult<SaveOutcome> {
    let state = state_on(&mut *conn, fiscal_year_id, true).await?;
    if let Some(reason) = state.refusal() {
        return Ok(SaveOutcome::NotAllowed(reason));
    }
    if let Some(updated_at) = updated_at
        && state.header.as_ref().map(|h| h.updated_at) != updated_at
    {
        return Ok(SaveOutcome::Changed);
    }
    let id = match &state.header {
        Some(header) => header.id,
        None => {
            sqlx::query_scalar(
                "INSERT INTO opening_balances (fiscal_year_id, created_by_id)
                 VALUES ($1, $2) RETURNING id",
            )
            .bind(fiscal_year_id)
            .bind(sub)
            .fetch_one(&mut *conn)
            .await?
        }
    };
    sqlx::query("DELETE FROM opening_balance_lines WHERE opening_balance_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for (line_no, line) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO opening_balance_lines
                 (opening_balance_id, line_no, account_id, customer_id, debit, credit,
                  document_number, document_date, due_date, payment_reference, currency_code,
                  amount_currency)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(line_no as i32 + 1)
        .bind(line.account_id)
        .bind(line.customer_id)
        .bind(&line.debit)
        .bind(&line.credit)
        .bind(&line.document_number)
        .bind(line.document_date)
        .bind(line.due_date)
        .bind(&line.payment_reference)
        .bind(line.currency.as_ref().map(|c| c.code.as_str()))
        .bind(line.currency.as_ref().map(|c| &c.amount))
        .execute(&mut *conn)
        .await?;
    }
    // A new version, also when only lines changed.
    sqlx::query("UPDATE opening_balances SET updated_at = clock_timestamp() WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(SaveOutcome::Saved)
}

#[async_trait]
impl OpeningBalancesRepository for PgPool {
    async fn state(&self, fiscal_year_id: Uuid) -> RepositoryResult<OpeningState> {
        let mut conn = self.acquire().await?;
        state_on(&mut conn, fiscal_year_id, false).await
    }

    async fn accounts_by_code(&self, codes: Vec<String>) -> RepositoryResult<Vec<CodeAccount>> {
        Ok(sqlx::query_as::<_, CodeAccount>(
            "SELECT id, code, (allows_posting AND is_active) AS usable
             FROM accounting_accounts WHERE code = ANY($1)",
        )
        .bind(&codes)
        .fetch_all(self)
        .await?)
    }

    async fn existing_customers(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Uuid>> {
        Ok(
            sqlx::query_scalar(
                "SELECT id FROM customers WHERE id = ANY($1) AND deleted_at IS NULL",
            )
            .bind(&ids)
            .fetch_all(self)
            .await?,
        )
    }

    async fn import_contacts(&self) -> RepositoryResult<Vec<ImportContact>> {
        Ok(sqlx::query_as::<_, ImportContact>(
            "SELECT id, name, vat_number FROM customers WHERE deleted_at IS NULL",
        )
        .fetch_all(self)
        .await?)
    }

    async fn save(
        &self,
        fiscal_year_id: Uuid,
        updated_at: Option<DateTime<Utc>>,
        lines: Vec<LineData>,
        sub: Uuid,
    ) -> RepositoryResult<SaveOutcome> {
        let mut tx = self.begin().await?;
        let outcome = save_on(&mut tx, fiscal_year_id, Some(updated_at), lines, sub).await?;
        if outcome == SaveOutcome::Saved {
            tx.commit().await?;
        }
        Ok(outcome)
    }

    async fn post(
        &self,
        fiscal_year_id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<PostOutcome> {
        let mut tx = self.begin().await?;
        // The VAT lock date with a share lock before any other lock: the
        // lock order of every posting (docs/integrity.md, "Concurrency").
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        let state = state_on(&mut tx, fiscal_year_id, true).await?;
        if let Some(reason) = state.refusal() {
            return Ok(PostOutcome::NotAllowed(reason));
        }
        let Some(header) = &state.header else {
            return Ok(PostOutcome::Empty);
        };
        if header.updated_at != updated_at {
            return Ok(PostOutcome::Changed);
        }
        if state.lines.is_empty() {
            return Ok(PostOutcome::Empty);
        }
        let debit: BigDecimal = state.lines.iter().map(|l| &l.debit).sum();
        let credit: BigDecimal = state.lines.iter().map(|l| &l.credit).sum();
        if debit != credit {
            return Ok(PostOutcome::Unbalanced);
        }
        let usable: Vec<bool> = sqlx::query_scalar(
            "SELECT a.allows_posting AND a.is_active AND left(a.code, 1) BETWEEN '0' AND '5'
             FROM accounting_accounts a
             WHERE a.id IN (SELECT account_id FROM opening_balance_lines
                            WHERE opening_balance_id = $1)
             FOR SHARE",
        )
        .bind(header.id)
        .fetch_all(&mut *tx)
        .await?;
        if usable.iter().any(|ok| !ok) {
            return Ok(PostOutcome::UnusableAccount);
        }
        let journal: Option<Uuid> = sqlx::query_scalar(
            "SELECT j.id FROM accounting_journals j
             WHERE j.journal_type = 'opening' AND j.is_active
               AND (j.id = (SELECT opening_journal_id FROM invoicing_settings ORDER BY id LIMIT 1)
                    OR NOT EXISTS (SELECT 1 FROM invoicing_settings
                                   WHERE opening_journal_id IS NOT NULL))
             ORDER BY j.code LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(journal) = journal else {
            return Ok(PostOutcome::NoJournal);
        };
        let lines = state
            .lines
            .iter()
            .map(|l| JournalEntryLineInput {
                account_id: l.account_id,
                description: l.document_number.clone().unwrap_or_default(),
                debit: l.debit.clone(),
                credit: l.credit.clone(),
                customer_id: l.contact_id,
                amount_currency: None,
            })
            .collect();
        let entry = post_kind_entry(
            &mut tx,
            "opening_balance",
            journal,
            fiscal_year_id,
            state.year.start_date,
            tr_format(DESCRIPTION, &state.year.name),
            lines,
            sub,
        )
        .await?;
        sqlx::query(
            "UPDATE opening_balances
             SET status = 'posted', entry_id = $2, posted_at = now(), posted_by_id = $3
             WHERE id = $1",
        )
        .bind(header.id)
        .bind(entry.id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO opening_items
                 (line_id, entry_id, account_id, customer_id, document_number, document_date,
                  due_date, payment_reference, incoming, amount, currency_code, amount_currency)
             SELECT l.id, $2, l.account_id, l.customer_id, l.document_number,
                    coalesce(l.document_date, $3), coalesce(l.due_date, l.document_date, $3),
                    l.payment_reference, l.debit > 0, l.debit + l.credit, l.currency_code,
                    l.amount_currency
             FROM opening_balance_lines l
             WHERE l.opening_balance_id = $1 AND l.document_number IS NOT NULL",
        )
        .bind(header.id)
        .bind(entry.id)
        .bind(state.year.start_date)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(PostOutcome::Posted)
    }

    async fn delete(&self, fiscal_year_id: Uuid) -> RepositoryResult<DeleteOutcome> {
        let mut tx = self.begin().await?;
        let state = state_on(&mut tx, fiscal_year_id, true).await?;
        let Some(header) = &state.header else {
            return Ok(DeleteOutcome::Missing);
        };
        if let Some(reason) = state.refusal() {
            return Ok(DeleteOutcome::NotAllowed(reason));
        }
        sqlx::query("DELETE FROM opening_balances WHERE id = $1")
            .bind(header.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(DeleteOutcome::Deleted)
    }

    async fn open_items(
        &self,
        customer_id: Option<Uuid>,
        open_only: bool,
    ) -> RepositoryResult<Vec<OpenItem>> {
        Ok(sqlx::query_as::<_, OpenItem>(
            "SELECT o.id, a.code AS account_code, o.customer_id AS contact_id,
                    c.name AS contact_name, o.document_number, o.document_date, o.due_date,
                    o.payment_reference, o.incoming, o.amount, v.open_amount, v.payment_status
             FROM opening_items o
             JOIN opening_item_open_amounts v ON v.id = o.id
             JOIN accounting_accounts a ON a.id = o.account_id
             JOIN customers c ON c.id = o.customer_id
             WHERE ($1::UUID IS NULL OR o.customer_id = $1) AND (NOT $2 OR v.open_amount > 0)
             ORDER BY o.due_date, o.document_number",
        )
        .bind(customer_id)
        .bind(open_only)
        .fetch_all(self)
        .await?)
    }
}
