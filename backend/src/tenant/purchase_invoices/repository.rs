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
use crate::tenant::invoices::repository::{CreditOutcome, FinalizeOutcome};
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::journal_entries::dto::user_input::JournalEntryUserInput;
use crate::tenant::journal_entries::model::JournalEntry;
use crate::tenant::journal_entries::repository::{
    insert_lines as insert_entry_lines, number_and_post,
};
use crate::tenant::purchase_invoices::calc::{
    PurchaseAccounts, PurchaseLineAmounts, PurchaseTotals, entry_lines, purchase_totals,
};
use crate::tenant::purchase_invoices::dto::{PurchaseDraft, PurchaseDraftLine};
use crate::tenant::purchase_invoices::model::{
    AttachmentFile, AttachmentInfo, PurchaseInvoiceFull, PurchaseInvoiceResolved, PurchaseLine,
    PurchaseVatView, SupplierFacts,
};
use crate::tenant::purchase_invoices::order_links;
use crate::tenant::sales::calc::credits_exceed;
use crate::tenant::sales::query::{PurchaseInvoiceFilterBy, PurchaseInvoiceOrderBy};
use crate::tenant::sales::repository::{next_document_number, paged};
use crate::tenant::settlement::{Settled, payments_on};
use crate::tenant::vat_return::lock::{booking_date, locked_until};
use crate::tenant::vat_return::record::record_entry_grids;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use serde_json::Value;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use std::sync::LazyLock;
use uuid::Uuid;

