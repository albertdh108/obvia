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

//! The valuation of one product, without a database: incoming layers,
//! outgoing movements by FIFO, average cost (AVCO) or standard price, the
//! correction of negative stock at the next receipt, value-only
//! adjustments (price difference, landed costs). The rules follow Odoo 18
//! `stock_account` (`product.product._run_fifo`, `_run_fifo_vacuum`,
//! `_prepare_in_svl_vals`, `_prepare_out_svl_vals`; LGPL-3.0), rebuilt
//! here; the tests port its FIFO and AVCO cases.
//!
//! Values have two decimals (rounded half up, as Odoo rounds to the
//! currency), unit costs four.

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How a product's outgoing goods are valued (Odoo `property_cost_method`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CostMethod {
    Fifo,
    Average,
    Standard,
}

impl CostMethod {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "fifo" => Some(Self::Fifo),
            "average" => Some(Self::Average),
            "standard" => Some(Self::Standard),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Fifo => "fifo",
            Self::Average => "average",
            Self::Standard => "standard",
        }
    }
}

/// An incoming layer with something left.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenLayer {
    pub id: Uuid,
    pub remaining_qty: BigDecimal,
    pub remaining_value: BigDecimal,
}

/// An outgoing layer that took more than the layers held (FIFO and AVCO):
/// `remaining_qty` is negative, `unit_cost` the estimate it was valued at
/// and `remaining_value` (negative) the part of that estimate not yet
/// corrected by a receipt. A receipt that covers the rest corrects exactly
/// that, so split receipts leave nothing at zero quantity (issue #9).
#[derive(Clone, Debug, PartialEq)]
pub struct NegativeLayer {
    pub id: Uuid,
    pub remaining_qty: BigDecimal,
    pub unit_cost: BigDecimal,
    pub remaining_value: BigDecimal,
}

/// The valuation of a product: the sum of its layers and what is open.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductState {
    pub method: CostMethod,
    /// Odoo `standard_price`: set by hand for standard, computed for FIFO
    /// and AVCO.
    pub cost: BigDecimal,
    /// The sum of the quantities of all layers.
    pub quantity: BigDecimal,
    /// The sum of the values of all layers.
    pub value: BigDecimal,
    /// Incoming layers with a remaining quantity, oldest first.
    pub open: Vec<OpenLayer>,
    /// Outgoing layers not yet covered, oldest first.
    pub negatives: Vec<NegativeLayer>,
}

/// What an outgoing movement took from an open layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub layer_id: Uuid,
    pub quantity: BigDecimal,
    pub value: BigDecimal,
}

/// The valuation of an outgoing movement.
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    /// The cost of the goods (positive); the layer's value is its negative.
    pub value: BigDecimal,
    pub unit_cost: BigDecimal,
    pub takes: Vec<Take>,
    /// What no layer covered (FIFO): the layer's remaining quantity is its
    /// negative.
    pub missing: BigDecimal,
}

/// The correction of a negative layer by a receipt (Odoo: "Revaluation of
/// ... (negative inventory)"): a value-only layer of `correction` on the
/// negative layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Vacuum {
    pub negative_id: Uuid,
    pub quantity: BigDecimal,
    pub correction: BigDecimal,
}

/// The valuation of an incoming movement.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub value: BigDecimal,
    pub unit_cost: BigDecimal,
    pub remaining_qty: BigDecimal,
    pub remaining_value: BigDecimal,
    pub vacuum: Vec<Vacuum>,
}

