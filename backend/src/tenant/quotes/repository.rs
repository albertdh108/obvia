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
use crate::common::error::RepositoryResult;
use crate::common::query_parser::ResourceQuery;
use crate::tenant::document_currency::{DocumentTable, copy_currency, store_draft};
use crate::tenant::quotes::model::{QuoteFull, QuoteResolved};
use crate::tenant::sales::document::DocumentDraft;
use crate::tenant::sales::model::{SalesLineRow, content};
use crate::tenant::sales::query::{QuoteFilterBy, QuoteOrderBy};
use crate::tenant::sales::repository::{
    LineTable, copy_lines, draft_totals_sql, get_lines, insert_lines, next_document_number, paged,
    replace_lines,
};
use async_trait::async_trait;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use std::sync::LazyLock;
use uuid::Uuid;

/// What happened when a draft quote was issued; found after the quote row
/// is locked.
#[derive(Clone, Debug)]
pub enum IssueOutcome {
    Issued,
    NotDraft,
    /// The quote changed after the client read it.
    Changed,
    NoLines,
}

#[derive(Clone, Debug)]
pub enum ToInvoiceOutcome {
    /// The id of the new draft invoice.
    Created(Uuid),
    /// Only an issued or accepted quote becomes an invoice.
    NotInvoiceable,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait QuotesRepository: Send + Sync {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<QuoteFull>;
    async fn get_paged(
        &self,
        query: &ResourceQuery<QuoteOrderBy, QuoteFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<QuoteResolved>)>;
    async fn insert_draft(&self, draft: DocumentDraft, sub: Uuid) -> RepositoryResult<QuoteFull>;
    /// Replaces header and lines of a draft; RowNotFound when it is no draft.
    async fn update_draft(&self, draft: DocumentDraft) -> RepositoryResult<QuoteFull>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()>;
    /// Gives a draft the next number of its year and issues it.
    async fn issue(&self, id: Uuid, updated_at: DateTime<Utc>) -> RepositoryResult<IssueOutcome>;
    /// Sets accepted or rejected on an issued, accepted or rejected quote;
    /// false when the quote has another status.
    async fn set_status(&self, id: Uuid, status: String) -> RepositoryResult<bool>;
    /// Creates a draft invoice with the lines of the quote and marks the
    /// quote invoiced, in one transaction; not for a quote with an order.
    async fn to_invoice(
        &self,
        id: Uuid,
        invoice_date: NaiveDate,
        due_date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ToInvoiceOutcome>;
}

static QUOTE_SELECT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT q.id, q.number, q.year,
            CASE WHEN q.number IS NULL THEN NULL
                 ELSE 'O' || q.year || '/' || lpad(q.number::TEXT, greatest(5, length(q.number::TEXT)), '0') END as display_number,
            q.customer_id, c.name as customer_name, c.customer_type as customer_type,
            c.email as customer_email, q.quote_date, q.valid_until, q.language, q.status, q.notes,
            inv.id as invoice_id,
            CASE WHEN inv.number IS NULL THEN NULL
                 ELSE inv.year || '/' || lpad(inv.number::TEXT, greatest(5, length(inv.number::TEXT)), '0') END as invoice_display_number,
            so.id as sales_order_id,
            CASE WHEN so.number IS NULL THEN NULL
                 ELSE 'B' || so.year || '/' || lpad(so.number::TEXT, greatest(5, length(so.number::TEXT)), '0') END
                as sales_order_display_number,
            coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
            q.created_at, q.updated_at,
            t.total_net, t.total_vat, (t.total_net + t.total_vat)::NUMERIC(15, 2) as total,
            q.currency_code::text AS currency_code, q.currency_rate, q.currency_rate_date,
            q.currency_rate_manual, company_currency_code()::text AS company_currency
        FROM quotes q
        JOIN customers c ON c.id = q.customer_id
        LEFT JOIN users u ON u.id = q.created_by_id
        LEFT JOIN LATERAL (
            SELECT i.id, i.number, i.year FROM invoices i WHERE i.quote_id = q.id
            ORDER BY i.created_at DESC LIMIT 1
        ) inv ON TRUE
        LEFT JOIN sales_orders so ON so.quote_id = q.id AND so.status <> 'cancelled'
        {}",
        draft_totals_sql(LineTable::Quote, "q")
    )
});

