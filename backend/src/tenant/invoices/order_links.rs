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

//! The order lines an invoice line invoices (`sales_order_line_id`): the
//! server checks them on every save of a draft, so an invoice never holds
//! more of an order line than may be invoiced, and a credit note never more
//! than the invoice it credits.

use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::sales::lines::SalesLineInput;
use bigdecimal::BigDecimal;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

/// A line refers to an order line, but the invoice does not come from an order.
pub const LINK_WITHOUT_ORDER: &str =
    "A számlasor rendeléssorra hivatkozik, de a számla nem rendelésből készült";
/// A line refers to an order line of another order.
pub const LINK_OTHER_ORDER: &str = "A számlasor egy másik rendelés sorára hivatkozik";
/// More of an order line than is still to invoice.
pub const LINK_TOO_MUCH: &str = "Több, mint amennyi a rendelésből még számlázható";
/// A credit note line holds more than the credited invoice.
pub const CREDIT_TOO_MUCH: &str = "Több, mint amennyi a jóváírt számlán szerepel";
/// The customer of an invoice made from an order stays the customer of the order.
pub const ORDER_CUSTOMER: &str = "Rendelésből készült számla vevője nem módosítható";

/// What the draft holds per order line.
fn quantities_per_order_line(lines: &[SalesLineInput]) -> HashMap<Uuid, BigDecimal> {
    let mut sums: HashMap<Uuid, BigDecimal> = HashMap::new();
    for line in lines {
        if let Some(id) = line.sales_order_line_id {
            *sums.entry(id).or_default() += &line.quantity;
        }
    }
    sums
}

/// Compares what the draft holds per order line with the limits: an order
/// line without a limit does not belong to the order; above its limit it
/// is too much.
pub fn compare(
    held: &HashMap<Uuid, BigDecimal>,
    limits: &HashMap<Uuid, BigDecimal>,
    too_much: &'static str,
) -> Result<(), &'static str> {
    for (id, quantity) in held {
        match limits.get(id) {
            None => return Err(LINK_OTHER_ORDER),
            Some(limit) if quantity > limit => return Err(too_much),
            Some(_) => {}
        }
    }
    Ok(())
}

/// The links of the lines of draft `invoice_id` (an invoice, or a credit
/// note of `credited_invoice_id`) with `sales_order_id`, which the caller
/// has locked. The draft's own current lines are not counted as invoiced.
pub async fn check(
    conn: &mut PgConnection,
    invoice_id: Option<Uuid>,
    sales_order_id: Option<Uuid>,
    credited_invoice_id: Option<Uuid>,
    lines: &[SalesLineInput],
) -> RepositoryResult<()> {
    let held = quantities_per_order_line(lines);
    if held.is_empty() {
        return Ok(());
    }
    let Some(order_id) = sales_order_id else {
        return Err(RepositoryError::VatRule(LINK_WITHOUT_ORDER));
    };
    let (limits, too_much): (Vec<(Uuid, BigDecimal)>, _) = match credited_invoice_id {
        Some(credited) => (
            sqlx::query_as(
                "SELECT il.sales_order_line_id, sum(il.quantity)
                 FROM invoice_lines il
                 JOIN sales_order_lines l ON l.id = il.sales_order_line_id
                 WHERE il.invoice_id = $1 AND l.sales_order_id = $2
                 GROUP BY il.sales_order_line_id",
            )
            .bind(credited)
            .bind(order_id)
            .fetch_all(&mut *conn)
            .await?,
            CREDIT_TOO_MUCH,
        ),
        None => (
            sqlx::query_as(
                "SELECT v.id,
                     CASE WHEN v.is_goods THEN v.delivered ELSE v.quantity END - v.invoiced
                     + coalesce((SELECT sum(il.quantity) FROM invoice_lines il
                                 WHERE il.invoice_id = $2 AND il.sales_order_line_id = v.id), 0)
                 FROM sales_order_line_quantities v WHERE v.sales_order_id = $1",
            )
            .bind(order_id)
            .bind(invoice_id)
            .fetch_all(&mut *conn)
            .await?,
            LINK_TOO_MUCH,
        ),
    };
    let limits: HashMap<Uuid, BigDecimal> = limits.into_iter().collect();
    compare(&held, &limits, too_much).map_err(RepositoryError::VatRule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn test_compare_refuses_other_orders_and_too_much() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let limits = HashMap::from([(a, d("3"))]);
        let ok = HashMap::from([(a, d("3"))]);
        assert_eq!(compare(&ok, &limits, LINK_TOO_MUCH), Ok(()));
        let more = HashMap::from([(a, d("3.5"))]);
        assert_eq!(compare(&more, &limits, LINK_TOO_MUCH), Err(LINK_TOO_MUCH));
        let other = HashMap::from([(b, d("1"))]);
        assert_eq!(
            compare(&other, &limits, CREDIT_TOO_MUCH),
            Err(LINK_OTHER_ORDER)
        );
    }
}
