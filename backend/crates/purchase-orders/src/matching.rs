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

//! The three-way match after a bill: the price difference of each final
//! bill line linked to an order line against the receipt layers of that
//! line (Odoo 18 `purchase_stock` `_apply_price_difference`), and the
//! check when a bill linked to an order is made final.
//!
//! A bill line is matched to the valued receipt layers of its order line
//! in the order they came in, each layer at most for what it received
//! less what went back to the vendor and what earlier bills covered. Of
//! each part, the goods already out go to the stock output (cost of goods
//! sold), the goods still in stock to the layer ([`engine::split_billing`]).
//! A receipt valued later (or received after the bill) is matched at the
//! next run: the job runs after each receipt, each bill and every ten
//! minutes, and does nothing twice (`purchase_price_differences`).

use crate::engine;
use crate::model::MatchResult;
use crate::repository::{self as repo, R, db};
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use obvia::common::error::RepositoryError;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia_stock_valuation::engine::CostMethod;
use obvia_stock_valuation::repository as valuation;
use sqlx::PgConnection;
use uuid::Uuid;

/// Whether the stock valuation runs in the company (active and started).
pub async fn valuation_running(conn: &mut PgConnection) -> R<bool> {
    let active = obvia::modules::repository::company_states(conn)
        .await
        .map_err(obvia::tenant::accounting_error::AccountingServiceError::Repository)?
        .iter()
        .any(|s| s.id == "stock_valuation" && s.effective);
    if !active {
        return Ok(false);
    }
    let start: Option<NaiveDate> =
        sqlx::query_scalar("SELECT start_date FROM stock_valuation_settings")
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .flatten();
    Ok(start.is_some())
}