async fn full_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<QuoteFull> {
    let quote = sqlx::query_as::<_, QuoteResolved>(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        *QUOTE_SELECT
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let rows: Vec<SalesLineRow> = get_lines(conn, LineTable::Quote, id).await?;
    Ok(full(quote, &rows))
}

fn full(mut quote: QuoteResolved, rows: &[SalesLineRow]) -> QuoteFull {
    let content = content(rows);
    quote.total_net = content.total_net;
    quote.total_vat = content.total_vat;
    quote.total = content.total;
    QuoteFull {
        quote,
        lines: content.lines,
        vat_breakdown: content.vat_breakdown,
    }
}

#[async_trait]
impl QuotesRepository for PgPool {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<QuoteFull> {
        let mut conn = self.acquire().await?;
        full_on(&mut conn, id).await
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<QuoteOrderBy, QuoteFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<QuoteResolved>)> {
        paged(
            self,
            &QUOTE_SELECT,
            "d.quote_date DESC, d.created_at DESC",
            query,
        )
        .await
    }

    async fn insert_draft(&self, draft: DocumentDraft, sub: Uuid) -> RepositoryResult<QuoteFull> {
        let mut tx = self.begin().await?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO quotes (customer_id, quote_date, valid_until, language, notes, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(draft.customer_id)
        .bind(draft.date)
        .bind(draft.second_date)
        .bind(&draft.language)
        .bind(&draft.notes)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        insert_lines(&mut tx, LineTable::Quote, id, &draft.lines, None).await?;
        store_draft(
            &mut tx,
            DocumentTable::Quotes,
            id,
            draft.date,
            &draft.currency,
        )
        .await?;
        let quote = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(quote)
    }

    async fn update_draft(&self, draft: DocumentDraft) -> RepositoryResult<QuoteFull> {
        let id = draft.id.ok_or(sqlx::Error::RowNotFound)?;
        let mut tx = self.begin().await?;
        let updated = sqlx::query(
            "UPDATE quotes SET customer_id = $2, quote_date = $3, valid_until = $4, language = $5,
                 notes = $6, updated_at = clock_timestamp()
             WHERE id = $1 AND status = 'draft'",
        )
        .bind(id)
        .bind(draft.customer_id)
        .bind(draft.date)
        .bind(draft.second_date)
        .bind(&draft.language)
        .bind(&draft.notes)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        replace_lines(&mut tx, LineTable::Quote, id, &draft.lines, None).await?;
        store_draft(
            &mut tx,
            DocumentTable::Quotes,
            id,
            draft.date,
            &draft.currency,
        )
        .await?;
        let quote = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(quote)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()> {
        let deleted = sqlx::query("DELETE FROM quotes WHERE id = $1 AND status = 'draft'")
            .bind(id)
            .execute(self)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn issue(&self, id: Uuid, updated_at: DateTime<Utc>) -> RepositoryResult<IssueOutcome> {
        let mut tx = self.begin().await?;
        let (status, current, quote_date): (String, DateTime<Utc>, NaiveDate) = sqlx::query_as(
            "SELECT status, updated_at, quote_date FROM quotes WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if status != "draft" {
            return Ok(IssueOutcome::NotDraft);
        }
        if current != updated_at {
            return Ok(IssueOutcome::Changed);
        }
        let (lines,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM quote_lines WHERE quote_id = $1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if lines == 0 {
            return Ok(IssueOutcome::NoLines);
        }
        let year = quote_date.year();
        let number = next_document_number(&mut tx, "quote", year).await?;
        sqlx::query(
            "UPDATE quotes SET status = 'issued', number = $2, year = $3,
                 updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .bind(number)
        .bind(year)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(IssueOutcome::Issued)
    }

    async fn set_status(&self, id: Uuid, status: String) -> RepositoryResult<bool> {
        let updated = sqlx::query(
            "UPDATE quotes SET status = $2, updated_at = clock_timestamp()
             WHERE id = $1 AND status IN ('issued', 'accepted', 'rejected')",
        )
        .bind(id)
        .bind(status)
        .execute(self)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    async fn to_invoice(
        &self,
        id: Uuid,
        invoice_date: NaiveDate,
        due_date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ToInvoiceOutcome> {
        let mut tx = self.begin().await?;
        let (status, customer_id, language, notes): (String, Uuid, String, String) =
            sqlx::query_as(
                "SELECT status, customer_id, language, notes FROM quotes WHERE id = $1 FOR UPDATE",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if status != "issued" && status != "accepted" {
            return Ok(ToInvoiceOutcome::NotInvoiceable);
        }
        // A confirmed quote is invoiced through its order.
        let (ordered,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM sales_orders WHERE quote_id = $1 AND status <> 'cancelled')",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if ordered {
            return Ok(ToInvoiceOutcome::NotInvoiceable);
        }
        let (invoice_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, notes,
                 quote_id, created_by_id)
             VALUES ('invoice', $1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(customer_id)
        .bind(invoice_date)
        .bind(due_date.max(invoice_date))
        .bind(&language)
        .bind(&notes)
        .bind(id)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        copy_lines(
            &mut tx,
            LineTable::Quote,
            id,
            LineTable::Invoice,
            invoice_id,
        )
        .await?;
        copy_currency(
            &mut tx,
            DocumentTable::Quotes,
            id,
            DocumentTable::Invoices,
            invoice_id,
            false,
        )
        .await?;
        sqlx::query(
            "UPDATE quotes SET status = 'invoiced', updated_at = clock_timestamp() WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(ToInvoiceOutcome::Created(invoice_id))
    }
}
