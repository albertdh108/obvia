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

//! The rules of purchase orders without a database: line amounts, what
//! is to bill per line (Odoo `qty_to_invoice`), the billing and receipt
//! status of an order, the vendor price of a line (`_select_seller`),
//! order approval, the price tolerance of the three-way match and the
//! split of a price difference between stock and goods already out
//! (`purchase_stock` `_generate_price_difference_vals`). The cases of the
//! tests below come from Odoo 18 Community (`purchase`, `purchase_stock`,
//! `product`, LGPL-3.0): read and rebuilt, not translated.

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::NaiveDate;
use uuid::Uuid;

/// Money: two decimals, half away from zero.
pub fn cents(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

/// The unit price after the line discount, in four decimals (what a bill
/// line and a receipt carry).
pub fn net_unit_price(unit_price: &BigDecimal, discount_percent: &BigDecimal) -> BigDecimal {
    let hundred = BigDecimal::from(100);
    (unit_price * (&hundred - discount_percent) / hundred).with_scale_round(4, RoundingMode::HalfUp)
}

/// The net of a line: quantity × the unit price after discount (in four
/// decimals, [`net_unit_price`]), in cents: the same rounding as the bill
/// line and the receipt, so a bill of the whole line has the order's net.
pub fn line_net(
    quantity: &BigDecimal,
    unit_price: &BigDecimal,
    discount_percent: &BigDecimal,
) -> BigDecimal {
    cents(&(quantity * net_unit_price(unit_price, discount_percent)))
}

/// What an order line holds.
#[derive(Clone, Debug, PartialEq)]
pub struct LineQuantities {
    pub quantity: BigDecimal,
    pub received: BigDecimal,
    pub billed: BigDecimal,
    /// `received` or `ordered`.
    pub bill_policy: String,
}

/// Whether the order is confirmed (Odoo states purchase and done).
pub fn is_confirmed(status: &str) -> bool {
    matches!(status, "purchase" | "done")
}

/// What is still to bill of a line (Odoo `qty_to_invoice`): the ordered
/// or received quantity minus what is billed; negative after a return of
/// billed goods (a credit note is due); zero before confirmation.
pub fn to_bill(status: &str, line: &LineQuantities) -> BigDecimal {
    if !is_confirmed(status) {
        return BigDecimal::zero();
    }
    let basis = if line.bill_policy == "received" {
        &line.received
    } else {
        &line.quantity
    };
    basis - &line.billed
}

/// The billing status of an order (Odoo `invoice_status`): `no` (Nothing
/// to Bill), `to_bill` (Waiting Bills), `billed` (Fully Billed).
pub fn billing_status(status: &str, lines: &[LineQuantities], has_bills: bool) -> &'static str {
    if !is_confirmed(status) {
        return "no";
    }
    if lines.iter().any(|l| !to_bill(status, l).is_zero()) {
        "to_bill"
    } else if has_bills {
        "billed"
    } else {
        "no"
    }
}

/// The receipt status of an order (Odoo `receipt_status` of
/// `purchase_stock`) from its receipts (`ready` or `done`, returns left
/// out): none without receipts, `pending` (Not Received), `partial`,
/// `full` (Fully Received, also when the rest was dropped without a
/// backorder).
pub fn receipt_status(receipts: &[&str]) -> Option<&'static str> {
    if receipts.is_empty() {
        None
    } else if receipts.iter().all(|s| *s == "done") {
        Some("full")
    } else if receipts.contains(&"done") {
        Some("partial")
    } else {
        Some("pending")
    }
}

/// A vendor price (Odoo `product.supplierinfo`).
#[derive(Clone, Debug, PartialEq)]
pub struct VendorPrice {
    pub id: Uuid,
    pub supplier_id: Uuid,
    pub product_id: Uuid,
    pub min_qty: BigDecimal,
    pub price: BigDecimal,
    pub discount_percent: BigDecimal,
    pub date_start: Option<NaiveDate>,
    pub date_end: Option<NaiveDate>,
    pub delay_days: i32,
    pub sequence: i32,
}

