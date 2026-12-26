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

use crate::delivery_notes::dto::DeliveryNoteInput;
use crate::delivery_notes::model::{DeliveryNoteFull, DeliveryNoteLineView, DeliveryNoteResolved};
use crate::sales_orders::repository::create_delivery_on;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
#[cfg(test)]
use mockall::automock;
use obvia::common::dto::PaginatorMeta;
use obvia::common::error::{RepositoryError, RepositoryResult};
use obvia::common::query_parser::ResourceQuery;
use obvia::tenant::sales::document::address_text;
use obvia::tenant::sales::query::{DeliveryNoteFilterBy, DeliveryNoteOrderBy};
use obvia::tenant::sales::repository::{next_document_number, paged};
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool};
use std::collections::HashMap;
use std::sync::LazyLock;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateOutcome {
    Updated,
    NotDraft,
    Changed,
    WarehouseNotFound,
    /// A line id that is not on the note.
    UnknownLine,
    /// More than is still open on the order line (its description).
    TooMuch(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ValidateOutcome {
    Validated,
    NotDraft,
    Changed,
    NoWarehouse,
    /// The warehouse is deleted or not active.
    WarehouseNotActive,
    /// The order is no longer confirmed (cancelled).
    OrderNotConfirmed,
    /// Every line is zero.
    NoQuantity,
    /// More than is still open on the order line (its description).
    TooMuch(String),
    /// The product has no stock record in the warehouse.
    NoStock(String),
    /// Less available than delivered.
    NotEnoughStock(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CancelOutcome {
    Cancelled,
    NotValidated,
    /// More of the order line is invoiced than would stay delivered.
    Invoiced(String),
}

#[cfg_attr(test, automock)]
#[async_trait]
pub trait DeliveryNotesRepository: Send + Sync {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<DeliveryNoteFull>;
    async fn get_paged(
        &self,
        query: &ResourceQuery<DeliveryNoteOrderBy, DeliveryNoteFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<DeliveryNoteResolved>)>;
    async fn update_draft(&self, input: DeliveryNoteInput) -> RepositoryResult<UpdateOutcome>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()>;
    /// Numbers the note, dates it `today` and takes its goods out of the
    /// warehouse (`inventory_movements`, type out), in one transaction.
    /// What stays open on the order goes to a new draft note (backorder).
    async fn validate(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        today: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ValidateOutcome>;
    /// Puts the goods of a validated note back (type in) and cancels it;
    /// what is open again goes to a draft note.
    async fn cancel(&self, id: Uuid, sub: Uuid) -> RepositoryResult<CancelOutcome>;
}

/// The reference of the stock movements of a delivery note.
pub const MOVEMENT_REFERENCE: &str = "delivery_notes";
/// Cancelling needs the stock record the goods left from.
pub const NO_STOCK_RECORD: &str = "A termék készletnyilvántartása ebben a raktárban már nem létezik; a szállítólevél nem sztornózható";

static NOTE_SELECT: LazyLock<String> = LazyLock::new(|| {
    "SELECT n.id, n.number, n.year,
        CASE WHEN n.number IS NULL THEN NULL
             ELSE 'L' || n.year || '/' || lpad(n.number::TEXT, greatest(5, length(n.number::TEXT)), '0') END as display_number,
        n.sales_order_id,
        CASE WHEN o.number IS NULL THEN NULL
             ELSE 'B' || o.year || '/' || lpad(o.number::TEXT, greatest(5, length(o.number::TEXT)), '0') END as order_display_number,
        o.customer_id, c.name as customer_name, o.language,
        n.warehouse_id, w.name as warehouse_name, n.planned_date, n.delivery_date, n.status,
        n.notes,
        -- The agenda filter: all notes, open drafts, planned today (or
        -- late), this week (or late).
        CASE WHEN n.status <> 'draft' THEN 'all'
             ELSE 'all open'
                 || CASE WHEN n.planned_date <= current_date THEN ' today' ELSE '' END
                 || CASE WHEN n.planned_date <= date_trunc('week', current_date)::date + 6
                         THEN ' week' ELSE '' END
        END as agenda,
        n.validated_at, n.cancelled_at,
        coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
        n.created_at, n.updated_at
    FROM delivery_notes n
    JOIN sales_orders o ON o.id = n.sales_order_id
    JOIN customers c ON c.id = o.customer_id
    LEFT JOIN warehouses w ON w.id = n.warehouse_id
    LEFT JOIN users u ON u.id = n.created_by_id"
        .to_string()
});

async fn lines_on(
    conn: &mut PgConnection,
    id: Uuid,
) -> RepositoryResult<Vec<DeliveryNoteLineView>> {
    Ok(sqlx::query_as::<_, DeliveryNoteLineView>(
        "SELECT dl.id, dl.line_no, dl.sales_order_line_id, dl.product_id, dl.description,
             dl.quantity, ol.quantity as ordered,
             coalesce((SELECT sum(x.quantity) FROM delivery_note_lines x
                       JOIN delivery_notes xn ON xn.id = x.delivery_note_id
                       WHERE x.sales_order_line_id = dl.sales_order_line_id
                         AND xn.status = 'validated' AND xn.id <> dl.delivery_note_id), 0)
                 as delivered_before
         FROM delivery_note_lines dl
         JOIN sales_order_lines ol ON ol.id = dl.sales_order_line_id
         WHERE dl.delivery_note_id = $1 ORDER BY dl.line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?)
}

async fn full_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<DeliveryNoteFull> {
    let note = sqlx::query_as::<_, DeliveryNoteResolved>(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        *NOTE_SELECT
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let lines = lines_on(conn, id).await?;
    let address: Option<Uuid> =
        sqlx::query_scalar("SELECT billing_address FROM customers WHERE id = $1")
            .bind(note.customer_id)
            .fetch_one(&mut *conn)
            .await?;
    let (delivery_address, _) = address_text(conn, address).await?;
    Ok(DeliveryNoteFull {
        note,
        delivery_address,
        lines,
    })
}

#[derive(FromRow)]
struct NoteHead {
    status: String,
    updated_at: DateTime<Utc>,
    warehouse_id: Option<Uuid>,
    sales_order_id: Uuid,
    planned_date: NaiveDate,
}

/// Locks the order of note `id` (before the note itself, the order every
/// change of an order and its notes keeps) and gives its status.
async fn lock_order_of(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<String> {
    let (status,): (String,) = sqlx::query_as(
        "SELECT o.status FROM sales_orders o
         WHERE o.id = (SELECT sales_order_id FROM delivery_notes WHERE id = $1)
         FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(status)
}

/// Whether the warehouse exists and is active.
async fn warehouse_active(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<bool> {
    let (active,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM warehouses
                        WHERE id = $1 AND deleted_at IS NULL AND status = 'active')",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(active)
}

async fn lock_note(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<NoteHead> {
    Ok(sqlx::query_as::<_, NoteHead>(
        "SELECT status, updated_at, warehouse_id, sales_order_id, planned_date
         FROM delivery_notes WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

/// A line of the note with its order line: what may still be delivered.
#[derive(FromRow)]
struct OpenLine {
    id: Uuid,
    product_id: Uuid,
    description: String,
    quantity: BigDecimal,
    tax_id: Uuid,
    ordered: BigDecimal,
    /// On other validated notes.
    delivered: BigDecimal,
    invoiced: BigDecimal,
}

async fn open_lines(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<Vec<OpenLine>> {
    Ok(sqlx::query_as::<_, OpenLine>(
        "SELECT dl.id, dl.product_id, dl.description, dl.quantity, ol.tax_id,
             q.quantity as ordered,
             q.delivered - CASE WHEN dn.status = 'validated' THEN dl.quantity ELSE 0 END
                 as delivered,
             q.invoiced
         FROM delivery_note_lines dl
         JOIN delivery_notes dn ON dn.id = dl.delivery_note_id
         JOIN sales_order_lines ol ON ol.id = dl.sales_order_line_id
         JOIN sales_order_line_quantities q ON q.id = dl.sales_order_line_id
         WHERE dl.delivery_note_id = $1 ORDER BY dl.line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?)
}

/// What is open on the order and on no draft note goes to a new draft,
/// planned on `planned` (the order locked by the caller).
async fn backorder(
    conn: &mut PgConnection,
    order_id: Uuid,
    warehouse_id: Option<Uuid>,
    planned: NaiveDate,
    sub: Uuid,
) -> RepositoryResult<()> {
    if let Some(note) = create_delivery_on(conn, order_id, warehouse_id, planned, sub).await? {
        // Keep the planned day of the note it comes from, also when the
        // order's delivery date is later.
        sqlx::query(
            "UPDATE delivery_notes SET planned_date = $2, delivery_date = $2 WHERE id = $1",
        )
        .bind(note)
        .bind(planned)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[async_trait]
impl DeliveryNotesRepository for PgPool {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<DeliveryNoteFull> {
        let mut conn = self.acquire().await?;
        full_on(&mut conn, id).await
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<DeliveryNoteOrderBy, DeliveryNoteFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<DeliveryNoteResolved>)> {
        paged(
            self,
            &NOTE_SELECT,
            // The agenda: open notes first, by planned day; then the rest,
            // the latest first.
            "d.status <> 'draft', CASE WHEN d.status = 'draft' THEN d.planned_date END,
             d.delivery_date DESC, d.created_at DESC",
            query,
        )
        .await
    }

    async fn update_draft(&self, input: DeliveryNoteInput) -> RepositoryResult<UpdateOutcome> {
        let mut tx = self.begin().await?;
        let head = lock_note(&mut tx, input.id).await?;
        if head.status != "draft" {
            return Ok(UpdateOutcome::NotDraft);
        }
        if input.updated_at != head.updated_at {
            return Ok(UpdateOutcome::Changed);
        }
        if let Some(warehouse_id) = input.warehouse_id
            && !warehouse_active(&mut tx, warehouse_id).await?
        {
            return Ok(UpdateOutcome::WarehouseNotFound);
        }
        let open: HashMap<Uuid, OpenLine> = open_lines(&mut tx, input.id)
            .await?
            .into_iter()
            .map(|line| (line.id, line))
            .collect();
        for (line_id, quantity) in &input.lines {
            let Some(line) = open.get(line_id) else {
                return Ok(UpdateOutcome::UnknownLine);
            };
            if *quantity > &line.ordered - &line.delivered {
                return Ok(UpdateOutcome::TooMuch(line.description.clone()));
            }
            sqlx::query("UPDATE delivery_note_lines SET quantity = $2 WHERE id = $1")
                .bind(line_id)
                .bind(quantity)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE delivery_notes SET warehouse_id = $2, planned_date = $3, delivery_date = $3,
                 notes = $4, updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(input.id)
        .bind(input.warehouse_id)
        .bind(input.planned_date)
        .bind(&input.notes)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(UpdateOutcome::Updated)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<()> {
        let deleted = sqlx::query("DELETE FROM delivery_notes WHERE id = $1 AND status = 'draft'")
            .bind(id)
            .execute(self)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn validate(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        today: NaiveDate,
        sub: Uuid,
    ) -> RepositoryResult<ValidateOutcome> {
        let mut tx = self.begin().await?;
        // The order first, then the note, as when the order is cancelled:
        // two notes of one order are validated one after the other.
        let order_status = lock_order_of(&mut tx, id).await?;
        let head = lock_note(&mut tx, id).await?;
        if head.status != "draft" {
            return Ok(ValidateOutcome::NotDraft);
        }
        if head.updated_at != updated_at {
            return Ok(ValidateOutcome::Changed);
        }
        let Some(warehouse_id) = head.warehouse_id else {
            return Ok(ValidateOutcome::NoWarehouse);
        };
        if !warehouse_active(&mut tx, warehouse_id).await? {
            return Ok(ValidateOutcome::WarehouseNotActive);
        }
        if order_status != "confirmed" {
            return Ok(ValidateOutcome::OrderNotConfirmed);
        }
        let lines: Vec<OpenLine> = open_lines(&mut tx, id)
            .await?
            .into_iter()
            .filter(|line| line.quantity > BigDecimal::zero())
            .collect();
        if lines.is_empty() {
            return Ok(ValidateOutcome::NoQuantity);
        }
        if let Some(line) = lines
            .iter()
            .find(|line| line.quantity > &line.ordered - &line.delivered)
        {
            return Ok(ValidateOutcome::TooMuch(line.description.clone()));
        }
        // The stock of each product in the warehouse, locked; a product on
        // two lines counts once.
        let mut needed: Vec<(Uuid, BigDecimal, String)> = Vec::new();
        for line in &lines {
            match needed.iter_mut().find(|(p, _, _)| *p == line.product_id) {
                Some((_, quantity, _)) => *quantity += &line.quantity,
                None => needed.push((
                    line.product_id,
                    line.quantity.clone(),
                    line.description.clone(),
                )),
            }
        }
        // Lock the stock rows in id order first (integrity point 3): two
        // notes with the same products in another order wait for each
        // other instead of deadlocking. The checks below then read them in
        // line order, so the message names the same line as before.
        let products: Vec<Uuid> = needed.iter().map(|(p, _, _)| *p).collect();
        sqlx::query(
            "SELECT id FROM inventory
             WHERE product_id = ANY($1) AND warehouse_id = $2 AND deleted_at IS NULL
             ORDER BY id FOR UPDATE",
        )
        .bind(&products)
        .bind(warehouse_id)
        .execute(&mut *tx)
        .await?;
        let mut inventory: HashMap<Uuid, Uuid> = HashMap::new();
        for (product_id, quantity, description) in &needed {
            let stock: Option<(Uuid, BigDecimal)> = sqlx::query_as(
                "SELECT id, quantity_available FROM inventory
                 WHERE product_id = $1 AND warehouse_id = $2 AND deleted_at IS NULL
                 FOR UPDATE",
            )
            .bind(product_id)
            .bind(warehouse_id)
            .fetch_optional(&mut *tx)
            .await?;
            match stock {
                None => return Ok(ValidateOutcome::NoStock(description.clone())),
                Some((_, available)) if available < *quantity => {
                    return Ok(ValidateOutcome::NotEnoughStock(description.clone()));
                }
                Some((inventory_id, _)) => {
                    inventory.insert(*product_id, inventory_id);
                }
            }
        }
        sqlx::query("DELETE FROM delivery_note_lines WHERE delivery_note_id = $1 AND quantity = 0")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for line in &lines {
            sqlx::query(
                "INSERT INTO inventory_movements (inventory_id, movement_type, quantity,
                     reference_type, reference_id, tax_id, created_by_id)
                 VALUES ($1, 'out', $2, $3, $4, $5, $6)",
            )
            .bind(inventory[&line.product_id])
            .bind(-line.quantity.clone())
            .bind(MOVEMENT_REFERENCE)
            .bind(id)
            .bind(line.tax_id)
            .bind(sub)
            .execute(&mut *tx)
            .await?;
        }
        let year = today.year();
        let number = next_document_number(&mut tx, "delivery_note", year).await?;
        sqlx::query(
            "UPDATE delivery_notes SET status = 'validated', number = $2, year = $3,
                 delivery_date = $5, validated_at = now(), validated_by_id = $4,
                 updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .bind(number)
        .bind(year)
        .bind(sub)
        .bind(today)
        .execute(&mut *tx)
        .await?;
        // The rest of the order: a new draft (backorder), on the same day
        // and warehouse.
        backorder(
            &mut tx,
            head.sales_order_id,
            Some(warehouse_id),
            head.planned_date,
            sub,
        )
        .await?;
        tx.commit().await?;
        Ok(ValidateOutcome::Validated)
    }

    async fn cancel(&self, id: Uuid, sub: Uuid) -> RepositoryResult<CancelOutcome> {
        let mut tx = self.begin().await?;
        lock_order_of(&mut tx, id).await?;
        let head = lock_note(&mut tx, id).await?;
        if head.status != "validated" {
            return Ok(CancelOutcome::NotValidated);
        }
        let lines = open_lines(&mut tx, id).await?;
        // What stays delivered must still cover what is invoiced.
        if let Some(line) = lines.iter().find(|line| line.invoiced > line.delivered) {
            return Ok(CancelOutcome::Invoiced(line.description.clone()));
        }
        let warehouse_id = head.warehouse_id.ok_or(sqlx::Error::RowNotFound)?;
        for line in &lines {
            let inserted = sqlx::query(
                "INSERT INTO inventory_movements (inventory_id, movement_type, quantity,
                     reference_type, reference_id, tax_id, created_by_id)
                 SELECT i.id, 'in', $3, $4, $5, $6, $7 FROM inventory i
                 WHERE i.product_id = $1 AND i.warehouse_id = $2 AND i.deleted_at IS NULL",
            )
            .bind(line.product_id)
            .bind(warehouse_id)
            .bind(&line.quantity)
            .bind(MOVEMENT_REFERENCE)
            .bind(id)
            .bind(line.tax_id)
            .bind(sub)
            .execute(&mut *tx)
            .await?;
            // Without its stock record the goods cannot go back: nothing
            // is cancelled (the transaction is dropped).
            if inserted.rows_affected() != 1 {
                return Err(RepositoryError::VatRule(NO_STOCK_RECORD));
            }
        }
        sqlx::query(
            "UPDATE delivery_notes SET status = 'cancelled', cancelled_at = now(),
                 updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        backorder(
            &mut tx,
            head.sales_order_id,
            head.warehouse_id,
            head.planned_date,
            sub,
        )
        .await?;
        tx.commit().await?;
        Ok(CancelOutcome::Cancelled)
    }
}