/// Values what waits (the receipts) and books the price differences of
/// the bills, under the valuation lock: first what final credit notes
/// release, then the bill lines still open. A line whose difference
/// cannot be booked is kept in `purchase_price_difference_failures` with
/// its reason (shown on the bill and in Te doen) and tried again at the
/// next run; it is logged once, when it first fails.
pub async fn run(conn: &mut PgConnection, sub: Uuid) -> R<MatchResult> {
    let mut result = MatchResult::default();
    if !valuation_running(conn).await? {
        return Ok(result);
    }
    valuation::run(conn, sub).await?;
    let lines: Vec<(
        Uuid,
        Uuid,
        BigDecimal,
        BigDecimal,
        NaiveDate,
        Uuid,
        BigDecimal,
    )> = sqlx::query_as(
        // A bill in another currency: its price in company currency at the
        // bill's rate, against the layer's cost at the order's rate.
        "SELECT il.id, il.purchase_invoice_id, il.quantity,
                    CASE WHEN pi.currency_rate = 1 THEN il.unit_price
                         ELSE round(il.unit_price / pi.currency_rate, 4) END AS unit_price,
                    pi.invoice_date,
                    il.purchase_order_line_id,
                    coalesce((SELECT sum(d.quantity) FROM purchase_price_differences d
                              WHERE d.purchase_invoice_line_id = il.id), 0) AS matched
             FROM purchase_invoice_lines il
             JOIN purchase_invoices pi ON pi.id = il.purchase_invoice_id
             JOIN purchase_order_lines ol ON ol.id = il.purchase_order_line_id
             WHERE pi.status = 'final' AND pi.kind = 'invoice' AND ol.product_id IS NOT NULL
               AND il.quantity > coalesce((SELECT sum(d.quantity) FROM purchase_price_differences d
                                           WHERE d.purchase_invoice_line_id = il.id), 0)
               AND NOT EXISTS (SELECT 1 FROM purchase_price_match_closed c
                               WHERE c.purchase_invoice_line_id = il.id)
             ORDER BY pi.finalized_at, il.line_no",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (line_id, invoice_id, quantity, billed_price, date, order_line, matched) in lines {
        let open = &quantity - &matched;
        // Each bill line in a savepoint: one whose entry cannot be posted
        // (no open fiscal year) waits for the next run.
        let mut savepoint = sqlx::Connection::begin(&mut *conn).await.map_err(db)?;
        match match_line(
            &mut savepoint,
            line_id,
            invoice_id,
            open,
            &billed_price,
            date,
            order_line,
            sub,
        )
        .await
        {
            Ok((parts, booked)) => {
                savepoint.commit().await.map_err(db)?;
                if parts > 0 {
                    result.matched += 1;
                }
                result.booked += booked;
                succeeded(conn, line_id).await?;
            }
            Err(e) => {
                savepoint.rollback().await.map_err(db)?;
                failed(conn, line_id, &e).await?;
            }
        }
    }
    // Then the credit notes of bills linked to orders: what they release
    // (a bill matched above is released in the same run).
    let credits: Vec<(Uuid, Uuid, BigDecimal, NaiveDate, Uuid, Uuid)> = sqlx::query_as(
        "SELECT il.id, il.purchase_invoice_id,
                il.quantity + coalesce((SELECT sum(d.quantity) FROM purchase_price_differences d
                                        WHERE d.purchase_invoice_line_id = il.id), 0),
                pi.invoice_date, il.purchase_order_line_id, pi.credited_invoice_id
         FROM purchase_invoice_lines il
         JOIN purchase_invoices pi ON pi.id = il.purchase_invoice_id
         JOIN purchase_order_lines ol ON ol.id = il.purchase_order_line_id
         WHERE pi.status = 'final' AND pi.kind = 'credit_note' AND ol.product_id IS NOT NULL
           AND pi.credited_invoice_id IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM purchase_price_match_closed c
                           WHERE c.purchase_invoice_line_id = il.id)
           AND il.quantity + coalesce((SELECT sum(d.quantity) FROM purchase_price_differences d
                                       WHERE d.purchase_invoice_line_id = il.id), 0) > 0
         ORDER BY pi.finalized_at, il.line_no",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (line_id, invoice_id, open, date, order_line, credited) in credits {
        let mut savepoint = sqlx::Connection::begin(&mut *conn).await.map_err(db)?;
        match release_line(
            &mut savepoint,
            line_id,
            invoice_id,
            open,
            date,
            order_line,
            credited,
            sub,
        )
        .await
        {
            Ok(booked) => {
                savepoint.commit().await.map_err(db)?;
                result.released += usize::from(booked > 0);
                result.booked += booked;
                succeeded(conn, line_id).await?;
            }
            Err(e) => {
                savepoint.rollback().await.map_err(db)?;
                failed(conn, line_id, &e).await?;
            }
        }
    }
    Ok(result)
}

/// Keeps the reason a bill line's price difference could not be booked;
/// logs it only the first time (the job runs every ten minutes).
async fn failed(conn: &mut PgConnection, line_id: Uuid, e: &E) -> R<()> {
    let text: String = match e {
        E::Rule(message) => obvia::common::i18n::tr(message),
        other => other.to_string(),
    }
    .chars()
    .take(255)
    .collect();
    let first: bool = sqlx::query_scalar(
        "INSERT INTO purchase_price_difference_failures (purchase_invoice_line_id, error)
         VALUES ($1, $2)
         ON CONFLICT (purchase_invoice_line_id) DO UPDATE SET error = $2
         RETURNING xmax = 0",
    )
    .bind(line_id)
    .bind(&text)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if first {
        tracing::warn!("Price difference of bill line {line_id}: {text}");
    }
    Ok(())
}