/// A file to attach.
#[derive(Clone, Debug, PartialEq)]
pub struct AttachmentUpload {
    pub file_name: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait PurchaseInvoicesRepository: Send + Sync {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<PurchaseInvoiceFull>;
    async fn get_paged(
        &self,
        query: &ResourceQuery<PurchaseInvoiceOrderBy, PurchaseInvoiceFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<PurchaseInvoiceResolved>)>;
    /// The contact when it exists and is not deleted.
    async fn supplier(&self, id: Uuid) -> RepositoryResult<Option<SupplierFacts>>;
    async fn insert_draft(
        &self,
        draft: PurchaseDraft,
        sub: Uuid,
    ) -> RepositoryResult<PurchaseInvoiceFull>;
    /// Replaces header and lines of a draft; RowNotFound when it is final.
    async fn update_draft(&self, draft: PurchaseDraft) -> RepositoryResult<PurchaseInvoiceFull>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()>;
    /// Numbers the draft, copies the supplier, stores the totals and posts
    /// the journal entry, in one transaction.
    async fn finalize(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<FinalizeOutcome>;
    /// The taxes used on the lines of a purchase invoice (its credit notes
    /// may only use these).
    async fn invoice_taxes(&self, id: Uuid) -> RepositoryResult<Vec<Uuid>>;
    /// A draft credit note with the lines of a final purchase invoice.
    async fn credit(
        &self,
        id: Uuid,
        supplier_number: String,
        date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<CreditOutcome>;
    async fn add_attachment(
        &self,
        purchase_invoice_id: Uuid,
        file: AttachmentUpload,
        sub: Uuid,
    ) -> RepositoryResult<AttachmentInfo>;
    async fn get_attachment(&self, id: Uuid) -> RepositoryResult<AttachmentFile>;
    async fn delete_attachment(&self, id: Uuid) -> RepositoryResult<()>;
}

static SELECT: LazyLock<String> = LazyLock::new(|| {
    "SELECT p.id, p.kind, p.number, p.year,
        CASE WHEN p.number IS NULL THEN NULL
             ELSE j.code || '/' || p.year || '/' || lpad(p.number::TEXT, greatest(5, length(p.number::TEXT)), '0') END
            as display_number,
        p.supplier_id,
        coalesce(p.supplier ->> 'name', c.name) as supplier_name,
        p.supplier_number, p.invoice_date, p.due_date, p.reverse_charge, p.status,
        p.credited_invoice_id,
        CASE WHEN cp.number IS NULL THEN NULL
             ELSE cj.code || '/' || cp.year || '/' || lpad(cp.number::TEXT, greatest(5, length(cp.number::TEXT)), '0') END
            as credited_invoice_display_number,
        p.purchase_order_id,
        CASE WHEN po.id IS NULL THEN NULL
             ELSE 'P' || po.year || '/' || lpad(po.number::TEXT, greatest(5, length(po.number::TEXT)), '0') END
            as purchase_order_display_number,
        p.journal_entry_id,
        CASE WHEN e.number IS NULL THEN NULL
             ELSE j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0') END
            as journal_entry_display_number,
        e.entry_date as booking_date,
        p.notes, p.payment_reference, p.finalized_at,
        coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
        p.created_at, p.updated_at,
        coalesce(p.total_net, t.total_net) as total_net,
        coalesce(p.total_vat, t.total_vat) as total_vat,
        coalesce(p.total_deductible_vat, t.total_deductible_vat) as total_deductible_vat,
        coalesce(p.total, (t.total_net + t.total_vat)::NUMERIC(15, 2)) as total,
        CASE WHEN p.reverse_charge THEN coalesce(p.total_net, t.total_net)
             ELSE coalesce(p.total, (t.total_net + t.total_vat)::NUMERIC(15, 2)) END
            as total_payable,
        oa.open_amount, oa.payment_status,
        (pd.id IS NOT NULL) as peppol_received,
        p.currency_code::text AS currency_code, p.currency_rate, p.currency_rate_date,
        p.currency_rate_manual, p.total_net_company, p.total_vat_company,
        p.total_deductible_vat_company, p.total_company, oa.open_amount_company,
        CASE WHEN pd.ubl_total IS NOT NULL
                  AND pd.ubl_total <> CASE WHEN p.reverse_charge THEN coalesce(p.total_net, t.total_net)
                       ELSE coalesce(p.total, (t.total_net + t.total_vat)::NUMERIC(15, 2)) END
             THEN CASE WHEN p.reverse_charge THEN coalesce(p.total_net, t.total_net)
                       ELSE coalesce(p.total, (t.total_net + t.total_vat)::NUMERIC(15, 2)) END
                  - pd.ubl_total END as peppol_total_difference,
        pd.ubl_total as peppol_ubl_total
    FROM purchase_invoices p
    LEFT JOIN peppol_documents pd ON pd.purchase_invoice_id = p.id AND pd.direction = 'in'
    LEFT JOIN purchase_invoice_open_amounts oa ON oa.id = p.id
    JOIN customers c ON c.id = p.supplier_id
    LEFT JOIN users u ON u.id = p.created_by_id
    LEFT JOIN accounting_entries e ON e.id = p.journal_entry_id
    LEFT JOIN accounting_journals j ON j.id = e.journal_id
    LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
    LEFT JOIN purchase_invoices cp ON cp.id = p.credited_invoice_id
    LEFT JOIN purchase_orders po ON po.id = p.purchase_order_id
    LEFT JOIN accounting_entries ce ON ce.id = cp.journal_entry_id
    LEFT JOIN accounting_journals cj ON cj.id = ce.journal_id
    LEFT JOIN LATERAL (
        SELECT coalesce(sum(g.base), 0)::NUMERIC(15, 2) as total_net,
               coalesce(sum(g.vat), 0)::NUMERIC(15, 2) as total_vat,
               coalesce(sum(least(g.ded, g.vat)), 0)::NUMERIC(15, 2) as total_deductible_vat
        FROM (SELECT sum(l.net) as base,
                     round(sum(l.net) * coalesce(l.vat_rate, 0) / 100, 2) as vat,
                     round(sum(l.net * l.deductible_percent) * coalesce(l.vat_rate, 0) / 10000, 2)
                         as ded
              FROM purchase_invoice_lines l WHERE l.purchase_invoice_id = p.id
              GROUP BY l.tax_id, l.vat_rate) g
    ) t ON TRUE"
        .to_string()
});

pub(crate) async fn lines_on(
    conn: &mut PgConnection,
    id: Uuid,
) -> RepositoryResult<Vec<PurchaseLine>> {
    Ok(sqlx::query_as::<_, PurchaseLine>(
        "SELECT l.id, l.line_no, l.description, l.quantity, l.unit_price, l.tax_id, l.tax_label,
             l.vat_rate, l.deductible_percent, l.expense_account_id,
             a.code || ' ' || a.name as expense_account, l.net, l.purchase_order_line_id
         FROM purchase_invoice_lines l
         JOIN accounting_accounts a ON a.id = l.expense_account_id
         WHERE l.purchase_invoice_id = $1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?)
}

fn amounts(lines: &[PurchaseLine]) -> Vec<PurchaseLineAmounts> {
    lines
        .iter()
        .map(|l| PurchaseLineAmounts {
            tax_id: l.tax_id,
            rate: l.vat_rate.clone(),
            net: l.net.clone(),
            deductible_percent: l.deductible_percent.clone(),
            expense_account_id: l.expense_account_id,
        })
        .collect()
}

pub(crate) fn totals_of(lines: &[PurchaseLine], reverse_charge: bool) -> PurchaseTotals {
    purchase_totals(&amounts(lines), reverse_charge)
}

/// The lines of a foreign document with their nets in company currency
/// (the base of each tax converted once, docs/currency.md).
pub fn company_lines(lines: &[PurchaseLine], rate: &BigDecimal) -> Vec<PurchaseLine> {
    let nets = company_nets(
        &lines
            .iter()
            .map(|l| (l.tax_id, l.net.clone()))
            .collect::<Vec<_>>(),
        rate,
    );
    lines
        .iter()
        .zip(nets)
        .map(|(line, net)| PurchaseLine {
            net,
            ..line.clone()
        })
        .collect()
}

/// The cost per expense account as posted in `entry_id` (positive; the
/// costs of a credit note are credits), for the accounts of `computed` in
/// its order. What is posted is the record: the split of the
/// non-deductible VAT changed (issue #9), so a document posted before
/// would otherwise get other amounts per account when recomputed. When the
/// entry's lines on those accounts do not add up to the computed costs
/// (an expense account that also carries VAT), `computed` is kept.
pub(crate) async fn posted_costs(
    conn: &mut PgConnection,
    entry_id: Uuid,
    credit_note: bool,
    computed: &[(Uuid, BigDecimal)],
) -> RepositoryResult<Vec<(Uuid, BigDecimal)>> {
    let accounts: Vec<Uuid> = computed.iter().map(|(a, _)| *a).collect();
    let posted: Vec<(Uuid, BigDecimal)> = sqlx::query_as(
        "SELECT account_id, sum(debit - credit) FROM accounting_entry_lines
         WHERE entry_id = $1 AND customer_id IS NULL AND account_id = ANY($2)
         GROUP BY account_id",
    )
    .bind(entry_id)
    .bind(&accounts)
    .fetch_all(&mut *conn)
    .await?;
    let costs: Vec<(Uuid, BigDecimal)> = computed
        .iter()
        .map(|(account, _)| {
            let amount = posted
                .iter()
                .find(|(a, _)| a == account)
                .map(|(_, v)| if credit_note { -v.clone() } else { v.clone() })
                .unwrap_or_else(BigDecimal::zero);
            (*account, amount.with_scale(2))
        })
        .collect();
    let sum = |list: &[(Uuid, BigDecimal)]| list.iter().map(|(_, v)| v).sum::<BigDecimal>();
    Ok(if sum(&costs) == sum(computed) {
        costs
    } else {
        computed.to_vec()
    })
}

/// The lines of a document as far as its amounts go, in a fixed order: a
/// credit note with the same lines as its invoice reverses it whole.
fn same_amounts(a: &[PurchaseLine], b: &[PurchaseLine]) -> bool {
    let key = |lines: &[PurchaseLine]| {
        let mut list: Vec<_> = lines
            .iter()
            .map(|l| {
                (
                    l.tax_id,
                    l.vat_rate.clone(),
                    l.net.clone(),
                    l.deductible_percent.clone(),
                    l.expense_account_id,
                )
            })
            .collect();
        list.sort();
        list
    };
    key(a) == key(b)
}

async fn full_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<PurchaseInvoiceFull> {
    let mut invoice = sqlx::query_as::<_, PurchaseInvoiceResolved>(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        *SELECT
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let (supplier_copy,): (Option<Value>,) =
        sqlx::query_as("SELECT supplier FROM purchase_invoices WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    let lines = lines_on(conn, id).await?;
    let attachments = sqlx::query_as::<_, AttachmentInfo>(
        "SELECT id, purchase_invoice_id, file_name, content_type, size, sha256, created_at
         FROM purchase_invoice_attachments WHERE purchase_invoice_id = $1 ORDER BY created_at, id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let totals = totals_of(&lines, invoice.reverse_charge);
    if invoice.is_draft() {
        invoice.total_net = totals.vat.total_net.clone();
        invoice.total_vat = totals.vat.total_vat.clone();
        invoice.total_deductible_vat = totals.total_deductible_vat.clone();
        invoice.total = totals.vat.total.clone();
        invoice.total_payable = totals.payable.clone();
        invoice.peppol_total_difference = invoice
            .peppol_ubl_total
            .as_ref()
            .map(|ubl| &invoice.total_payable - ubl)
            .filter(|d| !d.is_zero());
    }
    let vat_breakdown = totals
        .vat
        .breakdown
        .iter()
        .zip(&totals.deductible)
        .map(|(v, deductible)| PurchaseVatView {
            tax_id: v.tax_id,
            description: lines
                .iter()
                .find(|l| l.tax_id == v.tax_id)
                .map(|l| l.tax_label.clone())
                .unwrap_or_default(),
            rate: v.rate.clone(),
            base: v.base.clone(),
            vat: v.vat.clone(),
            deductible_vat: deductible.clone(),
        })
        .collect();
    Ok(PurchaseInvoiceFull {
        invoice,
        lines,
        vat_breakdown,
        attachments,
        supplier_copy,
        payments: payments_on(conn, Settled::Purchase, id).await?,
    })
}

/// Inserts lines with a copy of their tax rate and name: from the tax
/// itself, or for a credit note (`copies_from` = the credited invoice) from
/// the line of that invoice with the same tax.
pub(crate) async fn insert_lines(
    conn: &mut PgConnection,
    id: Uuid,
    lines: &[PurchaseDraftLine],
    copies_from: Option<Uuid>,
) -> RepositoryResult<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let line_nos: Vec<i32> = (1..=i32::try_from(lines.len())?).collect();
    let descriptions: Vec<String> = lines.iter().map(|l| l.description.clone()).collect();
    let quantities: Vec<BigDecimal> = lines.iter().map(|l| l.quantity.clone()).collect();
    let prices: Vec<BigDecimal> = lines.iter().map(|l| l.unit_price.clone()).collect();
    let taxes: Vec<Uuid> = lines.iter().map(|l| l.tax_id).collect();
    let percents: Vec<BigDecimal> = lines.iter().map(|l| l.deductible_percent.clone()).collect();
    let accounts: Vec<Uuid> = lines.iter().map(|l| l.expense_account_id).collect();
    let nets: Vec<BigDecimal> = lines.iter().map(|l| l.net.clone()).collect();
    let links: Vec<Option<Uuid>> = lines.iter().map(|l| l.purchase_order_line_id).collect();
    let inserted = sqlx::query(
        "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity,
             unit_price, tax_id, vat_rate, tax_label, deductible_percent, expense_account_id, net,
             purchase_order_line_id)
         SELECT $1, t.line_no, t.description, t.quantity, t.unit_price, t.tax_id, tx.vat_rate,
             tx.tax_label, t.percent, t.account, t.net, t.link
         FROM UNNEST($2::INT[], $3::TEXT[], $4::NUMERIC[], $5::NUMERIC[], $6::UUID[],
                     $7::NUMERIC[], $8::UUID[], $9::NUMERIC[], $11::UUID[])
             AS t(line_no, description, quantity, unit_price, tax_id, percent, account, net, link)
         JOIN (
             SELECT id as tax_id, CASE WHEN is_rate_applicable THEN rate END as vat_rate,
                 description as tax_label
             FROM taxes WHERE $10::UUID IS NULL
             UNION ALL
             (SELECT DISTINCT ON (tax_id) tax_id, vat_rate, tax_label
              FROM purchase_invoice_lines WHERE purchase_invoice_id = $10 ORDER BY tax_id, line_no)
         ) tx ON tx.tax_id = t.tax_id",
    )
    .bind(id)
    .bind(line_nos)
    .bind(descriptions)
    .bind(quantities)
    .bind(prices)
    .bind(taxes)
    .bind(percents)
    .bind(accounts)
    .bind(nets)
    .bind(copies_from)
    .bind(links)
    .execute(&mut *conn)
    .await?;
    // A tax that is not found would silently drop its line.
    if usize::try_from(inserted.rows_affected()).ok() != Some(lines.len()) {
        return Err(sqlx::Error::RowNotFound.into());
    }
    Ok(())
}

/// What draft lines hold per purchase order line.
fn held(lines: &[PurchaseDraftLine]) -> std::collections::HashMap<Uuid, BigDecimal> {
    order_links::quantities_per_order_line(
        lines
            .iter()
            .map(|l| (l.purchase_order_line_id, &l.quantity)),
    )
}

#[async_trait]
impl PurchaseInvoicesRepository for PgPool {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<PurchaseInvoiceFull> {
        let mut conn = self.acquire().await?;
        full_on(&mut conn, id).await
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<PurchaseInvoiceOrderBy, PurchaseInvoiceFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<PurchaseInvoiceResolved>)> {
        paged(
            self,
            &SELECT,
            "d.invoice_date DESC, d.created_at DESC",
            query,
        )
        .await
    }

    async fn supplier(&self, id: Uuid) -> RepositoryResult<Option<SupplierFacts>> {
        Ok(sqlx::query_as::<_, SupplierFacts>(
            "SELECT id, name, is_supplier, payment_days, vat_number, expense_account_id
             FROM customers WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(self)
        .await?)
    }

    async fn insert_draft(
        &self,
        draft: PurchaseDraft,
        sub: Uuid,
    ) -> RepositoryResult<PurchaseInvoiceFull> {
        let mut tx = self.begin().await?;
        // A bill made from a purchase order: the order first, so what is
        // billed of its lines cannot change while the lines are checked.
        if let Some(order_id) = draft.purchase_order_id {
            order_links::lock_order(&mut tx, order_id).await?;
            let supplier: Uuid =
                sqlx::query_scalar("SELECT supplier_id FROM purchase_orders WHERE id = $1")
                    .bind(order_id)
                    .fetch_one(&mut *tx)
                    .await?;
            if supplier != draft.supplier_id {
                return Err(RepositoryError::VatRule(order_links::ORDER_SUPPLIER));
            }
        }
        order_links::check(
            &mut tx,
            None,
            draft.purchase_order_id,
            None,
            &held(&draft.lines),
        )
        .await?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date,
                 due_date, reverse_charge, notes, created_by_id, payment_reference,
                 purchase_order_id)
             VALUES ('invoice', $1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
        )
        .bind(draft.supplier_id)
        .bind(&draft.supplier_number)
        .bind(draft.invoice_date)
        .bind(draft.due_date)
        .bind(draft.reverse_charge)
        .bind(&draft.notes)
        .bind(sub)
        .bind(&draft.payment_reference)
        .bind(draft.purchase_order_id)
        .fetch_one(&mut *tx)
        .await?;
        insert_lines(&mut tx, id, &draft.lines, None).await?;
        store_draft(
            &mut tx,
            DocumentTable::PurchaseInvoices,
            id,
            draft.invoice_date,
            &draft.currency,
        )
        .await?;
        let invoice = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(invoice)
    }

    async fn update_draft(
        &self,
        mut draft: PurchaseDraft,
    ) -> RepositoryResult<PurchaseInvoiceFull> {
        let id = draft.id.ok_or(sqlx::Error::RowNotFound)?;
        let mut tx = self.begin().await?;
        let current: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT supplier_id, purchase_order_id FROM purchase_invoices WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((supplier_id, purchase_order_id)) = current else {
            return Err(sqlx::Error::RowNotFound.into());
        };
        if let Some(order_id) = purchase_order_id {
            order_links::lock_order(&mut tx, order_id).await?;
            if supplier_id != draft.supplier_id {
                return Err(RepositoryError::VatRule(order_links::ORDER_SUPPLIER));
            }
        }
        let updated: Option<(Option<Uuid>,)> = sqlx::query_as(
            "UPDATE purchase_invoices SET supplier_id = $2, supplier_number = $3,
                 invoice_date = $4, due_date = $5, reverse_charge = $6, notes = $7,
                 payment_reference = $8, updated_at = clock_timestamp()
             WHERE id = $1 AND status = 'draft' RETURNING credited_invoice_id",
        )
        .bind(id)
        .bind(draft.supplier_id)
        .bind(&draft.supplier_number)
        .bind(draft.invoice_date)
        .bind(draft.due_date)
        .bind(draft.reverse_charge)
        .bind(&draft.notes)
        .bind(&draft.payment_reference)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((credited_invoice_id,)) = updated else {
            return Err(sqlx::Error::RowNotFound.into());
        };
        // A line whose link the client left out keeps the link of the
        // stored line at its position (an older client must not unlink a
        // bill of an order by saving it).
        if draft.lines.iter().any(|l| l.keep_order_link) {
            let stored: Vec<(i32, Option<Uuid>)> = sqlx::query_as(
                "SELECT line_no, purchase_order_line_id FROM purchase_invoice_lines
                 WHERE purchase_invoice_id = $1",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            for (i, line) in draft.lines.iter_mut().enumerate() {
                if line.keep_order_link {
                    let no = i32::try_from(i + 1)?;
                    line.purchase_order_line_id =
                        stored.iter().find(|(n, _)| *n == no).and_then(|(_, l)| *l);
                }
            }
        }
        order_links::check(
            &mut tx,
            Some(id),
            purchase_order_id,
            credited_invoice_id,
            &held(&draft.lines),
        )
        .await?;
        sqlx::query("DELETE FROM purchase_invoice_lines WHERE purchase_invoice_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        insert_lines(&mut tx, id, &draft.lines, credited_invoice_id).await?;
        if credited_invoice_id.is_none() {
            store_draft(
                &mut tx,
                DocumentTable::PurchaseInvoices,
                id,
                draft.invoice_date,
                &draft.currency,
            )
            .await?;
        }
        let invoice = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(invoice)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()> {
        let deleted =
            sqlx::query("DELETE FROM purchase_invoices WHERE id = $1 AND status = 'draft'")
                .bind(id)
                .execute(self)
                .await?;
        if deleted.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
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
            supplier_id: Uuid,
            supplier_number: String,
            credited_invoice_id: Option<Uuid>,
            invoice_date: NaiveDate,
            reverse_charge: bool,
            updated_at: DateTime<Utc>,
            purchase_order_id: Option<Uuid>,
        }
        let mut tx = self.begin().await?;
        // The purchase order first, then the bill: the order in which
        // saving a draft and linking a bill to an order take their locks,
        // so two of them never wait on each other.
        let order: Option<Option<Uuid>> =
            sqlx::query_scalar("SELECT purchase_order_id FROM purchase_invoices WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(Some(order_id)) = order {
            order_links::lock_order(&mut tx, order_id).await?;
        }
        let head = sqlx::query_as::<_, Head>(
            "SELECT kind, status, supplier_id, supplier_number, credited_invoice_id, invoice_date,
                 reverse_charge, updated_at, purchase_order_id
             FROM purchase_invoices WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if head.status != "draft" {
            return Ok(FinalizeOutcome::AlreadyFinal);
        }
        if head.updated_at != updated_at || Some(head.purchase_order_id) != order {
            return Ok(FinalizeOutcome::Changed);
        }
        let credit_note = head.kind == "credit_note";
        let lines = lines_on(&mut tx, id).await?;
        if lines.is_empty() {
            return Ok(FinalizeOutcome::NoLines);
        }
        // The three-way match of the purchase orders module, when built in
        // (ADR 0017): it locks the order and may refuse.
        if let Some(hook) = crate::modules::hooks::purchase_bills()
            && let Some(message) = hook.check_finalize(&mut tx, id).await?
        {
            return Ok(FinalizeOutcome::Rule(message));
        }
        let totals = totals_of(&lines, head.reverse_charge);
        if totals.vat.total.is_zero() {
            return Ok(FinalizeOutcome::ZeroTotal);
        }
        // The currency and its rate on the invoice date (docs/currency.md):
        // the entry is in company currency, the VAT calculated on the
        // converted base of each rate. A credit note keeps the invoice's.
        let (currency, foreign) = match finalize_currency(
            &mut tx,
            DocumentTable::PurchaseInvoices,
            id,
            head.invoice_date,
        )
        .await?
        {
            Resolved::Refused(message) => return Ok(FinalizeOutcome::Rule(message)),
            Resolved::Company(c) => (c, false),
            Resolved::Foreign(c) => (c, true),
        };
        let company = if foreign {
            company_lines(&lines, &currency.rate)
        } else {
            lines.clone()
        };
        let mut company_totals = totals_of(&company, head.reverse_charge);
        if let Some(credited_id) = head.credited_invoice_id {
            // Locked so two credit notes of one invoice are checked one
            // after the other.
            sqlx::query("SELECT id FROM purchase_invoices WHERE id = $1 FOR UPDATE")
                .bind(credited_id)
                .execute(&mut *tx)
                .await?;
            let invoice_lines = lines_on(&mut tx, credited_id).await?;
            let invoice = totals_of(&invoice_lines, false).vat;
            // A credit note of the whole invoice takes the costs per account
            // as the invoice posted them, so the two net to zero per account
            // also for an invoice posted under the earlier rounding.
            let invoice_entry: Option<Uuid> = sqlx::query_scalar(
                "SELECT journal_entry_id FROM purchase_invoices WHERE id = $1 AND status = 'final'",
            )
            .bind(credited_id)
            .fetch_one(&mut *tx)
            .await?;
            if let Some(entry) = invoice_entry
                && same_amounts(&lines, &invoice_lines)
            {
                company_totals.costs =
                    posted_costs(&mut tx, entry, false, &company_totals.costs).await?;
            }
            let others: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM purchase_invoices
                 WHERE credited_invoice_id = $1 AND status = 'final' AND id <> $2",
            )
            .bind(credited_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            let mut credits = vec![totals.vat.clone()];
            for other in others {
                credits.push(totals_of(&lines_on(&mut tx, other).await?, false).vat);
            }
            if credits_exceed(&invoice, &credits) {
                return Ok(FinalizeOutcome::CreditExceedsInvoice);
            }
        } else {
            let (unusable,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM purchase_invoice_lines l JOIN taxes tx ON tx.id = l.tax_id
                 WHERE l.purchase_invoice_id = $1
                   AND (tx.deleted_at IS NOT NULL OR tx.status <> 'active')",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if unusable > 0 {
                return Ok(FinalizeOutcome::UnusableTax);
            }
        }
        // A document received late, dated in a closed VAT period, is booked
        // on the first open day: it goes into the next return (the right
        // to deduct arises when the invoice is received, KB nr. 3 art. 3).
        let booking_date = booking_date(locked_until(&mut tx).await?, head.invoice_date);
        let late = booking_date != head.invoice_date;
        let settings = settings_on(&mut tx).await?;
        let (Some(journal_id), Some(payable), Some(deductible_vat)) = (
            settings.purchase_journal_id,
            settings.payable_account_id,
            settings.deductible_vat_account_id,
        ) else {
            return Ok(FinalizeOutcome::SettingsIncomplete);
        };
        let vat_payable = match (head.reverse_charge, settings.vat_account_id) {
            (false, _) => deductible_vat,
            (true, Some(account)) => account,
            (true, None) => return Ok(FinalizeOutcome::SettingsIncomplete),
        };
        // FOR UPDATE before the counter: posting locks the journal the same
        // way, so finalizations queue in one order (no deadlock).
        let (journal_active, journal_code): (bool, String) = sqlx::query_as(
            "SELECT is_active, code FROM accounting_journals WHERE id = $1 FOR UPDATE",
        )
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
        .bind(booking_date)
        .fetch_optional(&mut *tx)
        .await?;
        let fiscal_year_id = match year {
            None if late => return Ok(FinalizeOutcome::NoFiscalYearForLateBooking),
            None => return Ok(FinalizeOutcome::NoFiscalYear),
            Some((_, false)) if late => return Ok(FinalizeOutcome::NoFiscalYearForLateBooking),
            Some((_, false)) => return Ok(FinalizeOutcome::ClosedFiscalYear),
            Some((id, true)) => id,
        };
        let supplier: Option<(String, Value)> = sqlx::query_as(
            "SELECT c.name, jsonb_build_object('name', c.name, 'customer_type', c.customer_type,
                 'vat_number', c.vat_number, 'email', c.email, 'iban', c.iban, 'bic', c.bic,
                 'country_code', a.country_code)
             FROM customers c LEFT JOIN address a ON a.id = c.billing_address
             WHERE c.id = $1 AND c.deleted_at IS NULL",
        )
        .bind(head.supplier_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((supplier_name, supplier_copy)) = supplier else {
            return Ok(FinalizeOutcome::CustomerNotFound);
        };
        let accounts = PurchaseAccounts {
            payable,
            deductible_vat,
            vat_payable,
        };
        let mut entry_lines = entry_lines(
            credit_note,
            head.reverse_charge,
            head.supplier_id,
            accounts,
            &company_totals,
        );
        if foreign {
            let document = super::calc::entry_lines(
                credit_note,
                head.reverse_charge,
                head.supplier_id,
                accounts,
                &totals,
            );
            with_amount_currency(&mut entry_lines, &document, &currency.code);
        }
        let mut used: Vec<Uuid> = entry_lines.iter().map(|l| l.account_id).collect();
        used.sort();
        used.dedup();
        let usable: Vec<(bool,)> = sqlx::query_as(
            "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = ANY($1)
             FOR SHARE",
        )
        .bind(&used)
        .fetch_all(&mut *tx)
        .await?;
        if usable.len() != used.len() || usable.iter().any(|(ok,)| !ok) {
            return Ok(FinalizeOutcome::UnusableAccount);
        }

        // Purchase documents are numbered in the order they are booked.
        let year = booking_date.year();
        let number = next_document_number(&mut tx, "purchase_invoice", year).await?;
        // The counter row is now locked: no other purchase document becomes
        // final until this transaction ends.
        let (last_date,): (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT max(e.entry_date) FROM purchase_invoices p
             JOIN accounting_entries e ON e.id = p.journal_entry_id
             WHERE p.status = 'final' AND p.year = $1",
        )
        .bind(year)
        .fetch_one(&mut *tx)
        .await?;
        if last_date.is_some_and(|last| last > booking_date) {
            return Ok(FinalizeOutcome::DateBeforeLastFinal);
        }
        let display = format!(
            "{journal_code}/{year}/{}",
            crate::common::utils::document_number(number.into())
        );
        let description: String = format!("{display} {supplier_name} {}", head.supplier_number)
            .chars()
            .take(255)
            .collect();
        let entry = sqlx::query_as::<_, JournalEntry>(
            "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(journal_id)
        .bind(fiscal_year_id)
        .bind(booking_date)
        .bind(&description)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        let input = JournalEntryUserInput {
            id: Some(entry.id),
            journal_id,
            entry_date: booking_date,
            description,
            lines: entry_lines,
        };
        insert_entry_lines(&mut tx, entry.id, &input).await?;
        let posted = number_and_post(&mut tx, &entry, sub).await?;
        // The company totals first: a final document in another currency
        // must have them (check constraint).
        if foreign {
            sqlx::query(
                "UPDATE purchase_invoices SET total_net_company = $2, total_vat_company = $3,
                     total_deductible_vat_company = $4, total_company = $5
                 WHERE id = $1",
            )
            .bind(id)
            .bind(&company_totals.vat.total_net)
            .bind(&company_totals.vat.total_vat)
            .bind(&company_totals.total_deductible_vat)
            .bind(&company_totals.vat.total)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "UPDATE purchase_invoices SET status = 'final', number = $2, year = $3, supplier = $4,
                 total_net = $5, total_vat = $6, total_deductible_vat = $7, total = $8,
                 journal_entry_id = $9, finalized_at = now(), finalized_by_id = $10,
                 updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .bind(number)
        .bind(year)
        .bind(&supplier_copy)
        .bind(&totals.vat.total_net)
        .bind(&totals.vat.total_vat)
        .bind(&totals.total_deductible_vat)
        .bind(&totals.vat.total)
        .bind(posted.id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        record_entry_grids(&mut tx, posted.id).await?;
        tx.commit().await?;
        Ok(FinalizeOutcome::Finalized)
    }

    async fn invoice_taxes(&self, id: Uuid) -> RepositoryResult<Vec<Uuid>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT tax_id FROM purchase_invoice_lines WHERE purchase_invoice_id = $1",
        )
        .bind(id)
        .fetch_all(self)
        .await?)
    }

    async fn credit(
        &self,
        id: Uuid,
        supplier_number: String,
        date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<CreditOutcome> {
        let mut tx = self.begin().await?;
        let (kind, status, supplier_id, reverse_charge): (String, String, Uuid, bool) =
            sqlx::query_as(
                "SELECT kind, status, supplier_id, reverse_charge FROM purchase_invoices
                 WHERE id = $1 FOR SHARE",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if kind != "invoice" || status != "final" {
            return Ok(CreditOutcome::NotCreditable);
        }
        let (credit_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date,
                 due_date, reverse_charge, credited_invoice_id, created_by_id, purchase_order_id)
             VALUES ('credit_note', $1, $2, $3, $3, $4, $5, $6,
                     (SELECT purchase_order_id FROM purchase_invoices WHERE id = $5))
             RETURNING id",
        )
        .bind(supplier_id)
        .bind(&supplier_number)
        .bind(date)
        .bind(reverse_charge)
        .bind(id)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description,
                 quantity, unit_price, tax_id, vat_rate, tax_label, deductible_percent,
                 expense_account_id, net, purchase_order_line_id)
             SELECT $2, line_no, description, quantity, unit_price, tax_id, vat_rate, tax_label,
                 deductible_percent, expense_account_id, net, purchase_order_line_id
             FROM purchase_invoice_lines WHERE purchase_invoice_id = $1",
        )
        .bind(id)
        .bind(credit_id)
        .execute(&mut *tx)
        .await?;
        // The rate of the invoice: the two net to zero in company currency.
        copy_currency(
            &mut tx,
            DocumentTable::PurchaseInvoices,
            id,
            DocumentTable::PurchaseInvoices,
            credit_id,
            true,
        )
        .await?;
        tx.commit().await?;
        Ok(CreditOutcome::Created(credit_id))
    }

    async fn add_attachment(
        &self,
        purchase_invoice_id: Uuid,
        file: AttachmentUpload,
        sub: Uuid,
    ) -> RepositoryResult<AttachmentInfo> {
        let size = i32::try_from(file.data.len())?;
        Ok(sqlx::query_as::<_, AttachmentInfo>(
            "INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name,
                 content_type, size, sha256, data, created_by_id)
             VALUES ($1, $2, $3, $4, encode(sha256($5), 'hex'), $5, $6)
             RETURNING id, purchase_invoice_id, file_name, content_type, size, sha256, created_at",
        )
        .bind(purchase_invoice_id)
        .bind(&file.file_name)
        .bind(&file.content_type)
        .bind(size)
        .bind(&file.data)
        .bind(sub)
        .fetch_one(self)
        .await?)
    }

    async fn get_attachment(&self, id: Uuid) -> RepositoryResult<AttachmentFile> {
        Ok(sqlx::query_as::<_, AttachmentFile>(
            "SELECT purchase_invoice_id, file_name, content_type, data
             FROM purchase_invoice_attachments WHERE id = $1",
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn delete_attachment(&self, id: Uuid) -> RepositoryResult<()> {
        let deleted = sqlx::query("DELETE FROM purchase_invoice_attachments WHERE id = $1")
            .bind(id)
            .execute(self)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }
}
