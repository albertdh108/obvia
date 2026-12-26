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
use crate::tenant::document_currency::{
    DocumentTable, Resolved, company_nets, copy_currency, finalize_currency, store_draft,
    with_amount_currency,
};
use crate::tenant::invoices::model::{InvoiceFull, InvoiceResolved};
use crate::tenant::invoices::order_links;
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryLineInput, JournalEntryUserInput,
};
use crate::tenant::journal_entries::model::JournalEntry;
use crate::tenant::journal_entries::repository::{
    insert_lines as insert_entry_lines, number_and_post,
};
use crate::tenant::sales::calc::credits_exceed;
use crate::tenant::sales::document::{DocumentDraft, customer_copy, customer_facts, seller_copy};
use crate::tenant::sales::model::{SalesLineRow, content, document_totals};
use crate::tenant::sales::query::{InvoiceFilterBy, InvoiceOrderBy};
use crate::tenant::sales::repository::{
    LineTable, copy_lines, draft_totals_sql, get_lines, insert_lines, next_document_number, paged,
    replace_lines,
};
use crate::tenant::settlement::{Settled, payments_on};
use crate::tenant::vat_return::lock::ensure_open;
use crate::tenant::vat_return::pack::MarginPosted;
use crate::tenant::vat_return::record::record_entry_grids;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use serde_json::Value;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use std::collections::HashMap;
use std::sync::LazyLock;
use uuid::Uuid;

/// The margin scheme compares purchase and sale prices in company
/// currency only (docs/currency.md).
pub const MARGIN_IN_COMPANY_CURRENCY: &str =
    "A különbözeti adózás csak a vállalkozás pénznemében számlázható";

