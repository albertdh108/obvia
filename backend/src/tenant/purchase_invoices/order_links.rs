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

//! The purchase order lines a bill line bills (`purchase_order_line_id`,
//! docs/purchase-orders.md): checked on every save of a draft and again
//! when it is made final, so a bill never holds more of an order line
//! than its control policy allows (ordered or received quantity, Odoo's
//! `qty_to_invoice`), and a credit note never more than the bill it
//! credits. The order is locked by the caller.

use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::invoices::order_links::compare;
use bigdecimal::BigDecimal;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

/// A line refers to an order line, but the bill is not linked to an order.
pub const LINK_WITHOUT_ORDER: &str =
    "A számlasor beszerzési rendeléssorra hivatkozik, de a számla nincs rendeléshez kapcsolva";
/// More of an order line than may still be billed.
pub const LINK_TOO_MUCH: &str = "Több, mint amennyi a beszerzési rendelésből még számlázható (rendelt vagy beérkezett mennyiség)";
/// The supplier of a bill linked to an order stays the supplier of the order.
pub const ORDER_SUPPLIER: &str = "Rendeléshez kapcsolt számla szállítója nem módosítható";

/// What the document holds per order line.
pub fn quantities_per_order_line<'a>(
    lines: impl Iterator<Item = (Option<Uuid>, &'a BigDecimal)>,
) -> HashMap<Uuid, BigDecimal> {
    let mut sums: HashMap<Uuid, BigDecimal> = HashMap::new();
    for (link, quantity) in lines {
        if let Some(id) = link {
            *sums.entry(id).or_default() += quantity;
        }
    }
    sums
}

/// Locks the order of a bill (the order first, as the order module does
/// when it makes a bill or a receipt).
pub async fn lock_order(conn: &mut PgConnection, order_id: Uuid) -> RepositoryResult<()> {
    sqlx::query("SELECT id FROM purchase_orders WHERE id = $1 FOR UPDATE")
        .bind(order_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// The links of document `invoice_id` (a bill, or a credit note of
/// `credited_invoice_id`) with `purchase_order_id`: `held` per order line.
/// The document's own lines as stored are not counted as billed.
pub async fn check(
    conn: &mut PgConnection,
    invoice_id: Option<Uuid>,
    purchase_order_id: Option<Uuid>,
    credited_invoice_id: Option<Uuid>,
    held: &HashMap<Uuid, BigDecimal>,
) -> RepositoryResult<()> {
    if held.is_empty() {
        return Ok(());
    }
    let Some(order_id) = purchase_order_id else {
        return Err(RepositoryError::VatRule(LINK_WITHOUT_ORDER));
    };
    let (limits, too_much): (Vec<(Uuid, BigDecimal)>, _) = match credited_invoice_id {
        Some(credited) => (
            sqlx::query_as(
                "SELECT il.purchase_order_line_id, sum(il.quantity)
                 FROM purchase_invoice_lines il
                 JOIN purchase_order_lines l ON l.id = il.purchase_order_line_id
                 WHERE il.purchase_invoice_id = $1 AND l.purchase_order_id = $2
                 GROUP BY il.purchase_order_line_id",
            )
            .bind(credited)
            .bind(order_id)
            .fetch_all(&mut *conn)
            .await?,
            crate::tenant::invoices::order_links::CREDIT_TOO_MUCH,
        ),
        None => (
            sqlx::query_as(
                // Only a confirmed order is billed (Odoo: nothing to bill
                // on a cancelled order); a draft bill of an order cancelled
                // since is refused until it is unlinked.
                "SELECT v.id,
                     CASE WHEN o.status NOT IN ('purchase', 'done') THEN 0
                          ELSE CASE WHEN v.bill_policy = 'received' THEN v.received ELSE v.quantity END
                               - v.billed
                               + coalesce((SELECT sum(il.quantity) FROM purchase_invoice_lines il
                                           WHERE il.purchase_invoice_id = $2
                                             AND il.purchase_order_line_id = v.id), 0) END
                 FROM purchase_order_line_quantities v
                 JOIN purchase_orders o ON o.id = v.purchase_order_id
                 WHERE v.purchase_order_id = $1",
            )
            .bind(order_id)
            .bind(invoice_id)
            .fetch_all(&mut *conn)
            .await?,
            LINK_TOO_MUCH,
        ),
    };
    let limits: HashMap<Uuid, BigDecimal> = limits.into_iter().collect();
    compare(held, &limits, too_much).map_err(RepositoryError::VatRule)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quantities_add_up_per_order_line() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let (two, three): (BigDecimal, BigDecimal) = (2.into(), 3.into());
        let held = quantities_per_order_line(
            [
                (Some(a), &two),
                (None, &three),
                (Some(a), &three),
                (Some(b), &two),
            ]
            .into_iter(),
        );
        assert_eq!(held.len(), 2);
        assert_eq!(held[&a], BigDecimal::from(5));
        assert_eq!(held[&b], BigDecimal::from(2));
    }
}
