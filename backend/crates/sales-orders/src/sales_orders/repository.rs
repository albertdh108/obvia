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

use crate::sales_orders::model::{
    LinkedDocument, SalesOrderFull, SalesOrderLineView, SalesOrderResolved,
};
use crate::sales_orders::progress::{
    LineQuantities, delivery_status, invoice_amounts, invoice_status, order_status,
    proposed_delivery,
};
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
#[cfg(test)]
use mockall::automock;
use obvia::common::dto::PaginatorMeta;
use obvia::common::error::RepositoryResult;
use obvia::common::query_parser::ResourceQuery;
use obvia::tenant::document_currency::{DocumentTable, copy_currency, store_draft};
use obvia::tenant::sales::calc::Discount;
use obvia::tenant::sales::document::DocumentDraft;
use obvia::tenant::sales::model::{SalesLineRow, content};
use obvia::tenant::sales::query::{SalesOrderFilterBy, SalesOrderOrderBy};
use obvia::tenant::sales::repository::{
    LineTable, copy_lines, draft_totals_sql, get_lines, insert_lines, next_document_number, paged,
    replace_lines,
};
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool};
use std::collections::HashMap;
use std::sync::LazyLock;
use uuid::Uuid;

/// What happened when a draft order was confirmed.
#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmOutcome {
    Confirmed,
    NotDraft,
    /// The order changed after the client read it.
    Changed,
    NoLines,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CancelOutcome {
    Cancelled,
    NotConfirmed,
    /// A validated delivery note: cancel it first.
    Delivered,
    /// An invoice (draft or final, not credited): delete or credit it first.
    Invoiced,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmQuoteOutcome {
    /// The id of the new confirmed order.
    Created(Uuid),
    /// Only an issued or accepted quote is confirmed.
    NotConfirmable,
    /// The quote already has an order that is not cancelled.
    AlreadyOrdered,
    /// A product line has more than 2 decimals.
    GoodsDecimals,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToInvoiceOutcome {
    /// The id of the new draft invoice.
    Created(Uuid),
    NotConfirmed,
    NothingToInvoice,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToDeliveryOutcome {
    /// The id of the new draft delivery note.
    Created(Uuid),
    NotConfirmed,
    NothingToDeliver,
}

#[cfg_attr(test, automock)]
#[async_trait]
pub trait SalesOrdersRepository: Send + Sync {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<SalesOrderFull>;
    async fn get_paged(
        &self,
        query: &ResourceQuery<SalesOrderOrderBy, SalesOrderFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<SalesOrderResolved>)>;
    async fn insert_draft(
        &self,
        draft: DocumentDraft,
        sub: Uuid,
    ) -> RepositoryResult<SalesOrderFull>;
    /// Replaces header and lines of a draft; RowNotFound when it is no draft.
    async fn update_draft(&self, draft: DocumentDraft) -> RepositoryResult<SalesOrderFull>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()>;
    /// Gives a draft the next number of its year and confirms it; the
    /// goods get a draft delivery note at once (the warehouse's agenda).
    async fn confirm(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        today: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ConfirmOutcome>;
    /// Cancels a confirmed order without validated delivery notes or
    /// invoices; its draft delivery notes are deleted.
    async fn cancel(&self, id: Uuid) -> RepositoryResult<CancelOutcome>;
    /// A confirmed order with the lines of an issued or accepted quote; the
    /// quote becomes accepted. The goods get a draft delivery note.
    async fn confirm_quote(
        &self,
        quote_id: Uuid,
        order_date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ConfirmQuoteOutcome>;
    /// A draft invoice for what is still to invoice: goods as delivered,
    /// services as ordered.
    async fn to_invoice(
        &self,
        id: Uuid,
        invoice_date: NaiveDate,
        due_date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ToInvoiceOutcome>;
    /// A draft delivery note for the goods still to deliver (minus what
    /// other draft delivery notes already hold), planned on the delivery
    /// date of the order, or today when that is past.
    async fn to_delivery(
        &self,
        id: Uuid,
        warehouse_id: Option<Uuid>,
        today: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ToDeliveryOutcome>;
}

/// The progress of each order line (`sales_order_line_quantities`) summed
/// per order, for a lateral join on `o.id`; the statuses below follow the
/// same rules as `progress.rs`.
const PROGRESS_SQL: &str = "LEFT JOIN LATERAL (
    SELECT count(*) as lines,
        coalesce(bool_or(v.is_goods), false) as has_goods,
        coalesce(bool_and(NOT v.is_goods OR v.delivered >= v.quantity), true) as all_delivered,
        coalesce(bool_or(v.is_goods AND v.delivered > 0), false) as some_delivered,
        coalesce(bool_or(
            CASE WHEN v.is_goods THEN v.delivered ELSE v.quantity END > v.invoiced), false)
            as has_to_invoice,
        coalesce(bool_and(v.invoiced >= v.quantity), false) as all_invoiced,
        coalesce(bool_or(v.invoiced > 0), false) as some_invoiced
    FROM sales_order_line_quantities v WHERE v.sales_order_id = o.id
) p ON TRUE";

static ORDER_SELECT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT o.id, o.number, o.year,
            CASE WHEN o.number IS NULL THEN NULL
                 ELSE 'B' || o.year || '/' || lpad(o.number::TEXT, greatest(5, length(o.number::TEXT)), '0') END as display_number,
            o.customer_id, c.name as customer_name, c.customer_type as customer_type,
            c.email as customer_email, o.quote_id,
            CASE WHEN q.number IS NULL THEN NULL
                 ELSE 'O' || q.year || '/' || lpad(q.number::TEXT, greatest(5, length(q.number::TEXT)), '0') END as quote_display_number,
            o.order_date, o.delivery_date, o.language,
            CASE WHEN o.status = 'confirmed' AND p.lines > 0 AND p.all_delivered
                      AND p.all_invoiced AND NOT p.has_to_invoice THEN 'done'
                 ELSE o.status END as status,
            CASE WHEN o.status <> 'confirmed' OR NOT p.has_goods THEN 'none'
                 WHEN p.all_delivered THEN 'delivered'
                 WHEN p.some_delivered THEN 'partial'
                 ELSE 'to_deliver' END as delivery_status,
            CASE WHEN o.status <> 'confirmed' THEN 'nothing'
                 WHEN p.has_to_invoice THEN 'to_invoice'
                 WHEN p.lines > 0 AND p.all_invoiced THEN 'invoiced'
                 WHEN p.some_invoiced THEN 'partial'
                 ELSE 'nothing' END as invoice_status,
            o.notes, o.confirmed_at,
            coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
            o.created_at, o.updated_at,
            t.total_net, t.total_vat, (t.total_net + t.total_vat)::NUMERIC(15, 2) as total,
            o.currency_code::text AS currency_code, o.currency_rate, o.currency_rate_date,
            o.currency_rate_manual, company_currency_code()::text AS company_currency
        FROM sales_orders o
        JOIN customers c ON c.id = o.customer_id
        LEFT JOIN quotes q ON q.id = o.quote_id
        LEFT JOIN users u ON u.id = o.created_by_id
        {PROGRESS_SQL}
        {}",
        draft_totals_sql(LineTable::Order, "o")
    )
});

#[derive(FromRow)]
struct QuantitiesRow {
    id: Uuid,
    is_goods: bool,
    delivered: BigDecimal,
    invoiced: BigDecimal,
}

/// The lines of an order with what is delivered and invoiced of each.
async fn lines_with_quantities(
    conn: &mut PgConnection,
    id: Uuid,
) -> RepositoryResult<Vec<(SalesLineRow, LineQuantities)>> {
    let rows = get_lines(conn, LineTable::Order, id).await?;
    let quantities: HashMap<Uuid, QuantitiesRow> = sqlx::query_as::<_, QuantitiesRow>(
        "SELECT id, is_goods, delivered, invoiced FROM sales_order_line_quantities
         WHERE sales_order_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| (row.id, row))
    .collect();
    Ok(rows
        .into_iter()
        .map(|row| {
            let q = quantities.get(&row.id);
            let line = LineQuantities {
                quantity: row.quantity.clone(),
                is_goods: q.map_or(row.product_id.is_some(), |q| q.is_goods),
                delivered: q.map_or_else(BigDecimal::zero, |q| q.delivered.clone()),
                invoiced: q.map_or_else(BigDecimal::zero, |q| q.invoiced.clone()),
            };
            (row, line)
        })
        .collect())
}

async fn full_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<SalesOrderFull> {
    let mut order = sqlx::query_as::<_, SalesOrderResolved>(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        *ORDER_SELECT
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let lines = lines_with_quantities(conn, id).await?;
    let rows: Vec<SalesLineRow> = lines.iter().map(|(row, _)| row.clone()).collect();
    let quantities: Vec<LineQuantities> = lines.iter().map(|(_, q)| q.clone()).collect();
    let content = content(&rows);
    order.total_net = content.total_net;
    order.total_vat = content.total_vat;
    order.total = content.total;
    // The same rules as the list, here per line.
    order.status = order_status(&order.status_stored(), &quantities).to_string();
    if order.status == "confirmed" || order.status == "done" {
        order.delivery_status = delivery_status(&quantities).to_string();
        order.invoice_status = invoice_status(&quantities).to_string();
    }
    let delivery_notes = sqlx::query_as::<_, LinkedDocument>(
        "SELECT id, 'delivery_note' as kind,
             CASE WHEN number IS NULL THEN NULL
                  ELSE 'L' || year || '/' || lpad(number::TEXT, greatest(5, length(number::TEXT)), '0') END as display_number,
             status, delivery_date as date
         FROM delivery_notes WHERE sales_order_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let invoices = sqlx::query_as::<_, LinkedDocument>(
        "SELECT id, kind,
             CASE WHEN number IS NULL THEN NULL
                  ELSE year || '/' || lpad(number::TEXT, greatest(5, length(number::TEXT)), '0') END as display_number,
             status, invoice_date as date
         FROM invoices WHERE sales_order_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let lines = content
        .lines
        .into_iter()
        .zip(quantities)
        .map(|(line, q)| SalesOrderLineView {
            line,
            is_goods: q.is_goods,
            to_deliver: q.to_deliver(),
            to_invoice: q.to_invoice(),
            delivered: q.delivered,
            invoiced: q.invoiced,
        })
        .collect();
    Ok(SalesOrderFull {
        order,
        lines,
        vat_breakdown: content.vat_breakdown,
        delivery_notes,
        invoices,
    })
}

impl SalesOrderResolved {
    /// The stored status (the list turns a finished confirmed order into
    /// done).
    fn status_stored(&self) -> String {
        if self.status == "done" {
            "confirmed".to_string()
        } else {
            self.status.clone()
        }
    }
}

/// Numbers a draft order (locked by the caller) and confirms it.
async fn confirm_on(
    conn: &mut PgConnection,
    id: Uuid,
    order_date: NaiveDate,
) -> RepositoryResult<()> {
    let year = order_date.year();
    let number = next_document_number(conn, "sales_order", year).await?;
    sqlx::query(
        "UPDATE sales_orders SET status = 'confirmed', number = $2, year = $3,
             confirmed_at = now(), updated_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(id)
    .bind(number)
    .bind(year)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(FromRow)]
struct OrderHead {
    status: String,
    customer_id: Uuid,
    language: String,
    notes: String,
}

async fn lock_order(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<OrderHead> {
    Ok(sqlx::query_as::<_, OrderHead>(
        "SELECT status, customer_id, language, notes FROM sales_orders WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

/// A draft delivery note (in the caller's transaction, the order locked)
/// for the goods of the order still to deliver, minus what other draft
/// notes hold; `None` when nothing is left. Planned on the delivery date of
/// the order, or `today` when that is past. Without a warehouse: the only
/// active one, if there is one.
pub(crate) async fn create_delivery_on(
    conn: &mut PgConnection,
    order_id: Uuid,
    warehouse_id: Option<Uuid>,
    today: NaiveDate,
    sub: Uuid,
) -> RepositoryResult<Option<Uuid>> {
    let in_drafts: HashMap<Uuid, BigDecimal> = sqlx::query_as::<_, (Uuid, BigDecimal)>(
        "SELECT dl.sales_order_line_id, sum(dl.quantity)
         FROM delivery_note_lines dl JOIN delivery_notes dn ON dn.id = dl.delivery_note_id
         WHERE dn.sales_order_id = $1 AND dn.status = 'draft'
         GROUP BY dl.sales_order_line_id",
    )
    .bind(order_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let mut lines = Vec::new();
    for (row, quantities) in lines_with_quantities(conn, order_id).await? {
        let Some(product_id) = row.product_id else {
            continue;
        };
        let mut quantity = proposed_delivery(&quantities);
        if let Some(held) = in_drafts.get(&row.id) {
            quantity -= held;
        }
        if quantity > BigDecimal::zero() {
            lines.push((row.id, product_id, row.description, quantity));
        }
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let warehouse_id = match warehouse_id {
        Some(id) => Some(id),
        None => {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM warehouses WHERE deleted_at IS NULL AND status = 'active'
                 LIMIT 2",
            )
            .fetch_all(&mut *conn)
            .await?;
            (ids.len() == 1).then(|| ids[0])
        }
    };
    let (note_id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO delivery_notes (sales_order_id, warehouse_id, planned_date, delivery_date,
             created_by_id)
         SELECT o.id, $2, greatest(o.delivery_date, $3), greatest(o.delivery_date, $3), $4
         FROM sales_orders o WHERE o.id = $1
         RETURNING id",
    )
    .bind(order_id)
    .bind(warehouse_id)
    .bind(today)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await?;
    for (line_no, (order_line_id, product_id, description, quantity)) in
        lines.into_iter().enumerate()
    {
        sqlx::query(
            "INSERT INTO delivery_note_lines (delivery_note_id, sales_order_line_id, line_no,
                 product_id, description, quantity)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(note_id)
        .bind(order_line_id)
        .bind(i32::try_from(line_no + 1)?)
        .bind(product_id)
        .bind(&description)
        .bind(&quantity)
        .execute(&mut *conn)
        .await?;
    }
    Ok(Some(note_id))
}

#[async_trait]
impl SalesOrdersRepository for PgPool {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<SalesOrderFull> {
        let mut conn = self.acquire().await?;
        full_on(&mut conn, id).await
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<SalesOrderOrderBy, SalesOrderFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<SalesOrderResolved>)> {
        paged(
            self,
            &ORDER_SELECT,
            "d.order_date DESC, d.created_at DESC",
            query,
        )
        .await
    }

    async fn insert_draft(
        &self,
        draft: DocumentDraft,
        sub: Uuid,
    ) -> RepositoryResult<SalesOrderFull> {
        let mut tx = self.begin().await?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO sales_orders (customer_id, order_date, delivery_date, language, notes,
                 created_by_id)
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
        insert_lines(&mut tx, LineTable::Order, id, &draft.lines, None).await?;
        store_draft(
            &mut tx,
            DocumentTable::SalesOrders,
            id,
            draft.date,
            &draft.currency,
        )
        .await?;
        let order = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(order)
    }

    async fn update_draft(&self, draft: DocumentDraft) -> RepositoryResult<SalesOrderFull> {
        let id = draft.id.ok_or(sqlx::Error::RowNotFound)?;
        let mut tx = self.begin().await?;
        let updated = sqlx::query(
            "UPDATE sales_orders SET customer_id = $2, order_date = $3, delivery_date = $4,
                 language = $5, notes = $6, updated_at = clock_timestamp()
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
        replace_lines(&mut tx, LineTable::Order, id, &draft.lines, None).await?;
        store_draft(
            &mut tx,
            DocumentTable::SalesOrders,
            id,
            draft.date,
            &draft.currency,
        )
        .await?;
        let order = full_on(&mut tx, id).await?;
        tx.commit().await?;
        Ok(order)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()> {
        let deleted = sqlx::query("DELETE FROM sales_orders WHERE id = $1 AND status = 'draft'")
            .bind(id)
            .execute(self)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn confirm(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        today: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ConfirmOutcome> {
        let mut tx = self.begin().await?;
        let (status, current, order_date): (String, DateTime<Utc>, NaiveDate) = sqlx::query_as(
            "SELECT status, updated_at, order_date FROM sales_orders WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if status != "draft" {
            return Ok(ConfirmOutcome::NotDraft);
        }
        if current != updated_at {
            return Ok(ConfirmOutcome::Changed);
        }
        let (lines,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM sales_order_lines WHERE sales_order_id = $1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if lines == 0 {
            return Ok(ConfirmOutcome::NoLines);
        }
        confirm_on(&mut tx, id, order_date).await?;
        create_delivery_on(&mut tx, id, None, today, sub).await?;
        tx.commit().await?;
        Ok(ConfirmOutcome::Confirmed)
    }

    async fn cancel(&self, id: Uuid) -> RepositoryResult<CancelOutcome> {
        let mut tx = self.begin().await?;
        let head = lock_order(&mut tx, id).await?;
        if head.status != "confirmed" {
            return Ok(CancelOutcome::NotConfirmed);
        }
        let (delivered, invoiced): (bool, bool) = sqlx::query_as(
            "SELECT
                 EXISTS (SELECT 1 FROM delivery_notes
                         WHERE sales_order_id = $1 AND status = 'validated'),
                 EXISTS (SELECT 1 FROM sales_order_line_quantities
                         WHERE sales_order_id = $1 AND invoiced <> 0)
                 OR EXISTS (SELECT 1 FROM invoices
                            WHERE sales_order_id = $1 AND kind = 'invoice' AND status = 'draft')",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if delivered {
            return Ok(CancelOutcome::Delivered);
        }
        if invoiced {
            return Ok(CancelOutcome::Invoiced);
        }
        sqlx::query("DELETE FROM delivery_notes WHERE sales_order_id = $1 AND status = 'draft'")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE sales_orders SET status = 'cancelled', updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(CancelOutcome::Cancelled)
    }

    async fn confirm_quote(
        &self,
        quote_id: Uuid,
        order_date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ConfirmQuoteOutcome> {
        let mut tx = self.begin().await?;
        let (status, customer_id, language, notes): (String, Uuid, String, String) =
            sqlx::query_as(
                "SELECT status, customer_id, language, notes FROM quotes WHERE id = $1 FOR UPDATE",
            )
            .bind(quote_id)
            .fetch_one(&mut *tx)
            .await?;
        if status != "issued" && status != "accepted" {
            return Ok(ConfirmQuoteOutcome::NotConfirmable);
        }
        let (ordered,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM sales_orders WHERE quote_id = $1 AND status <> 'cancelled')",
        )
        .bind(quote_id)
        .fetch_one(&mut *tx)
        .await?;
        if ordered {
            return Ok(ConfirmQuoteOutcome::AlreadyOrdered);
        }
        // Goods are delivered in hundredths (see `goods_decimals`).
        let (fine,): (bool,) = sqlx::query_as(
            "SELECT NOT EXISTS (SELECT 1 FROM quote_lines WHERE quote_id = $1
                 AND product_id IS NOT NULL AND quantity <> round(quantity, 2))",
        )
        .bind(quote_id)
        .fetch_one(&mut *tx)
        .await?;
        if !fine {
            return Ok(ConfirmQuoteOutcome::GoodsDecimals);
        }
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO sales_orders (customer_id, quote_id, order_date, delivery_date, language,
                 notes, created_by_id)
             VALUES ($1, $2, $3, $3, $4, $5, $6) RETURNING id",
        )
        .bind(customer_id)
        .bind(quote_id)
        .bind(order_date)
        .bind(&language)
        .bind(&notes)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        copy_lines(&mut tx, LineTable::Quote, quote_id, LineTable::Order, id).await?;
        copy_currency(
            &mut tx,
            DocumentTable::Quotes,
            quote_id,
            DocumentTable::SalesOrders,
            id,
            false,
        )
        .await?;
        confirm_on(&mut tx, id, order_date).await?;
        sqlx::query(
            "UPDATE quotes SET status = 'accepted', updated_at = clock_timestamp()
             WHERE id = $1 AND status = 'issued'",
        )
        .bind(quote_id)
        .execute(&mut *tx)
        .await?;
        create_delivery_on(&mut tx, id, None, order_date, sub).await?;
        tx.commit().await?;
        Ok(ConfirmQuoteOutcome::Created(id))
    }

    async fn to_invoice(
        &self,
        id: Uuid,
        invoice_date: NaiveDate,
        due_date: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ToInvoiceOutcome> {
        let mut tx = self.begin().await?;
        // Locked: two invoices of one order are made one after the other,
        // so the second sees the lines of the first.
        let head = lock_order(&mut tx, id).await?;
        if head.status != "confirmed" {
            return Ok(ToInvoiceOutcome::NotConfirmed);
        }
        let mut lines = Vec::new();
        for (row, quantities) in lines_with_quantities(&mut tx, id).await? {
            let quantity = quantities.to_invoice();
            if quantity.is_zero() {
                continue;
            }
            let discount = Discount::parse(&row.discount_type).unwrap_or(Discount::None);
            let (discount_value, net) = invoice_amounts(
                &row.quantity,
                &quantity,
                &row.unit_price,
                discount,
                &row.discount_value,
            )
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
            lines.push((row, quantity, discount_value, net));
        }
        if lines.is_empty() {
            return Ok(ToInvoiceOutcome::NothingToInvoice);
        }
        let (invoice_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, notes,
                 sales_order_id, created_by_id)
             VALUES ('invoice', $1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(head.customer_id)
        .bind(invoice_date)
        .bind(due_date.max(invoice_date))
        .bind(&head.language)
        .bind(&head.notes)
        .bind(id)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        // The order's currency; the rate of the invoice date unless agreed.
        copy_currency(
            &mut tx,
            DocumentTable::SalesOrders,
            id,
            DocumentTable::Invoices,
            invoice_id,
            false,
        )
        .await?;
        for (line_no, (row, quantity, discount_value, net)) in lines.into_iter().enumerate() {
            // The tax copies of the order line, as a quote's go to its invoice.
            sqlx::query(
                "INSERT INTO invoice_lines (invoice_id, line_no, product_id, service_id,
                     description, quantity, unit_price, discount_type, discount_value, tax_id, net,
                     vat_rate, tax_label, legal_text, sales_order_line_id, purchase_price)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
            )
            .bind(invoice_id)
            .bind(i32::try_from(line_no + 1)?)
            .bind(row.product_id)
            .bind(row.service_id)
            .bind(&row.description)
            .bind(&quantity)
            .bind(&row.unit_price)
            .bind(&row.discount_type)
            .bind(&discount_value)
            .bind(row.tax_id)
            .bind(&net)
            .bind(&row.vat_rate)
            .bind(&row.tax_label)
            .bind(&row.legal_text)
            .bind(row.id)
            .bind(&row.purchase_price)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(ToInvoiceOutcome::Created(invoice_id))
    }

    async fn to_delivery(
        &self,
        id: Uuid,
        warehouse_id: Option<Uuid>,
        today: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ToDeliveryOutcome> {
        let mut tx = self.begin().await?;
        let head = lock_order(&mut tx, id).await?;
        if head.status != "confirmed" {
            return Ok(ToDeliveryOutcome::NotConfirmed);
        }
        let Some(note_id) = create_delivery_on(&mut tx, id, warehouse_id, today, sub).await? else {
            return Ok(ToDeliveryOutcome::NothingToDeliver);
        };
        tx.commit().await?;
        Ok(ToDeliveryOutcome::Created(note_id))
    }
}