/// The vendor price of a line (Odoo 18 `_select_seller` with its default
/// `ordered_by='price_discounted'`): of the prices of this supplier and
/// product valid on `date` whose minimum quantity is reached, the lowest
/// price after discount, then the sequence, then the oldest. (The order
/// sequence, -min_qty, price of `_prepare_sellers` only decides which
/// vendor when none is given; a purchase order always has one.)
pub fn select_price<'a>(
    prices: &'a [VendorPrice],
    supplier_id: Uuid,
    product_id: Uuid,
    quantity: &BigDecimal,
    date: NaiveDate,
) -> Option<&'a VendorPrice> {
    prices
        .iter()
        .filter(|p| {
            p.supplier_id == supplier_id
                && p.product_id == product_id
                && p.date_start.is_none_or(|start| start <= date)
                && p.date_end.is_none_or(|end| end >= date)
                && *quantity >= p.min_qty
        })
        .min_by(|a, b| {
            net_unit_price(&a.price, &a.discount_percent)
                .cmp(&net_unit_price(&b.price, &b.discount_percent))
                .then(a.sequence.cmp(&b.sequence))
                .then(a.id.cmp(&b.id))
        })
}

/// Whether confirming needs an approval (Odoo `_approval_allowed`, two
/// steps): the setting is on, the total incl. VAT (Odoo `amount_total`)
/// reaches the amount and the user may not approve.
pub fn needs_approval(
    enabled: bool,
    amount: &BigDecimal,
    total: &BigDecimal,
    may_approve: bool,
) -> bool {
    enabled && total >= amount && !may_approve
}

/// Whether a bill price differs from the order price by more than the
/// tolerance (a percentage of the order price; an order price of zero:
/// any other price).
pub fn price_off(
    order_price: &BigDecimal,
    billed_price: &BigDecimal,
    tolerance: &BigDecimal,
) -> bool {
    let difference = (billed_price - order_price).abs();
    if order_price.is_zero() {
        return !difference.is_zero();
    }
    difference * BigDecimal::from(100) > order_price.abs() * tolerance
}

/// The part of a receipt layer a bill line covers (Odoo
/// `_generate_price_difference_vals`): `(already out, still in stock)`.
/// The layer received `layer_qty`, `returned` of it went back to the
/// vendor, `remaining` is still in stock, earlier bills covered
/// `billed_before`; this bill covers `billing`. Billed quantities count
/// first against goods already out. A return that FIFO took from an older
/// layer leaves this one fuller than `layer_qty - returned`: the part in
/// stock is then still at most what the layer holds (the split is by
/// this layer's own state; the total of the bill is right).
pub fn split_billing(
    layer_qty: &BigDecimal,
    returned: &BigDecimal,
    remaining: &BigDecimal,
    billed_before: &BigDecimal,
    billing: &BigDecimal,
) -> (BigDecimal, BigDecimal) {
    let zero = BigDecimal::zero();
    let out = (layer_qty - returned - remaining).max(zero.clone());
    let out_open = (&out - billed_before).max(zero);
    let out_part = out_open.min(billing.clone());
    let in_stock = billing - &out_part;
    (out_part, in_stock)
}