/// What happened when a draft was made final. Everything except
/// `Finalized` is found inside the transaction, after the invoice row is
/// locked, and then nothing is saved.
#[derive(Clone, Debug, PartialEq)]
pub enum FinalizeOutcome {
    Finalized,
    AlreadyFinal,
    /// The draft changed after the client read it.
    Changed,
    NoLines,
    ZeroTotal,
    /// Journal or one of the accounts of the settings is missing.
    SettingsIncomplete,
    JournalInactive,
    NoFiscalYear,
    /// A purchase document dated in a closed VAT period is booked on the
    /// first open day, and there is no open fiscal year for that day.
    NoFiscalYearForLateBooking,
    ClosedFiscalYear,
    /// A revenue or VAT account is inactive or does not allow posting.
    UnusableAccount,
    /// A tax of a line is deleted or inactive (invoices only).
    UnusableTax,
    CustomerNotFound,
    /// The credit notes of an invoice would credit more than the invoice
    /// (base or VAT of a VAT rate).
    CreditExceedsInvoice,
    /// The date is before the date of the last final document of the
    /// year's series: the series must also be chronological.
    DateBeforeLastFinal,
    /// The company's name, address or VAT number is missing.
    SellerIncomplete,
    /// A line under the margin scheme has no purchase price (sales only).
    MarginWithoutPurchasePrice,
    /// The company's country pack has no margin scheme (sales only).
    NoMarginScheme,
    /// Margin-scheme lines next to other exempt (E) lines: one Peppol VAT
    /// subtotal carries one exemption code (sales only).
    MarginMixedWithExempt,
    /// Refused by a module (purchase orders: the three-way match of a
    /// bill, ADR 0017 hook); the message says why.
    Rule(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CreditOutcome {
    /// The id of the new draft credit note.
    Created(Uuid),
    /// Only a final invoice (not a credit note) can be credited.
    NotCreditable,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait InvoicesRepository: Send + Sync {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<InvoiceFull>;
    async fn get_paged(
        &self,
        query: &ResourceQuery<InvoiceOrderBy, InvoiceFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<InvoiceResolved>)>;
    async fn insert_draft(&self, draft: DocumentDraft, sub: Uuid) -> RepositoryResult<InvoiceFull>;
    /// Replaces header and lines of a draft; RowNotFound when it is final.
    async fn update_draft(&self, draft: DocumentDraft) -> RepositoryResult<InvoiceFull>;
    /// Deletes a draft. A quote it was made from becomes accepted again.
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()>;
    /// Numbers the draft, copies seller and customer, stores the totals and
    /// posts the journal entry, in one transaction.
    async fn finalize(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<FinalizeOutcome>;
    /// The taxes used on the lines of an invoice (a credit note may only use
    /// these).
    async fn invoice_taxes(&self, id: Uuid) -> RepositoryResult<Vec<Uuid>>;
    /// Creates a draft credit note with the lines of a final invoice.
    async fn credit(&self, id: Uuid, date: NaiveDate, sub: Uuid)
    -> RepositoryResult<CreditOutcome>;
}

static INVOICE_SELECT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT i.id, i.kind, i.number, i.year,
            CASE WHEN i.number IS NULL THEN NULL
                 ELSE i.year || '/' || lpad(i.number::TEXT, greatest(5, length(i.number::TEXT)), '0') END as display_number,
            i.customer_id,
            coalesce(i.customer ->> 'name', c.name) as customer_name,
            coalesce(i.customer ->> 'customer_type', c.customer_type) as customer_type,
            coalesce(i.customer ->> 'email', c.email) as customer_email,
            i.invoice_date, i.due_date, i.language, i.status,
            i.credited_invoice_id,
            CASE WHEN ci.number IS NULL THEN NULL
                 ELSE ci.year || '/' || lpad(ci.number::TEXT, greatest(5, length(ci.number::TEXT)), '0') END
                as credited_invoice_display_number,
            i.quote_id,
            CASE WHEN q.number IS NULL THEN NULL
                 ELSE 'O' || q.year || '/' || lpad(q.number::TEXT, greatest(5, length(q.number::TEXT)), '0') END as quote_display_number,
            i.sales_order_id,
            CASE WHEN so.number IS NULL THEN NULL
                 ELSE 'B' || so.year || '/' || lpad(so.number::TEXT, greatest(5, length(so.number::TEXT)), '0') END
                as sales_order_display_number,
            i.structured_reference, i.journal_entry_id,
            CASE WHEN e.number IS NULL THEN NULL
                 ELSE j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0') END
                as journal_entry_display_number,
            i.notes, i.finalized_at,
            coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
            i.created_at, i.updated_at,
            coalesce(i.total_net, t.total_net) as total_net,
            coalesce(i.total_vat, t.total_vat) as total_vat,
            coalesce(i.total, (t.total_net + t.total_vat)::NUMERIC(15, 2)) as total,
            oa.open_amount, oa.payment_status,
            i.currency_code::text AS currency_code, i.currency_rate, i.currency_rate_date,
            i.currency_rate_manual, i.total_net_company, i.total_vat_company, i.total_company,
            oa.open_amount_company, company_currency_code()::text AS company_currency,
            pd.status as peppol_status, coalesce(pd.errors, '[]'::jsonb) as peppol_errors,
            pd.id as peppol_document_id,
            coalesce(pd.status = 'failed', false) as peppol_problem
        FROM invoices i
        LEFT JOIN invoice_open_amounts oa ON oa.id = i.id
        JOIN customers c ON c.id = i.customer_id
        LEFT JOIN users u ON u.id = i.created_by_id
        LEFT JOIN invoices ci ON ci.id = i.credited_invoice_id
        LEFT JOIN quotes q ON q.id = i.quote_id
        LEFT JOIN sales_orders so ON so.id = i.sales_order_id
        LEFT JOIN accounting_entries e ON e.id = i.journal_entry_id
        LEFT JOIN accounting_journals j ON j.id = e.journal_id
        LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
        LEFT JOIN LATERAL (
            SELECT p.id, p.status, p.errors FROM peppol_documents p
            WHERE p.invoice_id = i.id AND p.direction = 'out'
            ORDER BY p.created_at DESC, p.id DESC LIMIT 1
        ) pd ON TRUE
        {}",
        draft_totals_sql(LineTable::Invoice, "i")
    )
});

async fn full_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<InvoiceFull> {
    let mut invoice = sqlx::query_as::<_, InvoiceResolved>(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        *INVOICE_SELECT
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let (seller_copy, customer_copy): (Option<Value>, Option<Value>) =
        sqlx::query_as("SELECT seller, customer FROM invoices WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    let rows: Vec<SalesLineRow> = get_lines(conn, LineTable::Invoice, id).await?;
    let content = content(&rows);
    if invoice.is_draft() {
        invoice.total_net = content.total_net;
        invoice.total_vat = content.total_vat;
        invoice.total = content.total;
    }
    Ok(InvoiceFull {
        invoice,
        lines: content.lines,
        vat_breakdown: content.vat_breakdown,
        seller_copy,
        customer_copy,
        payments: payments_on(conn, Settled::Sales, id).await?,
    })
}

/// The receivable, revenue and VAT lines of the entry of a document; a
/// credit note swaps debit and credit. Lines of zero are left out.
pub fn entry_lines(
    credit_note: bool,
    customer_id: Uuid,
    receivable: Uuid,
    total: &BigDecimal,
    revenue: &[(Uuid, BigDecimal)],
    vat: &[(Uuid, BigDecimal)],
) -> Vec<JournalEntryLineInput> {
    let zero = BigDecimal::zero();
    let line = |account_id: Uuid, debit: &BigDecimal, customer_id: Option<Uuid>| {
        let (debit, credit) = if debit >= &zero {
            (debit.clone(), zero.clone())
        } else {
            (zero.clone(), -debit.clone())
        };
        let (debit, credit) = if credit_note {
            (credit, debit)
        } else {
            (debit, credit)
        };
        JournalEntryLineInput {
            account_id,
            description: String::new(),
            debit,
            credit,
            customer_id,
            amount_currency: None,
        }
    };
    let mut lines = vec![line(receivable, total, Some(customer_id))];
    for (account_id, amount) in revenue.iter().chain(vat.iter()) {
        if !amount.is_zero() {
            lines.push(line(*account_id, &-amount.clone(), None));
        }
    }
    lines
}

/// Revenue per account: the product's, else the settings'.
fn group_revenue(
    rows: &[SalesLineRow],
    product_accounts: &HashMap<Uuid, Uuid>,
    default_revenue: Uuid,
) -> Vec<(Uuid, BigDecimal)> {
    let mut revenue: Vec<(Uuid, BigDecimal)> = Vec::new();
    for row in rows {
        let account = row
            .product_id
            .and_then(|p| product_accounts.get(&p).copied())
            .unwrap_or(default_revenue);
        add_to(&mut revenue, account, &row.net);
    }
    revenue
}

/// VAT per account: the tax's, else the settings'.
fn group_vat(
    totals: &crate::tenant::sales::calc::Totals,
    tax_accounts: &HashMap<Uuid, Uuid>,
    default_vat: Uuid,
) -> Vec<(Uuid, BigDecimal)> {
    let mut vat: Vec<(Uuid, BigDecimal)> = Vec::new();
    for line in &totals.breakdown {
        let account = tax_accounts
            .get(&line.tax_id)
            .copied()
            .unwrap_or(default_vat);
        add_to(&mut vat, account, &line.vat);
    }
    vat
}

/// The lines of a foreign document with their nets in company currency
/// (the base of each tax converted once).
pub fn company_rows(rows: &[SalesLineRow], rate: &BigDecimal) -> Vec<SalesLineRow> {
    let nets = company_nets(
        &rows
            .iter()
            .map(|r| (r.tax_id, r.net.clone()))
            .collect::<Vec<_>>(),
        rate,
    );
    rows.iter()
        .zip(nets)
        .map(|(row, net)| SalesLineRow { net, ..row.clone() })
        .collect()
}

/// Adds `amount` to the entry of `key`, keeping the order of first use.
fn add_to(groups: &mut Vec<(Uuid, BigDecimal)>, key: Uuid, amount: &BigDecimal) {
    match groups.iter_mut().find(|(k, _)| *k == key) {
        Some((_, sum)) => *sum += amount,
        None => groups.push((key, amount.clone())),
    }
}

#[async_trait]
impl InvoicesRepository for PgPool {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<InvoiceFull> {
        let mut conn = self.acquire().await?;
        full_on(&mut conn, id).await
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<InvoiceOrderBy, InvoiceFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<InvoiceResolved>)> {
        paged(
            self,
            &INVOICE_SELECT,
            "d.invoice_date DESC, d.created_at DESC",
            query,
        )
        .await
    }

    async fn insert_draft(&self, draft: DocumentDraft, sub: Uuid) -> RepositoryResult<InvoiceFull> {
        // A new invoice does not come from an order (those are made by
        // the order), so its lines cannot refer to order lines.
        if draft.lines.iter().any(|l| l.sales_order_line_id.is_some()) {
            return Err(RepositoryError::VatRule(order_links::LINK_WITHOUT_ORDER));
        }
        let mut tx = self.begin().await?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, notes,
                 created_by_id)
             VALUES ('invoice', $1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(draft.customer_id)
        .bind(draft.date)
        .bind(draft.second_date)
        .bind(&draft.language)
        .bind(&draft.notes)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        insert_lines(&mut tx, LineTable::Invoice, id, &draft.lines, None).await?;
        store_draft(
            &mut tx,
            DocumentTable::Invoices,
            id,
            draft.date,
            &draft.currency,
        )
        .await?;
        let invoice = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(invoice)
    }

    async fn update_draft(&self, draft: DocumentDraft) -> RepositoryResult<InvoiceFull> {
        let id = draft.id.ok_or(sqlx::Error::RowNotFound)?;
        let mut tx = self.begin().await?;
        let current: Option<(Uuid, Option<Uuid>)> =
            sqlx::query_as("SELECT customer_id, sales_order_id FROM invoices WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((customer_id, sales_order_id)) = current else {
            return Err(sqlx::Error::RowNotFound.into());
        };
        if let Some(order_id) = sales_order_id {
            // The order first, as when the order makes an invoice: what is
            // invoiced of its lines cannot change while this draft is checked.
            sqlx::query("SELECT id FROM sales_orders WHERE id = $1 FOR UPDATE")
                .bind(order_id)
                .execute(&mut *tx)
                .await?;
            if customer_id != draft.customer_id {
                return Err(RepositoryError::VatRule(order_links::ORDER_CUSTOMER));
            }
        }
        let updated: Option<(Option<Uuid>,)> = sqlx::query_as(
            "UPDATE invoices SET customer_id = $2, invoice_date = $3, due_date = $4, language = $5,
                 notes = $6, updated_at = clock_timestamp()
             WHERE id = $1 AND status = 'draft' RETURNING credited_invoice_id",
        )
        .bind(id)
        .bind(draft.customer_id)
        .bind(draft.date)
        .bind(draft.second_date)
        .bind(&draft.language)
        .bind(&draft.notes)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((credited_invoice_id,)) = updated else {
            return Err(sqlx::Error::RowNotFound.into());
        };
        // A credit note keeps the currency and rate of its invoice.
        if credited_invoice_id.is_none() {
            store_draft(
                &mut tx,
                DocumentTable::Invoices,
                id,
                draft.date,
                &draft.currency,
            )
            .await?;
        }
        order_links::check(
            &mut tx,
            Some(id),
            sales_order_id,
            credited_invoice_id,
            &draft.lines,
        )
        .await?;
        // A credit note keeps the VAT copies of the invoice it credits.
        replace_lines(
            &mut tx,
            LineTable::Invoice,
            id,
            &draft.lines,
            credited_invoice_id,
        )
        .await?;
        let invoice = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(invoice)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()> {
        let mut tx = self.begin().await?;
        let quote_id: Option<(Option<Uuid>,)> = sqlx::query_as(
            "DELETE FROM invoices WHERE id = $1 AND status = 'draft' RETURNING quote_id",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((quote_id,)) = quote_id else {
            return Err(sqlx::Error::RowNotFound.into());
        };
        if let Some(quote_id) = quote_id {
            sqlx::query(
                "UPDATE quotes SET status = 'accepted', updated_at = clock_timestamp()
                 WHERE id = $1 AND status = 'invoiced'
                   AND NOT EXISTS (SELECT 1 FROM invoices WHERE quote_id = $1)",
            )
            .bind(quote_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn finalize(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<FinalizeOutcome> {
        #[derive(sqlx::FromRow)]
        struct Head {
            kind: String,
            status: String,
            customer_id: Uuid,
            credited_invoice_id: Option<Uuid>,
            invoice_date: NaiveDate,
            language: String,
            updated_at: DateTime<Utc>,
        }
        let mut tx = self.begin().await?;
        let head = sqlx::query_as::<_, Head>(
            "SELECT kind, status, customer_id, credited_invoice_id, invoice_date, language, updated_at
             FROM invoices WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if head.status != "draft" {
            return Ok(FinalizeOutcome::AlreadyFinal);
        }
        if head.updated_at != updated_at {
            return Ok(FinalizeOutcome::Changed);
        }
        let credit_note = head.kind == "credit_note";
        let rows = get_lines(&mut tx, LineTable::Invoice, id).await?;
        if rows.is_empty() {
            return Ok(FinalizeOutcome::NoLines);
        }
        let totals = document_totals(&rows);
        if totals.total.is_zero() {
            return Ok(FinalizeOutcome::ZeroTotal);
        }
        if let Some(credited_id) = head.credited_invoice_id {
            // Locked so two credit notes of one invoice are checked one
            // after the other.
            sqlx::query("SELECT id FROM invoices WHERE id = $1 FOR UPDATE")
                .bind(credited_id)
                .execute(&mut *tx)
                .await?;
            let invoice =
                document_totals(&get_lines(&mut tx, LineTable::Invoice, credited_id).await?);
            let others: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM invoices
                 WHERE credited_invoice_id = $1 AND status = 'final' AND id <> $2",
            )
            .bind(credited_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            let mut credits = vec![totals.clone()];
            for other in others {
                credits.push(document_totals(
                    &get_lines(&mut tx, LineTable::Invoice, other).await?,
                ));
            }
            if credits_exceed(&invoice, &credits) {
                return Ok(FinalizeOutcome::CreditExceedsInvoice);
            }
        }
        if !credit_note {
            let (unusable,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM invoice_lines l JOIN taxes tx ON tx.id = l.tax_id
                 WHERE l.invoice_id = $1 AND (tx.deleted_at IS NOT NULL OR tx.status <> 'active')",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if unusable > 0 {
                return Ok(FinalizeOutcome::UnusableTax);
            }
        }
        ensure_open(&mut tx, head.invoice_date).await?;
        let settings = settings_on(&mut tx).await?;
        let (Some(journal_id), Some(receivable), Some(default_revenue), Some(default_vat)) = (
            settings.sales_journal_id,
            settings.receivable_account_id,
            settings.revenue_account_id,
            settings.vat_account_id,
        ) else {
            return Ok(FinalizeOutcome::SettingsIncomplete);
        };
        let (journal_active,): (bool,) =
            // FOR UPDATE before the counter: posting locks the journal the
            // same way, so finalizations queue in one order (no deadlock).
            sqlx::query_as("SELECT is_active FROM accounting_journals WHERE id = $1 FOR UPDATE")
                .bind(journal_id)
                .fetch_one(&mut *tx)
                .await?;
        if !journal_active {
            return Ok(FinalizeOutcome::JournalInactive);
        }
        // FOR SHARE: the year cannot be closed until this is committed.
        let year: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, status = 'open' FROM accounting_fiscal_years
             WHERE $1 BETWEEN start_date AND end_date FOR SHARE",
        )
        .bind(head.invoice_date)
        .fetch_optional(&mut *tx)
        .await?;
        let fiscal_year_id = match year {
            None => return Ok(FinalizeOutcome::NoFiscalYear),
            Some((_, false)) => return Ok(FinalizeOutcome::ClosedFiscalYear),
            Some((id, true)) => id,
        };
        let Some(customer) = customer_facts(&mut tx, head.customer_id).await? else {
            return Ok(FinalizeOutcome::CustomerNotFound);
        };
        // The currency and its rate on the invoice date (docs/currency.md):
        // the entry is in company currency, the VAT calculated on the
        // converted base of each rate.
        let currency =
            match finalize_currency(&mut tx, DocumentTable::Invoices, id, head.invoice_date).await?
            {
                Resolved::Refused(message) => return Ok(FinalizeOutcome::Rule(message)),
                Resolved::Company(c) => (c, false),
                Resolved::Foreign(c) => (c, true),
            };
        let (currency, foreign) = currency;
        let doc_rows = rows.clone();
        let rows = if foreign {
            company_rows(&rows, &currency.rate)
        } else {
            rows
        };
        let doc_totals = totals.clone();
        let totals = document_totals(&rows);

        // Revenue per account (the product's, else the settings'), VAT per
        // account (the tax's, else the settings').
        let product_ids: Vec<Uuid> = rows.iter().filter_map(|r| r.product_id).collect();
        let product_accounts: HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT id, revenue_account_id FROM products
             WHERE id = ANY($1) AND revenue_account_id IS NOT NULL",
        )
        .bind(&product_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
        let tax_ids: Vec<Uuid> = totals.breakdown.iter().map(|v| v.tax_id).collect();
        let tax_accounts: HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT id, account_id FROM taxes WHERE id = ANY($1) AND account_id IS NOT NULL",
        )
        .bind(&tax_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
        let mut revenue = group_revenue(&rows, &product_accounts, default_revenue);
        let mut vat = group_vat(&totals, &tax_accounts, default_vat);
        // Margin scheme (art. 58 §4 WBTW): the invoice shows no VAT, the
        // VAT on the margin moves from revenue to the VAT account; what is
        // posted is kept on the lines so the return reads the same.
        let customer_json = customer_copy(&mut tx, &customer, &head.language).await?;
        let margin_taxes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM taxes WHERE id = ANY($1) AND supply_kind = 'margin'",
        )
        .bind(rows.iter().map(|r| r.tax_id).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await?;
        if !margin_taxes.is_empty() && foreign {
            return Ok(FinalizeOutcome::Rule(MARGIN_IN_COMPANY_CURRENCY));
        }
        if !margin_taxes.is_empty() {
            match margin_postings(
                &mut tx,
                &rows,
                &margin_taxes,
                MarginDocument {
                    credit_note,
                    credited_invoice_id: head.credited_invoice_id,
                    customer_id: customer.id,
                    customer: &customer_json,
                    date: head.invoice_date,
                    invoice_id: id,
                },
            )
            .await?
            {
                Err(outcome) => return Ok(outcome),
                Ok(postings) => {
                    for (row, posted) in postings {
                        sqlx::query(
                            "UPDATE invoice_lines
                             SET margin_base = $2, margin_vat = $3, margin_purchase = $4
                             WHERE id = $1",
                        )
                        .bind(row.id)
                        .bind(&posted.base)
                        .bind(&posted.vat)
                        .bind(&posted.purchase)
                        .execute(&mut *tx)
                        .await?;
                        let account = row
                            .product_id
                            .and_then(|p| product_accounts.get(&p).copied())
                            .unwrap_or(default_revenue);
                        add_to(&mut revenue, account, &-posted.vat.clone());
                        // The tax's own VAT account, like other VAT lines.
                        let vat_account = tax_accounts
                            .get(&row.tax_id)
                            .copied()
                            .unwrap_or(default_vat);
                        add_to(&mut vat, vat_account, &posted.vat);
                    }
                }
            }
        }
        let mut accounts: Vec<Uuid> = revenue.iter().chain(vat.iter()).map(|(a, _)| *a).collect();
        accounts.push(receivable);
        accounts.sort();
        accounts.dedup();
        let usable: Vec<(bool,)> = sqlx::query_as(
            "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = ANY($1)
             FOR SHARE",
        )
        .bind(&accounts)
        .fetch_all(&mut *tx)
        .await?;
        if usable.len() != accounts.len() || usable.iter().any(|(ok,)| !ok) {
            return Ok(FinalizeOutcome::UnusableAccount);
        }

        let year = head.invoice_date.year();
        let number = next_document_number(&mut tx, "invoice", year).await?;
        // The counter row is now locked: no other document of this series
        // becomes final until this transaction ends.
        let (last_date,): (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT max(invoice_date) FROM invoices WHERE status = 'final' AND year = $1",
        )
        .bind(year)
        .fetch_one(&mut *tx)
        .await?;
        if last_date.is_some_and(|last| last > head.invoice_date) {
            return Ok(FinalizeOutcome::DateBeforeLastFinal);
        }
        let display = format!(
            "{year}/{}",
            crate::common::utils::document_number(number.into())
        );
        // The payment reference of the company's pack: the Belgian
        // structured reference, none in Hungary (decision 12).
        let payment_reference = crate::countries::pack_for(&mut tx)
            .await?
            .payment_reference(year, number);
        let seller = seller_copy(&mut tx, &settings).await?;
        let filled = |key: &str| {
            seller
                .get(key)
                .and_then(|v| v.as_str())
                .is_some_and(|v| !v.trim().is_empty())
        };
        if !(filled("name") && filled("address") && filled("vat_number")) {
            return Ok(FinalizeOutcome::SellerIncomplete);
        }
        let description: String = format!("{display} {}", customer.name)
            .chars()
            .take(255)
            .collect();
        let entry = sqlx::query_as::<_, JournalEntry>(
            "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(journal_id)
        .bind(fiscal_year_id)
        .bind(head.invoice_date)
        .bind(&description)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        let mut lines = entry_lines(
            credit_note,
            customer.id,
            receivable,
            &totals.total,
            &revenue,
            &vat,
        );
        if foreign {
            // The same entry in the document currency gives the foreign
            // amount of each line.
            let doc_revenue = group_revenue(&doc_rows, &product_accounts, default_revenue);
            let doc_vat = group_vat(&doc_totals, &tax_accounts, default_vat);
            let document = entry_lines(
                credit_note,
                customer.id,
                receivable,
                &doc_totals.total,
                &doc_revenue,
                &doc_vat,
            );
            with_amount_currency(&mut lines, &document, &currency.code);
        }
        let input = JournalEntryUserInput {
            id: Some(entry.id),
            journal_id,
            entry_date: head.invoice_date,
            description,
            lines,
        };
        insert_entry_lines(&mut tx, entry.id, &input).await?;
        let posted = number_and_post(&mut tx, &entry, sub).await?;
        // The company totals first: a final document in another currency
        // must have them (check constraint).
        if foreign {
            sqlx::query(
                "UPDATE invoices SET total_net_company = $2, total_vat_company = $3,
                     total_company = $4
                 WHERE id = $1",
            )
            .bind(id)
            .bind(&totals.total_net)
            .bind(&totals.total_vat)
            .bind(&totals.total)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "UPDATE invoices SET status = 'final', number = $2, year = $3,
                 structured_reference = $4, seller = $5, customer = $6, total_net = $7,
                 total_vat = $8, total = $9, journal_entry_id = $10, finalized_at = now(),
                 finalized_by_id = $11, updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .bind(number)
        .bind(year)
        .bind(payment_reference)
        .bind(&seller)
        .bind(&customer_json)
        .bind(&doc_totals.total_net)
        .bind(&doc_totals.total_vat)
        .bind(&doc_totals.total)
        .bind(posted.id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        record_entry_grids(&mut tx, posted.id).await?;
        tx.commit().await?;
        Ok(FinalizeOutcome::Finalized)
    }

    async fn invoice_taxes(&self, id: Uuid) -> RepositoryResult<Vec<Uuid>> {
        Ok(
            sqlx::query_scalar("SELECT DISTINCT tax_id FROM invoice_lines WHERE invoice_id = $1")
                .bind(id)
                .fetch_all(self)
                .await?,
        )
    }

    async fn credit(
        &self,
        id: Uuid,
        date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<CreditOutcome> {
        let mut tx = self.begin().await?;
        let (kind, status, customer_id, language, sales_order_id): (
            String,
            String,
            Uuid,
            String,
            Option<Uuid>,
        ) = sqlx::query_as(
            "SELECT kind, status, customer_id, language, sales_order_id
             FROM invoices WHERE id = $1 FOR SHARE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if kind != "invoice" || status != "final" {
            return Ok(CreditOutcome::NotCreditable);
        }
        let (credit_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language,
                 credited_invoice_id, sales_order_id, created_by_id)
             VALUES ('credit_note', $1, $2, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(customer_id)
        .bind(date)
        .bind(&language)
        .bind(id)
        .bind(sales_order_id)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        copy_lines(
            &mut tx,
            LineTable::Invoice,
            id,
            LineTable::Invoice,
            credit_id,
        )
        .await?;
        // The rate of the invoice: the two net to zero in company currency.
        copy_currency(
            &mut tx,
            DocumentTable::Invoices,
            id,
            DocumentTable::Invoices,
            credit_id,
            true,
        )
        .await?;
        tx.commit().await?;
        Ok(CreditOutcome::Created(credit_id))
    }
}

/// The sales document a margin-scheme posting belongs to.
struct MarginDocument<'a> {
    credit_note: bool,
    credited_invoice_id: Option<Uuid>,
    customer_id: Uuid,
    customer: &'a Value,
    date: NaiveDate,
    invoice_id: Uuid,
}

/// What each margin-scheme line of a document posts (docs/vat-regimes.md):
/// the VAT on its margin; nothing when exported outside the EU (art. 39
/// WBTW); for a credit note of an invoice, what it takes back of that
/// invoice's margin.
async fn margin_postings<'r>(
    conn: &mut sqlx::PgConnection,
    rows: &'r [SalesLineRow],
    margin_taxes: &[Uuid],
    doc: MarginDocument<'_>,
) -> RepositoryResult<Result<Vec<(&'r SalesLineRow, MarginPosted)>, FinalizeOutcome>> {
    use crate::tenant::vat_return::margin::{margin_credit, margin_vat};
    // Peppol: one VAT subtotal per category carries one exemption code, so
    // margin lines (VATEX-EU-F) cannot share an invoice with other E lines.
    let (mixed,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM invoice_lines l JOIN taxes t ON t.id = l.tax_id
             WHERE l.invoice_id = $1 AND t.tax_category = 'E'
               AND t.supply_kind IS DISTINCT FROM 'margin')",
    )
    .bind(doc.invoice_id)
    .fetch_one(&mut *conn)
    .await?;
    if mixed {
        return Ok(Err(FinalizeOutcome::MarginMixedWithExempt));
    }
    let Some(pack) = crate::countries::pack_for(&mut *conn)
        .await?
        .vat_return(doc.date)
    else {
        return Ok(Err(FinalizeOutcome::NoMarginScheme));
    };
    let Some(rate) = pack.margin_rate() else {
        return Ok(Err(FinalizeOutcome::NoMarginScheme));
    };
    let region = crate::tenant::vat_return::record::sale_region(
        conn,
        pack,
        doc.customer_id,
        doc.customer,
        doc.date,
    )
    .await?;
    let export = pack.margin_export(region);
    let zero = || MarginPosted {
        base: BigDecimal::zero().with_scale(2),
        vat: BigDecimal::zero().with_scale(2),
        purchase: BigDecimal::zero().with_scale(2),
    };
    let cost_of = |row: &SalesLineRow| {
        crate::tenant::vat_return::record::margin_cost(
            Some(crate::tenant::vat_return::pack::Supply::Margin),
            row,
        )
        .unwrap_or_default()
    };
    let mut postings = Vec::new();
    for tax in margin_taxes {
        let mine: Vec<&SalesLineRow> = rows.iter().filter(|r| r.tax_id == *tax).collect();
        if export {
            postings.extend(mine.into_iter().map(|row| (row, zero())));
            continue;
        }
        // A credit note of an invoice: the difference against the sale.
        if doc.credit_note
            && let Some(credited) = doc.credited_invoice_id
        {
            let sold: Vec<SalesLineRow> = get_lines(&mut *conn, LineTable::Invoice, credited)
                .await?
                .into_iter()
                .filter(|r| r.tax_id == *tax)
                .collect();
            let (base, vat, purchase): (
                Option<BigDecimal>,
                Option<BigDecimal>,
                Option<BigDecimal>,
            ) = sqlx::query_as(
                "SELECT sum(margin_base), sum(margin_vat), sum(margin_purchase)
                     FROM invoice_lines WHERE invoice_id = $1 AND tax_id = $2",
            )
            .bind(credited)
            .bind(tax)
            .fetch_one(&mut *conn)
            .await?;
            if let (false, Some(base), Some(vat), Some(purchase)) =
                (sold.is_empty(), base, vat, purchase)
            {
                let sale: BigDecimal = sold.iter().map(|r| r.net.clone()).sum();
                let cost: BigDecimal = sold.iter().map(cost_of).sum();
                let (before,): (Option<BigDecimal>,) = sqlx::query_as(
                    "SELECT sum(l.net) FROM invoice_lines l JOIN invoices i ON i.id = l.invoice_id
                     WHERE i.credited_invoice_id = $1 AND i.status = 'final'
                       AND i.id <> $2 AND l.tax_id = $3",
                )
                .bind(credited)
                .bind(doc.invoice_id)
                .bind(tax)
                .fetch_one(&mut *conn)
                .await?;
                let amount: BigDecimal = mine.iter().map(|r| r.net.clone()).sum();
                let back = margin_credit(
                    &rate,
                    &sale,
                    &cost,
                    &MarginPosted {
                        base,
                        vat,
                        purchase,
                    },
                    &before.unwrap_or_default(),
                    &amount,
                );
                // All on the first line of the tax: the totals are what
                // the entry and the return use.
                for (n, row) in mine.into_iter().enumerate() {
                    postings.push((row, if n == 0 { back.clone() } else { zero() }));
                }
                continue;
            }
        }
        for row in mine {
            if row.purchase_price.is_none() {
                return Ok(Err(FinalizeOutcome::MarginWithoutPurchasePrice));
            }
            let cost = cost_of(row);
            let m = margin_vat(&rate, &row.net, &cost);
            postings.push((
                row,
                MarginPosted {
                    base: m.base,
                    vat: m.vat,
                    purchase: cost.with_scale(2),
                },
            ));
        }
    }
    Ok(Ok(postings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn test_entry_lines_balance_and_swap_for_credit_notes() {
        let (customer, receivable, revenue, vat) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let lines = entry_lines(
            false,
            customer,
            receivable,
            &d("121.00"),
            &[(revenue, d("100.00"))],
            &[(vat, d("21.00")), (Uuid::now_v7(), d("0.00"))],
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(
            (lines[0].debit.clone(), lines[0].customer_id),
            (d("121.00"), Some(customer))
        );
        assert_eq!(lines[1].credit, d("100.00"));
        assert_eq!(lines[2].credit, d("21.00"));
        let debit: BigDecimal = lines.iter().map(|l| l.debit.clone()).sum();
        let credit: BigDecimal = lines.iter().map(|l| l.credit.clone()).sum();
        assert_eq!(debit, credit);

        let swapped = entry_lines(
            true,
            customer,
            receivable,
            &d("121.00"),
            &[(revenue, d("100.00"))],
            &[(vat, d("21.00"))],
        );
        assert_eq!(swapped[0].credit, d("121.00"));
        assert_eq!(swapped[0].debit, d("0"));
        assert_eq!(swapped[1].debit, d("100.00"));
    }
}
