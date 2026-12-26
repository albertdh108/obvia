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

use crate::common::dto::PaginatorMeta;
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::common::query_parser::ResourceQuery;
use crate::tenant::journal_entries::dto::user_input::JournalEntryUserInput;
use crate::tenant::journal_entries::model::{
    JournalEntry, JournalEntryFull, JournalEntryLineResolved, JournalEntryResolved,
};
use crate::tenant::journal_entries::rules::next_number;
use crate::tenant::journal_entries::types::journal_entry::{
    JournalEntryFilterBy, JournalEntryOrderBy,
};
use async_trait::async_trait;

/// The entry of a sales or purchase document cannot be reversed.
pub const REVERSE_DOCUMENT_ENTRY: &str = "Számlához vagy jóváíró számlához tartozó könyvelési tétel nem stornózható; javítsa jóváíró számlával";
/// The settlement entry of a VAT return cannot be reversed.
pub const REVERSE_SETTLEMENT_ENTRY: &str = "Az áfabevallás elszámolási tétele nem stornózható";
/// The allocation and opening entries of the year-end closing and the
/// opening balance cannot be reversed.
pub const REVERSE_YEAR_END_ENTRY: &str =
    "Az eredményfelosztás, a nyitó tétel és a nyitómérleg nem stornózható; javítsa vegyes tétellel";
/// The entries of the stock valuation and the fixed assets cannot be
/// reversed here: the layers or the depreciation board would no longer
/// match the books.
pub const REVERSE_MODULE_ENTRY: &str = "A készletértékelés és a tárgyi eszközök könyvelési tétele itt nem stornózható; javítsa a saját képernyőjén";

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