/// The value of a price difference: `(in stock, out)` for the quantities
/// of [`split_billing`] at the difference of the unit costs. The total is
/// rounded once and split in whole cents by quantity
/// (`obvia::common::utils::allocate_cents`), so the two parts sum to the
/// total and neither has the other sign (issue #9).
pub fn difference_values(
    out_qty: &BigDecimal,
    in_stock_qty: &BigDecimal,
    receipt_unit_cost: &BigDecimal,
    billed_unit_cost: &BigDecimal,
) -> (BigDecimal, BigDecimal) {
    let unit = billed_unit_cost - receipt_unit_cost;
    let total = cents(&(&unit * (in_stock_qty + out_qty)));
    let parts =
        obvia::common::utils::allocate_cents(&total, &[in_stock_qty.clone(), out_qty.clone()]);
    (parts[0].clone(), parts[1].clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    fn line(quantity: &str, received: &str, billed: &str, policy: &str) -> LineQuantities {
        LineQuantities {
            quantity: d(quantity),
            received: d(received),
            billed: d(billed),
            bill_policy: policy.to_string(),
        }
    }

    #[test]
    fn amounts_of_a_line() {
        assert_eq!(line_net(&d("3"), &d("10.005"), &d("0")), d("30.02"));
        assert_eq!(line_net(&d("10"), &d("8"), &d("12.5")), d("70.00"));
        // 1000 at 1.2345 less 33 %: the net unit price 0.8271 (four
        // decimals), as on the bill: 827.10, not 827.12.
        assert_eq!(net_unit_price(&d("1.2345"), &d("33")), d("0.8271"));
        assert_eq!(line_net(&d("1000"), &d("1.2345"), &d("33")), d("827.10"));
        assert_eq!(net_unit_price(&d("8"), &d("12.5")), d("7.0000"));
        assert_eq!(net_unit_price(&d("9.99"), &d("10")), d("8.9910"));
    }

    /// Odoo `purchase_stock` `test_00_purchase_order_flow`: two lines of
    /// 5 billed on received quantities: nothing to bill after confirming,
    /// waiting bills after the receipt, fully billed after the bill.
    #[test]
    fn odoo_purchase_order_flow_on_received_quantities() {
        let lines =
            |r: &str, b: &str| vec![line("5", r, b, "received"), line("5", r, b, "received")];
        assert_eq!(billing_status("draft", &lines("0", "0"), false), "no");
        assert_eq!(billing_status("purchase", &lines("0", "0"), false), "no");
        assert_eq!(
            billing_status("purchase", &lines("5", "0"), false),
            "to_bill"
        );
        assert_eq!(
            to_bill("purchase", &line("5", "5", "0", "received")),
            d("5")
        );
        assert_eq!(billing_status("purchase", &lines("5", "5"), true), "billed");
        // A locked order bills the same way.
        assert_eq!(billing_status("done", &lines("5", "0"), false), "to_bill");
    }

    /// Odoo `purchase` `test_invoice_status` (control policy on ordered
    /// quantities): to bill as soon as it is confirmed.
    #[test]
    fn odoo_ordered_quantities() {
        let l = line("10", "0", "0", "ordered");
        assert_eq!(to_bill("purchase", &l), d("10"));
        assert_eq!(to_bill("sent", &l), d("0"));
        assert_eq!(billing_status("purchase", &[l], false), "to_bill");
        let l = line("10", "0", "10", "ordered");
        assert_eq!(billing_status("purchase", &[l], true), "billed");
    }

    /// Odoo `purchase_stock` `test_02_po_return`: receive 5, bill 5,
    /// return 2: -2 to bill (a credit note), waiting bills again.
    #[test]
    fn odoo_return_after_the_bill() {
        let l = line("5", "3", "5", "received");
        assert_eq!(to_bill("purchase", &l), d("-2"));
        assert_eq!(billing_status("purchase", &[l], true), "to_bill");
    }

    #[test]
    fn partial_receipt_then_backorder() {
        let l = line("10", "4", "4", "received");
        assert_eq!(to_bill("purchase", &l), d("0"));
        assert_eq!(billing_status("purchase", &[l], true), "billed");
        assert_eq!(receipt_status(&["done", "ready"]), Some("partial"));
        assert_eq!(receipt_status(&["ready"]), Some("pending"));
        assert_eq!(receipt_status(&["done", "done"]), Some("full"));
        assert_eq!(receipt_status(&[]), None);
    }

    fn price(
        n: u128,
        min: &str,
        price: &str,
        start: Option<&str>,
        end: Option<&str>,
    ) -> VendorPrice {
        VendorPrice {
            id: Uuid::from_u128(n),
            supplier_id: Uuid::from_u128(0x5),
            product_id: Uuid::from_u128(0xa),
            min_qty: d(min),
            price: d(price),
            discount_percent: d("0"),
            date_start: start.map(|s| s.parse().unwrap()),
            date_end: end.map(|s| s.parse().unwrap()),
            delay_days: 0,
            sequence: 1,
        }
    }

    /// Odoo `product` `test_seller` cases: the minimum quantity, the
    /// validity dates and the supplier decide; the lowest price wins.
    #[test]
    fn odoo_select_seller() {
        let s = Uuid::from_u128(0x5);
        let p = Uuid::from_u128(0xa);
        let day: NaiveDate = "2027-03-01".parse().unwrap();
        let prices = vec![
            price(1, "1", "10", None, None),
            price(2, "10", "8", None, None),
            price(3, "1", "7", Some("2027-04-01"), None),
            price(4, "1", "6", None, Some("2027-02-28")),
        ];
        let pick = |q: &str| select_price(&prices, s, p, &d(q), day).map(|v| v.id.as_u128());
        assert_eq!(pick("5"), Some(1));
        assert_eq!(pick("10"), Some(2));
        assert_eq!(pick("0.5"), None);
        // Another supplier or product: no price.
        assert!(select_price(&prices, Uuid::from_u128(6), p, &d("5"), day).is_none());
        assert!(select_price(&prices, s, Uuid::from_u128(7), &d("5"), day).is_none());
        // On 1 April the price of 7 starts.
        let april: NaiveDate = "2027-04-01".parse().unwrap();
        assert_eq!(
            select_price(&prices, s, p, &d("5"), april).map(|v| v.id.as_u128()),
            Some(3)
        );
        // The discount counts: 9 less 20 % is cheaper than 8.
        let mut discounted = price(5, "1", "9", None, None);
        discounted.discount_percent = d("20");
        let with = [prices.clone(), vec![discounted]].concat();
        assert_eq!(
            select_price(&with, s, p, &d("10"), day).map(|v| v.id.as_u128()),
            Some(5)
        );
    }

    /// Odoo `_approval_allowed`: one step, below the amount, or a manager.
    #[test]
    fn odoo_order_approval() {
        assert!(!needs_approval(false, &d("1000"), &d("5000"), false));
        assert!(!needs_approval(true, &d("1000"), &d("999.99"), false));
        assert!(needs_approval(true, &d("1000"), &d("1000"), false));
        assert!(!needs_approval(true, &d("1000"), &d("5000"), true));
    }

    #[test]
    fn price_tolerance() {
        assert!(!price_off(&d("10"), &d("10.20"), &d("2")));
        assert!(price_off(&d("10"), &d("10.21"), &d("2")));
        assert!(price_off(&d("10"), &d("9.70"), &d("2")));
        assert!(!price_off(&d("0"), &d("0"), &d("2")));
        assert!(price_off(&d("0"), &d("1"), &d("2")));
    }

    /// Odoo `purchase_stock` `test_pdiff_fifo` style: receive 10 at 10,
    /// deliver 4, bill 10 at 12: 4 × 2 = 8 to the goods out, 6 × 2 = 12
    /// to the layer.
    #[test]
    fn odoo_price_difference_with_part_delivered() {
        let (out, stock) = split_billing(&d("10"), &d("0"), &d("6"), &d("0"), &d("10"));
        assert_eq!((out.clone(), stock.clone()), (d("4"), d("6")));
        assert_eq!(
            difference_values(&out, &stock, &d("10"), &d("12")),
            (d("12.00"), d("8.00"))
        );
    }

    /// A return goes out at FIFO, so it can take an older layer than the
    /// receipt it comes from: this layer then counts 3 returned while all
    /// 10 are still on it (or 8 of them sold). The split never puts more
    /// in stock than the layer holds, and the bill covers 7 either way.
    #[test]
    fn a_return_taken_from_an_older_layer() {
        // Nothing sold: 7 in stock, nothing out.
        assert_eq!(
            split_billing(&d("10"), &d("3"), &d("10"), &d("0"), &d("7")),
            (d("0"), d("7"))
        );
        // 8 sold from this layer: 2 still on it, 5 out.
        assert_eq!(
            split_billing(&d("10"), &d("3"), &d("2"), &d("0"), &d("7")),
            (d("5"), d("2"))
        );
    }

    /// Rounding each part apart gave 0.01 + 0.01 for a difference of 0.005
    /// on 1 + 1 (total 0.01), and -0.02 - 0.01 for -0.005 on 3 + 1 (total
    /// -0.02): the parts now split the rounded total (issue #9).
    #[test]
    fn the_parts_split_the_rounded_total() {
        assert_eq!(
            difference_values(&d("1"), &d("1"), &d("10"), &d("10.005")),
            (d("0.01"), d("0.00"))
        );
        assert_eq!(
            difference_values(&d("1"), &d("2"), &d("10"), &d("10.0033")),
            (d("0.01"), d("0.00"))
        );
        assert_eq!(
            difference_values(&d("1"), &d("3"), &d("10"), &d("9.995")),
            (d("-0.02"), d("0.00"))
        );
    }

    /// Two bills of one receipt (Odoo: earlier bills on the same layer):
    /// receive 10, deliver 4, bill 5 then 5: the first covers the 4 out
    /// and 1 in stock, the second 5 in stock.
    #[test]
    fn odoo_price_difference_over_two_bills() {
        assert_eq!(
            split_billing(&d("10"), &d("0"), &d("6"), &d("0"), &d("5")),
            (d("4"), d("1"))
        );
        assert_eq!(
            split_billing(&d("10"), &d("0"), &d("6"), &d("5"), &d("5")),
            (d("0"), d("5"))
        );
    }

    /// A return to the vendor is not billed: receive 10, return 2 (taken
    /// from this layer), 8 remain: nothing is out.
    #[test]
    fn price_difference_after_a_return() {
        assert_eq!(
            split_billing(&d("10"), &d("2"), &d("8"), &d("0"), &d("8")),
            (d("0"), d("8"))
        );
    }
}