/// Two decimals, half up.
pub fn money(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

/// Four decimals, half up (unit costs).
pub fn unit(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(4, RoundingMode::HalfUp)
}

fn min(a: &BigDecimal, b: &BigDecimal) -> BigDecimal {
    if a < b { a.clone() } else { b.clone() }
}

impl ProductState {
    pub fn new(method: CostMethod, cost: BigDecimal) -> Self {
        ProductState {
            method,
            cost,
            quantity: BigDecimal::zero(),
            value: BigDecimal::zero(),
            open: Vec::new(),
            negatives: Vec::new(),
        }
    }

    /// The average unit value of what is on hand, or the cost when nothing
    /// is.
    pub fn average(&self) -> BigDecimal {
        if self.quantity > BigDecimal::zero() {
            unit(&(&self.value / &self.quantity))
        } else {
            self.cost.clone()
        }
    }

    fn update_cost(&mut self, last: Option<BigDecimal>) {
        match self.method {
            CostMethod::Standard => {}
            CostMethod::Average | CostMethod::Fifo => {
                if self.quantity > BigDecimal::zero() {
                    self.cost = unit(&(&self.value / &self.quantity));
                } else if let Some(last) = last {
                    self.cost = last;
                }
            }
        }
    }

    /// Takes `quantity` from the open layers, oldest first. Each takes at
    /// its own unit value (FIFO); the last unit of a layer takes the rest
    /// of its value. Returns the takes, what was missing and the unit value
    /// of the last layer taken from.
    fn take_fifo(&mut self, quantity: &BigDecimal) -> (Vec<Take>, BigDecimal, Option<BigDecimal>) {
        let mut left = quantity.clone();
        let mut takes = Vec::new();
        let mut last = None;
        for layer in self.open.iter_mut() {
            if left <= BigDecimal::zero() {
                break;
            }
            if layer.remaining_qty <= BigDecimal::zero() {
                continue;
            }
            let layer_unit = &layer.remaining_value / &layer.remaining_qty;
            last = Some(unit(&layer_unit));
            let take = min(&left, &layer.remaining_qty);
            let value = if take == layer.remaining_qty {
                layer.remaining_value.clone()
            } else {
                money(&(&layer_unit * &take))
            };
            layer.remaining_qty -= &take;
            layer.remaining_value -= &value;
            left -= &take;
            takes.push(Take {
                layer_id: layer.id,
                quantity: take,
                value,
            });
        }
        self.open.retain(|l| l.remaining_qty > BigDecimal::zero());
        (takes, left, last)
    }

    /// An outgoing movement of `quantity` (positive).
    pub fn outgoing(&mut self, id: Uuid, quantity: &BigDecimal) -> Outgoing {
        let out = match self.method {
            CostMethod::Fifo => {
                let (takes, missing, last) = self.take_fifo(quantity);
                let taken: BigDecimal = takes.iter().map(|t| &t.value).sum();
                if missing > BigDecimal::zero() {
                    // Odoo: the part no layer covers at the last FIFO
                    // price, or the product cost.
                    let price = last.clone().unwrap_or_else(|| self.cost.clone());
                    let estimate = money(&(&price * &missing));
                    let value = &taken + &estimate;
                    self.negatives.push(NegativeLayer {
                        id,
                        remaining_qty: -missing.clone(),
                        unit_cost: price.clone(),
                        remaining_value: -estimate,
                    });
                    Outgoing {
                        value,
                        unit_cost: price,
                        takes,
                        missing,
                    }
                } else {
                    Outgoing {
                        unit_cost: unit(&(&taken / quantity)),
                        value: taken,
                        takes,
                        missing,
                    }
                }
            }
            CostMethod::Average | CostMethod::Standard => {
                let average = self.method == CostMethod::Average;
                let price = if average {
                    self.average()
                } else {
                    self.cost.clone()
                };
                let on_hand = if self.quantity > BigDecimal::zero() {
                    self.quantity.clone()
                } else {
                    BigDecimal::zero()
                };
                // AVCO: what is not on hand is negative stock, valued at
                // the average now and corrected at the next receipt (Odoo
                // runs `_run_fifo_vacuum` for AVCO as for FIFO).
                let missing = if average && *quantity > on_hand {
                    quantity - &on_hand
                } else {
                    BigDecimal::zero()
                };
                // The last units on hand take the whole value left (no
                // rounding rest stays behind).
                let value = if average && on_hand > BigDecimal::zero() && *quantity >= on_hand {
                    &self.value + money(&(&price * &missing))
                } else {
                    money(&(&price * quantity))
                };
                let (takes, _, _) = self.take_fifo(quantity);
                if missing > BigDecimal::zero() {
                    self.negatives.push(NegativeLayer {
                        id,
                        remaining_qty: -missing.clone(),
                        unit_cost: price.clone(),
                        remaining_value: -money(&(&price * &missing)),
                    });
                }
                // What is left of the layers is worth the new unit value.
                Outgoing {
                    value,
                    unit_cost: price,
                    takes,
                    missing,
                }
            }
        };
        self.quantity -= quantity;
        self.value -= &out.value;
        if self.method != CostMethod::Fifo {
            self.revalue_open();
        }
        self.update_cost(Some(out.unit_cost.clone()));
        out
    }

    /// AVCO and standard: the open layers carry the value on hand, spread
    /// by quantity in whole cents (no layer gets the other sign, issue #9).
    fn revalue_open(&mut self) {
        let total: BigDecimal = self.open.iter().map(|l| &l.remaining_qty).sum();
        if total.is_zero() {
            return;
        }
        let weights: Vec<BigDecimal> = self.open.iter().map(|l| l.remaining_qty.clone()).collect();
        let shares = obvia::common::utils::allocate_cents(&self.value, &weights);
        for (layer, share) in self.open.iter_mut().zip(shares) {
            layer.remaining_value = share;
        }
    }

    /// An incoming movement of `quantity` at `unit_cost` (standard: the
    /// standard price). A FIFO or AVCO receipt first covers negative
    /// layers: the difference between their estimate and the receipt's
    /// price is a correction on them (to the cost of goods sold).
    pub fn incoming(
        &mut self,
        id: Uuid,
        quantity: &BigDecimal,
        unit_cost: &BigDecimal,
    ) -> Incoming {
        let price = match self.method {
            CostMethod::Standard => self.cost.clone(),
            _ => unit(unit_cost),
        };
        let value = money(&(&price * quantity));
        let mut remaining_qty = quantity.clone();
        let mut remaining_value = value.clone();
        let mut vacuum = Vec::new();
        if self.method != CostMethod::Standard {
            for negative in self.negatives.iter_mut() {
                if remaining_qty <= BigDecimal::zero() {
                    break;
                }
                let take = min(&-negative.remaining_qty.clone(), &remaining_qty);
                let real = if take == remaining_qty {
                    remaining_value.clone()
                } else {
                    money(&(&remaining_value / &remaining_qty * &take))
                };
                // A part of a negative layer corrects its share of what is
                // left of the estimate, the last part all that is left, so
                // no part corrects more than the estimate holds (issue #9).
                let estimated = if take == -negative.remaining_qty.clone() {
                    -negative.remaining_value.clone()
                } else {
                    money(&(&negative.remaining_value * &take / &negative.remaining_qty))
                };
                remaining_qty -= &take;
                remaining_value -= &real;
                negative.remaining_qty += &take;
                negative.remaining_value += &estimated;
                vacuum.push(Vacuum {
                    negative_id: negative.id,
                    quantity: take,
                    correction: estimated - real,
                });
            }
            self.negatives
                .retain(|n| n.remaining_qty < BigDecimal::zero());
        }
        if remaining_qty > BigDecimal::zero() {
            self.open.push(OpenLayer {
                id,
                remaining_qty: remaining_qty.clone(),
                remaining_value: remaining_value.clone(),
            });
        }
        self.quantity += quantity;
        self.value += &value;
        for v in &vacuum {
            self.value += &v.correction;
        }
        if self.method != CostMethod::Fifo {
            self.revalue_open();
        }
        self.update_cost(Some(price.clone()));
        Incoming {
            value,
            unit_cost: price,
            remaining_qty,
            remaining_value,
            vacuum,
        }
    }

    /// A value-only layer on the open layer `layer_id` (price difference,
    /// landed cost): its remaining value grows by `amount`.
    pub fn add_value(&mut self, layer_id: Uuid, amount: &BigDecimal) {
        if let Some(layer) = self.open.iter_mut().find(|l| l.id == layer_id) {
            layer.remaining_value += amount;
        }
        self.value += amount;
        if self.method != CostMethod::Fifo {
            self.revalue_open();
        }
        self.update_cost(None);
    }
}

/// The price difference of a receipt (Odoo: vendor bill price against the
/// receipt price): `(in stock, consumed)`. The part of the layer still in
/// stock goes to the layer, the rest to the cost of goods sold.
pub fn price_difference(
    quantity: &BigDecimal,
    remaining_qty: &BigDecimal,
    received_unit_cost: &BigDecimal,
    billed_unit_cost: &BigDecimal,
) -> (BigDecimal, BigDecimal) {
    if quantity.is_zero() {
        return (BigDecimal::zero(), BigDecimal::zero());
    }
    let total = money(&((billed_unit_cost - received_unit_cost) * quantity));
    let in_stock = money(&(&total * remaining_qty / quantity));
    let consumed = &total - &in_stock;
    (in_stock, consumed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    /// The case of the assignment: receive 10 at 5, 10 at 7, deliver 15:
    /// the cost of goods sold is 85, 5 at 7 stay.
    #[test]
    fn fifo_ten_at_five_ten_at_seven_fifteen_out() {
        let mut p = ProductState::new(CostMethod::Fifo, d("0"));
        p.incoming(id(1), &d("10"), &d("5"));
        p.incoming(id(2), &d("10"), &d("7"));
        let out = p.outgoing(id(3), &d("15"));
        assert_eq!(out.value, d("85.00"));
        assert_eq!(out.missing, d("0"));
        assert_eq!(out.takes.len(), 2);
        assert_eq!(p.quantity, d("5"));
        assert_eq!(p.value, d("35.00"));
        assert_eq!(p.open[0].id, id(2));
        assert_eq!(p.cost, d("7.0000"));
    }

    /// AVCO with negative stock (Odoo `_run_fifo_vacuum` for average cost):
    /// out 5 with nothing on hand at the cost 10 (value -50), then in 5 at
    /// 12 (+60): the out is corrected by -10 to the cost of goods sold, and
    /// the product ends at quantity 0, value 0.
    #[test]
    fn average_negative_stock_corrected_at_the_next_receipt() {
        let mut p = ProductState::new(CostMethod::Average, d("10"));
        let out = p.outgoing(id(1), &d("5"));
        assert_eq!(out.value, d("50.00"));
        assert_eq!(out.missing, d("5"));
        assert_eq!(p.negatives.len(), 1);
        let incoming = p.incoming(id(2), &d("5"), &d("12"));
        assert_eq!(incoming.value, d("60.00"));
        assert_eq!(incoming.vacuum.len(), 1);
        assert_eq!(incoming.vacuum[0].negative_id, id(1));
        assert_eq!(incoming.vacuum[0].correction, d("-10.00"));
        assert_eq!(incoming.remaining_qty, d("0"));
        assert!(p.negatives.is_empty());
        assert!(p.open.is_empty());
        assert_eq!(p.quantity, d("0"));
        assert_eq!(p.value, d("0.00"));
    }

    /// AVCO: 3 on hand at 10, 5 out: the 3 take their value (30), the 2
    /// missing the average (20); a receipt of 4 at 11 corrects the 2 by -2
    /// and keeps 2 at 22.
    #[test]
    fn average_out_beyond_the_stock_on_hand() {
        let mut p = ProductState::new(CostMethod::Average, d("0"));
        p.incoming(id(1), &d("3"), &d("10"));
        let out = p.outgoing(id(2), &d("5"));
        assert_eq!(out.value, d("50.00"));
        assert_eq!(out.missing, d("2"));
        assert_eq!(p.quantity, d("-2"));
        let incoming = p.incoming(id(3), &d("4"), &d("11"));
        assert_eq!(incoming.vacuum[0].correction, d("-2.00"));
        assert_eq!(p.quantity, d("2"));
        assert_eq!(p.value, d("22.00"));
        assert_eq!(p.cost, d("11.0000"));
    }

    /// Issue #9: one unit out at the cost 1.01 with nothing on hand, then
    /// two receipts of 0.5 at 1.00. Each receipt corrects its part of the
    /// estimate, the last one what is left of it, so the two corrections
    /// are the 0.01 of one receipt of 1 and the product ends at value 0
    /// (not 0.01 at quantity 0). FIFO and AVCO.
    #[test]
    fn split_receipts_clear_negative_stock_as_one_receipt() {
        for method in [CostMethod::Fifo, CostMethod::Average] {
            let mut split = ProductState::new(method, d("1.01"));
            assert_eq!(split.outgoing(id(1), &d("1")).value, d("1.01"));
            let a = split.incoming(id(2), &d("0.5"), &d("1.00"));
            assert_eq!(split.negatives[0].remaining_value, d("-0.50"));
            let b = split.incoming(id(3), &d("0.5"), &d("1.00"));
            let mut whole = ProductState::new(method, d("1.01"));
            whole.outgoing(id(1), &d("1"));
            let one = whole.incoming(id(2), &d("1"), &d("1.00"));
            let corrections = &a.vacuum[0].correction + &b.vacuum[0].correction;
            assert_eq!(corrections, one.vacuum[0].correction, "{method:?}");
            assert_eq!(corrections, d("0.01"), "{method:?}");
            assert!(split.negatives.is_empty());
            assert_eq!(split.quantity, d("0"));
            assert_eq!(split.value, d("0"), "{method:?}");
            assert_eq!(split.value, whole.value);
        }
    }

    /// Partial covers of a negative layer correct their share of the
    /// estimate still open: 2 out at 0.0125 (estimate 0.03), five receipts
    /// of 0.40 at 0 correct 0.01, 0.01, 0, 0.01, 0, never a negative part
    /// (rounding 0.005 per part would give 0.01 four times and -0.01).
    #[test]
    fn partial_covers_never_correct_more_than_the_estimate() {
        for method in [CostMethod::Fifo, CostMethod::Average] {
            let mut p = ProductState::new(method, d("0.0125"));
            assert_eq!(p.outgoing(id(1), &d("2.00")).value, d("0.03"));
            let mut corrections = Vec::new();
            for n in 0..5 {
                let receipt = p.incoming(id(2 + n), &d("0.40"), &d("0"));
                corrections.push(receipt.vacuum[0].correction.clone());
            }
            assert_eq!(
                corrections,
                [d("0.01"), d("0.01"), d("0"), d("0.01"), d("0")],
                "{method:?}"
            );
            assert!(p.negatives.is_empty());
            assert_eq!(p.quantity, d("0"));
            assert_eq!(p.value, d("0"), "{method:?}");
        }
    }

    /// AVCO spreads the value on hand over the open layers by quantity:
    /// 0.02 over four equal layers is one cent for two of them, never -0.01
    /// for the last (the rounding of issue #9).
    #[test]
    fn average_open_layers_never_get_the_other_sign() {
        let mut p = ProductState::new(CostMethod::Average, d("0"));
        for n in 1..=4 {
            p.incoming(id(n), &d("1"), &d("0"));
        }
        p.add_value(id(1), &d("0.02"));
        let values: Vec<BigDecimal> = p.open.iter().map(|l| l.remaining_value.clone()).collect();
        assert_eq!(values, [d("0.01"), d("0.01"), d("0"), d("0")]);
    }

    /// Odoo `test_fifo_perpetual_3` (stock_account, LGPL-3.0): 10 at 100,
    /// 10 at 80, 15 out cost 1400; 5 left on the second layer.
    #[test]
    fn odoo_fifo_perpetual_3() {
        let mut p = ProductState::new(CostMethod::Fifo, d("0"));
        p.incoming(id(1), &d("10"), &d("100"));
        p.incoming(id(2), &d("10"), &d("80"));
        let out = p.outgoing(id(3), &d("15"));
        assert_eq!(out.value, d("1400.00"));
        assert_eq!(p.open.len(), 1);
        assert_eq!(p.open[0].remaining_qty, d("5"));
    }

    /// Odoo `test_fifo_perpetual_1`: negative stock valued at the last FIFO
    /// price, corrected by the next receipt (the vacuum of -20). The
    /// increase of the first receipt in Odoo is a third layer of 2 at 10.
    #[test]
    fn odoo_fifo_perpetual_1_negative_stock() {
        let mut p = ProductState::new(CostMethod::Fifo, d("0"));
        assert_eq!(p.incoming(id(1), &d("10"), &d("10")).value, d("100.00"));
        assert_eq!(p.incoming(id(2), &d("10"), &d("8")).value, d("80.00"));
        assert_eq!(p.outgoing(id(3), &d("3")).value, d("30.00"));
        assert_eq!(p.incoming(id(4), &d("2"), &d("10")).value, d("20.00"));
        assert_eq!(p.outgoing(id(5), &d("9")).value, d("86.00"));
        let out = p.outgoing(id(6), &d("20"));
        assert_eq!(out.value, d("184.00"));
        assert_eq!(out.missing, d("10"));
        assert_eq!(out.unit_cost, d("10.0000"));
        let receipt = p.incoming(id(7), &d("10"), &d("12"));
        assert_eq!(receipt.value, d("120.00"));
        assert_eq!(receipt.remaining_qty, d("0"));
        assert_eq!(
            receipt.vacuum,
            vec![Vacuum {
                negative_id: id(6),
                quantity: d("10"),
                correction: d("-20.00"),
            }]
        );
        assert_eq!(p.quantity, d("0"));
        assert_eq!(p.value, d("0.00"));
        // Odoo goes on with 4 at 15 (after its edit to 8, -2 left): here
        // 4 at 15 on empty stock.
        p.incoming(id(8), &d("4"), &d("15"));
        assert_eq!(p.value, d("60.00"));
    }

    /// Odoo `test_fifo_negative_1`: out 50 with no layers at the product
    /// cost 8 (-400); 40 at 15 and 20 at 25 correct it (-280, -170); 10
    /// stay worth 250.
    #[test]
    fn odoo_fifo_negative_1() {
        let mut p = ProductState::new(CostMethod::Fifo, d("8"));
        let out = p.outgoing(id(1), &d("50"));
        assert_eq!(out.value, d("400.00"));
        let a = p.incoming(id(2), &d("40"), &d("15"));
        assert_eq!(a.vacuum[0].correction, d("-280.00"));
        let b = p.incoming(id(3), &d("20"), &d("25"));
        assert_eq!(b.vacuum[0].correction, d("-170.00"));
        assert_eq!(b.remaining_qty, d("10"));
        assert_eq!(p.quantity, d("10"));
        assert_eq!(p.value, d("250.00"));
        assert!(p.negatives.is_empty());
    }

    /// Odoo `test_average_perpetual_1`: 60 at 15 and 140 at 15.50, 190 out
    /// at the average 15.35 = 2916.50.
    #[test]
    fn odoo_average_perpetual() {
        let mut p = ProductState::new(CostMethod::Average, d("0"));
        p.incoming(id(1), &d("60"), &d("15"));
        p.incoming(id(2), &d("140"), &d("15.50"));
        assert_eq!(p.cost, d("15.3500"));
        let out = p.outgoing(id(3), &d("190"));
        assert_eq!(out.value, d("2916.50"));
        let last = p.outgoing(id(4), &d("10"));
        assert_eq!(last.value, d("153.50"));
        assert_eq!(p.value, d("0.00"));
    }

    #[test]
    fn standard_price_values_everything_at_the_standard() {
        let mut p = ProductState::new(CostMethod::Standard, d("6"));
        let receipt = p.incoming(id(1), &d("10"), &d("5"));
        assert_eq!(receipt.value, d("60.00"));
        assert_eq!(p.outgoing(id(2), &d("4")).value, d("24.00"));
        assert_eq!(p.value, d("36.00"));
        assert_eq!(p.open[0].remaining_qty, d("6"));
        assert_eq!(p.open[0].remaining_value, d("36.00"));
    }

    #[test]
    fn value_only_layers_raise_the_open_layer() {
        let mut p = ProductState::new(CostMethod::Fifo, d("0"));
        p.incoming(id(1), &d("10"), &d("5"));
        p.outgoing(id(2), &d("4"));
        p.add_value(id(1), &d("6"));
        assert_eq!(p.value, d("36.00"));
        assert_eq!(p.outgoing(id(3), &d("6")).value, d("36.00"));
    }

    /// Received 10 at 5, 4 sold, billed at 6: 6.00 to the layer, 4.00 to
    /// the cost of goods sold.
    #[test]
    fn price_difference_splits_stock_and_sold() {
        assert_eq!(
            price_difference(&d("10"), &d("6"), &d("5"), &d("6")),
            (d("6.00"), d("4.00"))
        );
        assert_eq!(
            price_difference(&d("3"), &d("1"), &d("10"), &d("9")),
            (d("-1.00"), d("-2.00"))
        );
    }
}