/// What happened when a draft was posted. Everything except `Posted` is
/// found inside the posting transaction, after the entry row is locked, so
/// a change made between the service's checks and the posting is caught.
#[derive(Clone, Debug)]
pub enum PostOutcome {
    Posted(JournalEntry),
    /// The entry is posted already (for example by someone else).
    AlreadyPosted,
    /// The entry changed after the client read it (`updated_at` differs).
    Changed,
    /// A line uses an account that is inactive or does not allow posting.
    UnusableAccount,
    /// The fiscal year is closed or does not contain the entry date.
    ClosedFiscalYear,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait JournalEntriesRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<JournalEntry>;
    async fn get_full(&self, id: Uuid) -> RepositoryResult<JournalEntryFull>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<JournalEntryOrderBy, JournalEntryFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<JournalEntryResolved>)>;
    async fn insert_draft(
        &self,
        input: JournalEntryUserInput,
        fiscal_year_id: Uuid,
        sub: Uuid,
    ) -> RepositoryResult<JournalEntry>;
    /// Replaces the header and the lines of a draft.
    async fn update_draft(
        &self,
        input: JournalEntryUserInput,
        fiscal_year_id: Uuid,
    ) -> RepositoryResult<JournalEntry>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()>;
    /// The customers among `ids` that exist and are not deleted.
    async fn existing_customers(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Uuid>>;
    /// Posts a draft that still has `updated_at`: gives it the next number of
    /// its journal and fiscal year, in one transaction with the entry and the
    /// journal row locked.
    async fn post(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<PostOutcome>;
    /// Creates and posts the reversal of a posted entry (same lines, debit
    /// and credit swapped) in the same journal. A second reversal of the
    /// same entry fails on the unique `reversal_of_id`.
    async fn reverse(
        &self,
        id: Uuid,
        entry_date: NaiveDate,
        fiscal_year_id: Uuid,
        description: String,
        sub: Uuid,
    ) -> RepositoryResult<JournalEntry>;
}

const RESOLVED_COLUMNS: &str = r#"
    e.id as id,
    e.journal_id as journal_id,
    j.code as journal_code,
    j.name as journal_name,
    e.fiscal_year_id as fiscal_year_id,
    fy.name as fiscal_year_name,
    e.number as number,
    CASE WHEN e.number IS NULL THEN NULL
         ELSE j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0') END as display_number,
    e.entry_date as entry_date,
    e.description as description,
    e.status as status,
    e.reversal_of_id as reversal_of_id,
    (SELECT r.id FROM accounting_entries r WHERE r.reversal_of_id = e.id) as reversed_by_id,
    e.posted_at as posted_at,
    poster.last_name || ' ' || poster.first_name as posted_by,
    coalesce(creator.last_name || ' ' || creator.first_name, '') as created_by,
    e.created_at as created_at,
    e.updated_at as updated_at,
    coalesce(t.total_debit, 0)::NUMERIC(15, 2) as total_debit,
    coalesce(t.total_credit, 0)::NUMERIC(15, 2) as total_credit
"#;

const RESOLVED_FROM: &str = r#"
    FROM accounting_entries e
    JOIN accounting_journals j ON j.id = e.journal_id
    JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
    LEFT JOIN users creator ON creator.id = e.created_by_id
    LEFT JOIN users poster ON poster.id = e.posted_by_id
    LEFT JOIN LATERAL (
        SELECT sum(l.debit) as total_debit, sum(l.credit) as total_credit
        FROM accounting_entry_lines l WHERE l.entry_id = e.id
    ) t ON TRUE
"#;

pub async fn insert_lines(
    conn: &mut PgConnection,
    entry_id: Uuid,
    input: &JournalEntryUserInput,
) -> RepositoryResult<()> {
    let line_nos: Vec<i32> = (1..=i32::try_from(input.lines.len())?).collect();
    let accounts: Vec<Uuid> = input.lines.iter().map(|l| l.account_id).collect();
    let descriptions: Vec<String> = input.lines.iter().map(|l| l.description.clone()).collect();
    let debits: Vec<BigDecimal> = input.lines.iter().map(|l| l.debit.clone()).collect();
    let credits: Vec<BigDecimal> = input.lines.iter().map(|l| l.credit.clone()).collect();
    let customers: Vec<Option<Uuid>> = input.lines.iter().map(|l| l.customer_id).collect();
    let currencies: Vec<Option<String>> = input
        .lines
        .iter()
        .map(|l| l.amount_currency.as_ref().map(|c| c.code.clone()))
        .collect();
    let amounts_currency: Vec<Option<BigDecimal>> = input
        .lines
        .iter()
        .map(|l| l.amount_currency.as_ref().map(|c| c.amount.with_scale(2)))
        .collect();
    sqlx::query(
        "INSERT INTO accounting_entry_lines
             (entry_id, line_no, account_id, description, debit, credit, customer_id,
              currency_code, amount_currency)
         SELECT $1, t.line_no, t.account_id, t.description, t.debit, t.credit, t.customer_id,
             t.currency_code, t.amount_currency
         FROM UNNEST($2::INT[], $3::UUID[], $4::TEXT[], $5::NUMERIC[], $6::NUMERIC[], $7::UUID[],
                     $8::TEXT[], $9::NUMERIC[])
             AS t(line_no, account_id, description, debit, credit, customer_id, currency_code,
                  amount_currency)",
    )
    .bind(entry_id)
    .bind(line_nos)
    .bind(accounts)
    .bind(descriptions)
    .bind(debits)
    .bind(credits)
    .bind(customers)
    .bind(currencies)
    .bind(amounts_currency)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The outcome of [`post_generated_entry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratedEntry {
    /// Posted, with its id and the date it was booked on.
    Posted(Uuid, chrono::NaiveDate),
    /// The date falls in a closed VAT period and the caller does not move
    /// it.
    Locked,
    /// No open fiscal year holds the booking date.
    NoFiscalYear,
}

/// Posts an entry a module computed (stock valuation, depreciation): the
/// lines are taken as they are (nonzero, balanced). In a closed VAT period
/// the entry moves to the first open day when `move_when_locked`, else
/// nothing is posted. `kind` marks entries the VAT lock lets through
/// (none for ordinary entries).
#[allow(clippy::too_many_arguments)]
pub async fn post_generated_entry(
    conn: &mut PgConnection,
    journal_id: Uuid,
    date: chrono::NaiveDate,
    description: &str,
    lines: Vec<crate::tenant::journal_entries::dto::user_input::JournalEntryLineInput>,
    kind: Option<&str>,
    move_when_locked: bool,
    sub: Uuid,
) -> RepositoryResult<GeneratedEntry> {
    use crate::tenant::vat_return::lock;
    let mut date = date;
    // The lock date with a share lock for every kind, before any other
    // lock: the lock order of every posting.
    let until = lock::locked_until(conn).await?;
    if kind.is_none() && lock::is_locked(until, date) {
        if !move_when_locked {
            return Ok(GeneratedEntry::Locked);
        }
        date = lock::booking_date(until, date);
    }
    let year: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM accounting_fiscal_years
         WHERE $1 BETWEEN start_date AND end_date AND status = 'open' FOR SHARE",
    )
    .bind(date)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((fiscal_year_id,)) = year else {
        return Ok(GeneratedEntry::NoFiscalYear);
    };
    lock_journal(conn, journal_id).await?;
    let entry = sqlx::query_as::<_, JournalEntry>(
        "INSERT INTO accounting_entries
             (journal_id, fiscal_year_id, entry_date, description, kind, created_by_id)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
    )
    .bind(journal_id)
    .bind(fiscal_year_id)
    .bind(date)
    .bind(description.chars().take(255).collect::<String>())
    .bind(kind)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await?;
    let input = JournalEntryUserInput {
        id: Some(entry.id),
        journal_id,
        entry_date: date,
        description: description.to_string(),
        lines,
    };
    insert_lines(conn, entry.id, &input).await?;
    let posted = number_and_post(conn, &entry, sub).await?;
    Ok(GeneratedEntry::Posted(posted.id, date))
}

/// Locks the journal row. Every posting in a journal takes this lock before
/// it reads the highest number, so postings wait for each other and the
/// numbers stay gap-free.
async fn lock_journal(conn: &mut PgConnection, journal_id: Uuid) -> RepositoryResult<()> {
    sqlx::query("SELECT id FROM accounting_journals WHERE id = $1 FOR UPDATE")
        .bind(journal_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Gives a locked draft the next number and posts it, provided it is still
/// the draft that was read (same `updated_at`).
pub async fn number_and_post(
    conn: &mut PgConnection,
    entry: &JournalEntry,
    sub: Uuid,
) -> RepositoryResult<JournalEntry> {
    lock_journal(conn, entry.journal_id).await?;
    let (current_max,): (Option<i32>,) = sqlx::query_as(
        "SELECT max(number) FROM accounting_entries WHERE journal_id = $1 AND fiscal_year_id = $2",
    )
    .bind(entry.journal_id)
    .bind(entry.fiscal_year_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(sqlx::query_as::<_, JournalEntry>(
        "UPDATE accounting_entries
         SET status = 'posted', number = $2, posted_at = now(), posted_by_id = $3
         WHERE id = $1 AND status = 'draft' AND updated_at = $4 RETURNING *",
    )
    .bind(entry.id)
    .bind(next_number(current_max))
    .bind(sub)
    .bind(entry.updated_at)
    .fetch_one(&mut *conn)
    .await?)
}

#[async_trait]
impl JournalEntriesRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<JournalEntry> {
        Ok(
            sqlx::query_as::<_, JournalEntry>("SELECT * FROM accounting_entries WHERE id = $1")
                .bind(id)
                .fetch_one(self)
                .await?,
        )
    }

    async fn get_full(&self, id: Uuid) -> RepositoryResult<JournalEntryFull> {
        let entry = sqlx::query_as::<_, JournalEntryResolved>(AssertSqlSafe(format!(
            "SELECT {RESOLVED_COLUMNS} {RESOLVED_FROM} WHERE e.id = $1"
        )))
        .bind(id)
        .fetch_one(self)
        .await?;
        let lines = sqlx::query_as::<_, JournalEntryLineResolved>(
            "SELECT l.id, l.line_no, l.account_id, a.code as account_code, a.name as account_name,
                    l.description, l.debit, l.credit, l.customer_id, c.name as customer_name
             FROM accounting_entry_lines l
             JOIN accounting_accounts a ON a.id = l.account_id
             LEFT JOIN customers c ON c.id = l.customer_id
             WHERE l.entry_id = $1
             ORDER BY l.line_no",
        )
        .bind(id)
        .fetch_all(self)
        .await?;
        Ok(JournalEntryFull { entry, lines })
    }

    async fn get_paged(
        &self,
        query_params: &ResourceQuery<JournalEntryOrderBy, JournalEntryFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<JournalEntryResolved>)> {
        // Security: filter_by and order_by are value objects with a fixed set
        // of column names; the filter value and paging are bound.
        let filter = match query_params.filtering().filter_by() {
            Some(filter_by) => {
                format!("WHERE ($1::TEXT IS NULL OR e.{filter_by}::TEXT ILIKE '%' || $1 || '%')")
            }
            None => "WHERE $1::TEXT IS NULL OR TRUE".to_string(),
        };
        let order = match (
            query_params.ordering().order_by(),
            query_params.ordering().order(),
        ) {
            (Some(order_by), Some(order)) => {
                format!("ORDER BY e.{order_by} {order}, e.created_at DESC")
            }
            _ => "ORDER BY e.entry_date DESC, e.created_at DESC".to_string(),
        };
        let value = query_params.filtering().value_unchecked();
        let total: (i64,) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM accounting_entries e {filter}"
        )))
        .bind(value)
        .fetch_one(self)
        .await?;
        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;
        let rows = sqlx::query_as::<_, JournalEntryResolved>(AssertSqlSafe(format!(
            "SELECT {RESOLVED_COLUMNS} {RESOLVED_FROM} {filter} {order} LIMIT $2 OFFSET $3"
        )))
        .bind(value)
        .bind(limit)
        .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
        .fetch_all(self)
        .await?;
        Ok((
            PaginatorMeta {
                page: query_params.paging().page().unwrap_or(1).try_into()?,
                limit,
                total: total.0,
            },
            rows,
        ))
    }

    async fn insert_draft(
        &self,
        input: JournalEntryUserInput,
        fiscal_year_id: Uuid,
        sub: Uuid,
    ) -> RepositoryResult<JournalEntry> {
        let mut tx = self.begin().await?;
        let entry = sqlx::query_as::<_, JournalEntry>(
            "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(input.journal_id)
        .bind(fiscal_year_id)
        .bind(input.entry_date)
        .bind(&input.description)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        insert_lines(&mut tx, entry.id, &input).await?;
        tx.commit().await?;
        Ok(entry)
    }

    async fn update_draft(
        &self,
        input: JournalEntryUserInput,
        fiscal_year_id: Uuid,
    ) -> RepositoryResult<JournalEntry> {
        let id = input
            .id
            .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
        let mut tx = self.begin().await?;
        let entry = sqlx::query_as::<_, JournalEntry>(
            "UPDATE accounting_entries
             SET journal_id = $2, fiscal_year_id = $3, entry_date = $4, description = $5
             WHERE id = $1 AND status = 'draft' RETURNING *",
        )
        .bind(id)
        .bind(input.journal_id)
        .bind(fiscal_year_id)
        .bind(input.entry_date)
        .bind(&input.description)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM accounting_entry_lines WHERE entry_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        insert_lines(&mut tx, id, &input).await?;
        tx.commit().await?;
        Ok(entry)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()> {
        let result =
            sqlx::query("DELETE FROM accounting_entries WHERE id = $1 AND status = 'draft'")
                .bind(id)
                .execute(self)
                .await?;
        if result.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn existing_customers(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Uuid>> {
        let rows: Vec<(Uuid,)> =
            sqlx::query_as("SELECT id FROM customers WHERE id = ANY($1) AND deleted_at IS NULL")
                .bind(ids)
                .fetch_all(self)
                .await?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    async fn post(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<PostOutcome> {
        let mut tx = self.begin().await?;
        // The VAT lock date with a share lock, before any other lock: a
        // closing VAT return (which holds the settings row) and this
        // posting wait for each other, so the posting either lands in the
        // return or sees the new lock date and is refused (OBV01).
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        let entry = sqlx::query_as::<_, JournalEntry>(
            "SELECT * FROM accounting_entries WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if entry.is_posted() {
            return Ok(PostOutcome::AlreadyPosted);
        }
        if entry.updated_at != updated_at {
            return Ok(PostOutcome::Changed);
        }
        // FOR SHARE: the year cannot be closed and the accounts cannot be
        // switched off until this posting is committed.
        let (year_open,): (bool,) = sqlx::query_as(
            "SELECT status = 'open' AND $2 BETWEEN start_date AND end_date
             FROM accounting_fiscal_years WHERE id = $1 FOR SHARE",
        )
        .bind(entry.fiscal_year_id)
        .bind(entry.entry_date)
        .fetch_one(&mut *tx)
        .await?;
        if !year_open {
            return Ok(PostOutcome::ClosedFiscalYear);
        }
        let usable: Vec<(bool,)> = sqlx::query_as(
            "SELECT a.is_active AND a.allows_posting FROM accounting_accounts a
             WHERE a.id IN (SELECT account_id FROM accounting_entry_lines WHERE entry_id = $1)
             FOR SHARE OF a",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        if usable.iter().any(|(ok,)| !ok) {
            return Ok(PostOutcome::UnusableAccount);
        }
        let posted = number_and_post(&mut tx, &entry, sub).await?;
        tx.commit().await?;
        Ok(PostOutcome::Posted(posted))
    }

    async fn reverse(
        &self,
        id: Uuid,
        entry_date: NaiveDate,
        fiscal_year_id: Uuid,
        description: String,
        sub: Uuid,
    ) -> RepositoryResult<JournalEntry> {
        let mut tx = self.begin().await?;
        // As in `post`: wait for a closing VAT return first.
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        let original = sqlx::query_as::<_, JournalEntry>(
            "SELECT * FROM accounting_entries WHERE id = $1 AND status = 'posted' FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        // The entry of an invoice, credit note or purchase document is
        // corrected with a credit note, the settlement of a VAT return not
        // at all: a reversal would leave the document (and the VAT return)
        // out of step with the books.
        let linked: (bool, bool, bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM invoices WHERE journal_entry_id = $1)
                 OR EXISTS (SELECT 1 FROM purchase_invoices WHERE journal_entry_id = $1)
                 OR EXISTS (SELECT 1 FROM import_declarations WHERE journal_entry_id = $1),
                 EXISTS (SELECT 1 FROM vat_returns WHERE settlement_entry_id = $1),
                 EXISTS (SELECT 1 FROM accounting_entries WHERE id = $1
                         AND kind IN ('allocation', 'opening', 'opening_balance')),
                 EXISTS (SELECT 1 FROM accounting_entries WHERE id = $1 AND kind = 'stock_closing')
                 OR EXISTS (SELECT 1 FROM stock_valuation_layers WHERE entry_id = $1)
                 OR EXISTS (SELECT 1 FROM landed_costs WHERE entry_id = $1)
                 OR EXISTS (SELECT 1 FROM asset_depreciation_lines WHERE entry_id = $1)
                 OR EXISTS (SELECT 1 FROM assets WHERE disposal_entry_id = $1)
                 OR EXISTS (SELECT 1 FROM asset_modifications WHERE entry_id = $1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if linked.0 {
            return Err(RepositoryError::VatRule(REVERSE_DOCUMENT_ENTRY));
        }
        if linked.1 {
            return Err(RepositoryError::VatRule(REVERSE_SETTLEMENT_ENTRY));
        }
        if linked.2 {
            return Err(RepositoryError::VatRule(REVERSE_YEAR_END_ENTRY));
        }
        if linked.3 {
            return Err(RepositoryError::VatRule(REVERSE_MODULE_ENTRY));
        }
        // Lock the journal before the INSERT: the foreign key of the INSERT
        // takes a share lock on the journal row, and upgrading that lock
        // later (in number_and_post) deadlocks with a concurrent reversal.
        lock_journal(&mut tx, original.journal_id).await?;
        let reversal = sqlx::query_as::<_, JournalEntry>(
            "INSERT INTO accounting_entries
                 (journal_id, fiscal_year_id, entry_date, description, reversal_of_id, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
        )
        .bind(original.journal_id)
        .bind(fiscal_year_id)
        .bind(entry_date)
        .bind(description)
        .bind(original.id)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO accounting_entry_lines
                 (entry_id, line_no, account_id, description, debit, credit, customer_id,
                  currency_code, amount_currency)
             SELECT $1, line_no, account_id, description, credit, debit, customer_id,
                 currency_code, -amount_currency
             FROM accounting_entry_lines WHERE entry_id = $2",
        )
        .bind(reversal.id)
        .bind(original.id)
        .execute(&mut *tx)
        .await?;
        let posted = number_and_post(&mut tx, &reversal, sub).await?;
        tx.commit().await?;
        Ok(posted)
    }
}
