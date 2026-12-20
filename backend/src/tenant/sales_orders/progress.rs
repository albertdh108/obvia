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

//! What is delivered and invoiced of an order, per line and for the whole
//! order, and the quantities a new delivery note or invoice takes. The
//! list computes the same statuses in SQL (repository, `PROGRESS_SQL`).

use crate::tenant::sales::calc::{Discount, cents, line_net};
use bigdecimal::{BigDecimal, RoundingMode, Zero};

/// One order line as far as delivery and invoicing go.
#[derive(Clone, Debug, PartialEq)]
pub struct LineQuantities {
    pub quantity: BigDecimal,
    /// A line with a product is goods and is delivered; any other line is
    /// a service.
    pub is_goods: bool,
    /// On validated delivery notes.
    pub delivered: BigDecimal,
    /// On invoices (draft or final) minus final credit notes.
    pub invoiced: BigDecimal,
}

fn positive(value: BigDecimal) -> BigDecimal {
    if value > BigDecimal::zero() {
        value
    } else {
        BigDecimal::zero()
    }
}

impl LineQuantities {
    /// Still to deliver: goods only.
    pub fn to_deliver(&self) -> BigDecimal {
        if self.is_goods {
            positive(&self.quantity - &self.delivered)
        } else {
            BigDecimal::zero()
        }
    }

    /// What may be invoiced in all: goods as delivered, services as ordered.
    pub fn invoiceable(&self) -> BigDecimal {
        if self.is_goods {
            self.delivered.clone()
        } else {
            self.quantity.clone()
        }
    }

    /// Still to invoice now; never below zero (a delivery cancelled after
    /// invoicing needs a credit note, see docs/sales-orders.md).
    pub fn to_invoice(&self) -> BigDecimal {
        positive(self.invoiceable() - &self.invoiced)
    }

    pub fn fully_invoiced(&self) -> bool {
        self.invoiced >= self.quantity
    }
}

/// none (no goods), to_deliver, partial or delivered.
pub fn delivery_status(lines: &[LineQuantities]) -> &'static str {
    let goods: Vec<&LineQuantities> = lines.iter().filter(|l| l.is_goods).collect();
    if goods.is_empty() {
        "none"
    } else if goods.iter().all(|l| l.delivered >= l.quantity) {
        "delivered"
    } else if goods.iter().any(|l| l.delivered > BigDecimal::zero()) {
        "partial"
    } else {
        "to_deliver"
    }
}

/// to_invoice (something can be invoiced now), invoiced (all of it),
/// partial (some, and nothing can be invoiced now) or nothing.
pub fn invoice_status(lines: &[LineQuantities]) -> &'static str {
    if lines.iter().any(|l| l.to_invoice() > BigDecimal::zero()) {
        "to_invoice"
    } else if !lines.is_empty() && lines.iter().all(LineQuantities::fully_invoiced) {
        "invoiced"
    } else if lines.iter().any(|l| l.invoiced > BigDecimal::zero()) {
        "partial"
    } else {
        "nothing"
    }
}

/// The status shown: draft and cancelled as stored; a confirmed order is
/// done when everything is delivered and invoiced.
pub fn order_status(stored: &str, lines: &[LineQuantities]) -> &'static str {
    match stored {
        "draft" => "draft",
        "cancelled" => "cancelled",
        _ if !lines.is_empty()
            && matches!(delivery_status(lines), "none" | "delivered")
            && invoice_status(lines) == "invoiced" =>
        {
            "done"
        }
        _ => "confirmed",
    }
}

/// The quantity a new delivery note proposes for a line: what is still to
/// deliver, in the two decimals stock moves in (rounded down).
pub fn proposed_delivery(line: &LineQuantities) -> BigDecimal {
    line.to_deliver().with_scale_round(2, RoundingMode::Down)
}