async fn succeeded(conn: &mut PgConnection, line_id: Uuid) -> R<()> {
    sqlx::query(
        "DELETE FROM purchase_price_difference_failures WHERE purchase_invoice_line_id = $1",
    )
    .bind(line_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Leaves bill (or credit note) line `line_id` out of the job.
async fn close(conn: &mut PgConnection, line_id: Uuid, order_line: Uuid) -> R<()> {
    sqlx::query(
        "INSERT INTO purchase_price_match_closed (purchase_invoice_line_id, purchase_order_line_id)
         VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(line_id)
    .bind(order_line)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Lets the bill lines of `order_line` that could match no more be
/// matched again (a receipt validated, a layer released).
pub async fn reopen(conn: &mut PgConnection, order_line: Uuid) -> R<()> {
    sqlx::query("DELETE FROM purchase_price_match_closed WHERE purchase_order_line_id = $1")
        .bind(order_line)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Matched {
    id: Uuid,
    layer_id: Uuid,
    product_id: Uuid,
    layer_remaining: BigDecimal,
    layer_date: NaiveDate,
    quantity: BigDecimal,
    value_in_stock: BigDecimal,
    value_out: BigDecimal,
    released: BigDecimal,
    released_value: BigDecimal,
}

/// Releases `open` of credit note line `line_id` from the matches of the
/// credited bill on the same order line, newest first: the layer can be
/// matched again by a corrected bill, and the price difference of the
/// released quantity is reversed, split over what of the layer is still
/// in stock and what went out. Odoo books the refund's own price
/// difference instead; reversing gives the same layer once the corrected
/// bill is matched, and needs no price on the credit note.
#[allow(clippy::too_many_arguments)]
async fn release_line(
    conn: &mut PgConnection,
    line_id: Uuid,
    invoice_id: Uuid,
    mut open: BigDecimal,
    date: NaiveDate,
    order_line: Uuid,
    credited: Uuid,
    sub: Uuid,
) -> R<usize> {
    let matches: Vec<Matched> = sqlx::query_as(
        "SELECT d.id, d.layer_id, l.product_id, l.remaining_qty AS layer_remaining, l.layer_date,
                d.quantity, d.value_in_stock, d.value_out,
                coalesce((SELECT -sum(r.quantity) FROM purchase_price_differences r
                          WHERE r.reverses_id = d.id), 0) AS released,
                coalesce((SELECT -sum(r.value_in_stock + r.value_out)
                          FROM purchase_price_differences r WHERE r.reverses_id = d.id), 0)
                    AS released_value
         FROM purchase_price_differences d
         JOIN purchase_invoice_lines il ON il.id = d.purchase_invoice_line_id
         JOIN stock_valuation_layers l ON l.id = d.layer_id
         WHERE il.purchase_invoice_id = $1 AND il.purchase_order_line_id = $2
           AND d.reverses_id IS NULL
         ORDER BY d.created_at DESC, d.id DESC",
    )
    .bind(credited)
    .bind(order_line)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut booked = 0;
    for m in matches {
        if open <= BigDecimal::zero() {
            break;
        }
        let left = &m.quantity - &m.released;
        if left <= BigDecimal::zero() {
            continue;
        }
        let take = open.clone().min(left.clone());
        let total = &m.value_in_stock + &m.value_out;
        // The last part takes what is left of the value, so a match
        // released in parts is reversed to the cent.
        let value = if take == left {
            &total - &m.released_value
        } else {
            engine::cents(&(&total * &take / &m.quantity))
        };
        let stock_qty = take
            .clone()
            .min(m.layer_remaining.clone().max(BigDecimal::zero()));
        let out_qty = &take - &stock_qty;
        let parts = obvia::common::utils::allocate_cents(&value, &[stock_qty, out_qty]);
        let (in_stock, out) = (-parts[0].clone(), -parts[1].clone());
        let method = valuation::load_state(conn, m.product_id)
            .await?
            .product
            .method;
        let difference_layer = if method == CostMethod::Standard {
            None
        } else {
            valuation::book_price_difference(
                conn,
                m.layer_id,
                &in_stock,
                &out,
                date.max(m.layer_date),
                Some(invoice_id),
                sub,
            )
            .await?
        };
        sqlx::query(
            "INSERT INTO purchase_price_differences (purchase_invoice_line_id, layer_id, quantity,
                 billed_unit_cost, value_in_stock, value_out, difference_layer_id, reverses_id)
             SELECT $1, layer_id, -$3::numeric, billed_unit_cost, $4, $5, $6, id
             FROM purchase_price_differences WHERE id = $2",
        )
        .bind(line_id)
        .bind(m.id)
        .bind(&take)
        .bind(&in_stock)
        .bind(&out)
        .bind(difference_layer)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        booked += usize::from(difference_layer.is_some());
        open -= take;
    }
    // What the credit note releases can be billed again: the closed bill
    // lines of the order line may match again.
    reopen(conn, order_line).await?;
    // More credited than the bill has matched: when the credited bill can
    // match no more on this order line either, the rest is never released
    // (closed); otherwise it waits for the bill to be matched.
    if open > BigDecimal::zero() {
        let waiting: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM purchase_invoice_lines il
                 WHERE il.purchase_invoice_id = $1 AND il.purchase_order_line_id = $2
                   AND il.quantity > coalesce((SELECT sum(d.quantity) FROM purchase_price_differences d
                                               WHERE d.purchase_invoice_line_id = il.id), 0)
                   AND NOT EXISTS (SELECT 1 FROM purchase_price_match_closed c
                                   WHERE c.purchase_invoice_line_id = il.id))",
        )
        .bind(credited)
        .bind(order_line)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !waiting {
            close(conn, line_id, order_line).await?;
        }
    }
    Ok(booked)
}

#[derive(sqlx::FromRow)]
struct Layer {
    id: Uuid,
    product_id: Uuid,
    quantity: BigDecimal,
    remaining_qty: BigDecimal,
    unit_cost: BigDecimal,
    layer_date: NaiveDate,
    returned: BigDecimal,
    billed_before: BigDecimal,
}

/// Matches `open` of bill line `line_id` to the receipt layers of its
/// order line: the parts recorded and the difference layers booked.
#[allow(clippy::too_many_arguments)]
async fn match_line(
    conn: &mut PgConnection,
    line_id: Uuid,
    invoice_id: Uuid,
    mut open: BigDecimal,
    billed_price: &BigDecimal,
    date: NaiveDate,
    order_line: Uuid,
    sub: Uuid,
) -> R<(usize, usize)> {
    let layers: Vec<Layer> = sqlx::query_as(
        "SELECT l.id, l.product_id, l.quantity, l.remaining_qty, l.unit_cost, l.layer_date,
                coalesce((SELECT sum(x.quantity) FROM purchase_receipt_lines x
                          JOIN purchase_receipts xr ON xr.id = x.receipt_id
                          WHERE x.origin_line_id = rl.id AND xr.status = 'done'), 0) AS returned,
                coalesce((SELECT sum(d.quantity) FROM purchase_price_differences d
                          WHERE d.layer_id = l.id), 0) AS billed_before
         FROM purchase_receipt_lines rl
         JOIN purchase_receipts r ON r.id = rl.receipt_id AND r.kind = 'receipt' AND r.status = 'done'
         JOIN stock_valuation_layers l ON l.movement_id = rl.movement_id AND l.kind = 'in'
         WHERE rl.purchase_order_line_id = $1
         ORDER BY l.layer_date, l.created_at",
    )
    .bind(order_line)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let (mut parts, mut booked) = (0, 0);
    for layer in layers {
        if open <= BigDecimal::zero() {
            break;
        }
        let matchable = &layer.quantity - &layer.returned - &layer.billed_before;
        if matchable <= BigDecimal::zero() {
            continue;
        }
        let take = open.clone().min(matchable);
        let (out_qty, stock_qty) = engine::split_billing(
            &layer.quantity,
            &layer.returned,
            &layer.remaining_qty,
            &layer.billed_before,
            &take,
        );
        // A standard price does not move: the difference stays on the
        // bill's expense account (Odoo books it to the price difference
        // account of the bill line).
        let method = valuation::load_state(conn, layer.product_id)
            .await?
            .product
            .method;
        let (in_stock, out) = if method == CostMethod::Standard {
            (BigDecimal::zero(), BigDecimal::zero())
        } else {
            engine::difference_values(&out_qty, &stock_qty, &layer.unit_cost, billed_price)
        };
        let difference_layer = valuation::book_price_difference(
            conn,
            layer.id,
            &in_stock,
            &out,
            date.max(layer.layer_date),
            Some(invoice_id),
            sub,
        )
        .await?;
        sqlx::query(
            "INSERT INTO purchase_price_differences (purchase_invoice_line_id, layer_id, quantity,
                 billed_unit_cost, value_in_stock, value_out, difference_layer_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(line_id)
        .bind(layer.id)
        .bind(&take)
        .bind(billed_price)
        .bind(&in_stock)
        .bind(&out)
        .bind(difference_layer)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        parts += 1;
        if difference_layer.is_some() {
            booked += 1;
        }
        open -= take;
    }
    // Still open, and nothing can come any more: no receipt of the order
    // line is ready and every validated one is valued. Left out of the job
    // until a receipt is validated or a credit note releases a layer.
    if open > BigDecimal::zero() {
        let can_come: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM purchase_receipt_lines rl
                 JOIN purchase_receipts r ON r.id = rl.receipt_id
                 WHERE rl.purchase_order_line_id = $1 AND r.kind = 'receipt'
                   AND (r.status = 'ready'
                        OR (r.status = 'done' AND rl.movement_id IS NOT NULL
                            AND NOT EXISTS (SELECT 1 FROM stock_valuation_layers l
                                            WHERE l.movement_id = rl.movement_id AND l.kind = 'in'))))",
        )
        .bind(order_line)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !can_come {
            close(conn, line_id, order_line).await?;
        }
    }
    Ok((parts, booked))
}

/// Inside the finalization of purchase document `id`: a bill linked to an
/// order may not hold more than its control policy allows (a return can
/// have lowered the received quantity since the draft was saved), and
/// with the setting a price outside the tolerance refuses it.
pub async fn check_finalize(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<&'static str>, RepositoryError> {
    let (order_id, credited, kind): (Option<Uuid>, Option<Uuid>, String) = sqlx::query_as(
        "SELECT purchase_order_id, credited_invoice_id, kind FROM purchase_invoices WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let Some(order_id) = order_id else {
        return Ok(None);
    };
    obvia::tenant::purchase_invoices::order_links::lock_order(conn, order_id).await?;
    match repo::check_links(conn, id, Some(order_id), credited).await {
        Ok(()) => {}
        Err(RepositoryError::VatRule(message)) => return Ok(Some(message)),
        Err(e) => return Err(e),
    }
    if kind != "invoice" {
        return Ok(None);
    }
    let (tolerance, block): (BigDecimal, bool) = sqlx::query_as(
        "SELECT price_tolerance_percent, price_tolerance_block FROM purchase_settings",
    )
    .fetch_one(&mut *conn)
    .await?;
    if !block {
        return Ok(None);
    }
    let prices: Vec<(BigDecimal, BigDecimal, BigDecimal)> = sqlx::query_as(
        "SELECT il.unit_price, ol.unit_price, ol.discount_percent
         FROM purchase_invoice_lines il
         JOIN purchase_order_lines ol ON ol.id = il.purchase_order_line_id
         WHERE il.purchase_invoice_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let off = prices.iter().any(|(billed, ordered, discount)| {
        engine::price_off(
            &engine::net_unit_price(ordered, discount),
            billed,
            &tolerance,
        )
    });
    Ok(off.then_some(repo::PRICE_OFF))
}