/// The discount and net of an invoice line for `quantity` of an order
/// line. A percentage stays; an amount discount is for the whole order
/// line, so a part of the line gets its share (cents), and the whole line
/// the whole amount.
pub fn invoice_amounts(
    ordered: &BigDecimal,
    quantity: &BigDecimal,
    unit_price: &BigDecimal,
    discount: Discount,
    discount_value: &BigDecimal,
) -> Result<(BigDecimal, BigDecimal), &'static str> {
    let value = match discount {
        Discount::Amount if quantity < ordered && !ordered.is_zero() => {
            cents(&(discount_value * quantity / ordered))
        }
        _ => discount_value.clone(),
    };
    let net = line_net(quantity, unit_price, discount, &value)?;
    Ok((value, net))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn goods(quantity: &str, delivered: &str, invoiced: &str) -> LineQuantities {
        LineQuantities {
            quantity: d(quantity),
            is_goods: true,
            delivered: d(delivered),
            invoiced: d(invoiced),
        }
    }

    fn service(quantity: &str, invoiced: &str) -> LineQuantities {
        LineQuantities {
            quantity: d(quantity),
            is_goods: false,
            delivered: d("0"),
            invoiced: d(invoiced),
        }
    }

    #[test]
    fn goods_are_invoiced_as_delivered_services_as_ordered() {
        let line = goods("10", "4", "0");
        assert_eq!(line.to_deliver(), d("6"));
        assert_eq!(line.to_invoice(), d("4"));
        let line = goods("10", "4", "4");
        assert_eq!(line.to_invoice(), d("0"));
        let line = service("3", "0");
        assert_eq!(line.to_deliver(), d("0"));
        assert_eq!(line.to_invoice(), d("3"));
        assert_eq!(service("3", "1").to_invoice(), d("2"));
    }

    #[test]
    fn nothing_is_invoiced_twice_and_never_below_zero() {
        // A delivery cancelled after invoicing: more invoiced than delivered.
        let line = goods("10", "2", "6");
        assert_eq!(line.to_invoice(), d("0"));
        // A credit note gives the quantity back.
        let credited = goods("10", "6", "4");
        assert_eq!(credited.to_invoice(), d("2"));
        // More delivered than ordered never asks for more delivery.
        assert_eq!(goods("10", "12", "0").to_deliver(), d("0"));
    }

    #[test]
    fn delivery_status_follows_the_goods() {
        assert_eq!(delivery_status(&[service("1", "0")]), "none");
        assert_eq!(
            delivery_status(&[goods("2", "0", "0"), service("1", "0")]),
            "to_deliver"
        );
        assert_eq!(
            delivery_status(&[goods("2", "1", "0"), goods("1", "0", "0")]),
            "partial"
        );
        assert_eq!(
            delivery_status(&[goods("2", "2", "0"), service("1", "0")]),
            "delivered"
        );
    }

    #[test]
    fn invoice_status_and_order_status() {
        let ordered = [goods("10", "0", "0")];
        assert_eq!(invoice_status(&ordered), "nothing");
        assert_eq!(order_status("confirmed", &ordered), "confirmed");
        let delivered_part = [goods("10", "4", "0")];
        assert_eq!(invoice_status(&delivered_part), "to_invoice");
        let invoiced_part = [goods("10", "4", "4")];
        assert_eq!(invoice_status(&invoiced_part), "partial");
        let all = [goods("10", "10", "10"), service("1", "1")];
        assert_eq!(invoice_status(&all), "invoiced");
        assert_eq!(order_status("confirmed", &all), "done");
        assert_eq!(order_status("draft", &all), "draft");
        assert_eq!(order_status("cancelled", &all), "cancelled");
        // Services alone: invoiced is done.
        assert_eq!(order_status("confirmed", &[service("2", "2")]), "done");
        assert_eq!(order_status("confirmed", &[service("2", "0")]), "confirmed");
        assert_eq!(invoice_status(&[]), "nothing");
        assert_eq!(order_status("confirmed", &[]), "confirmed");
    }

    #[test]
    fn proposed_delivery_keeps_two_decimals() {
        assert_eq!(proposed_delivery(&goods("1.505", "0", "0")), d("1.50"));
        assert_eq!(proposed_delivery(&goods("5", "2", "0")), d("3"));
        assert_eq!(proposed_delivery(&service("5", "0")), d("0"));
    }

    #[test]
    fn invoice_amounts_share_an_amount_discount() {
        let (value, net) =
            invoice_amounts(&d("10"), &d("4"), &d("10"), Discount::Amount, &d("10")).unwrap();
        assert_eq!((value, net), (d("4.00"), d("36.00")));
        let (value, net) =
            invoice_amounts(&d("10"), &d("10"), &d("10"), Discount::Amount, &d("10")).unwrap();
        assert_eq!((value, net), (d("10"), d("90.00")));
        let (value, net) =
            invoice_amounts(&d("3"), &d("1"), &d("10"), Discount::Percent, &d("10")).unwrap();
        assert_eq!((value, net), (d("10"), d("9.00")));
        let (value, net) =
            invoice_amounts(&d("3"), &d("1"), &d("10"), Discount::Amount, &d("1")).unwrap();
        assert_eq!((value, net), (d("0.33"), d("9.67")));
    }
}
