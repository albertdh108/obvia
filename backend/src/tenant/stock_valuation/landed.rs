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

//! The split of landed costs over receipts, without a database. The
//! methods and the rounding follow Odoo 18 `stock_landed_costs`
//! (`stock.landed.cost.compute_landed_cost`, LGPL-3.0), rebuilt here:
//! equal, by quantity, by current cost, by weight, by volume; each share
//! rounded half up to the cent, the rounding rest on the last receipt; a
//! method whose total is zero falls back to equal.

#![allow(clippy::type_complexity)]

use crate::tenant::stock_valuation::engine::money;
use bigdecimal::{BigDecimal, Zero};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SplitMethod {
    Equal,
    ByQuantity,
    ByCurrentCost,
    ByWeight,
    ByVolume,
}

impl SplitMethod {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "equal" => Some(Self::Equal),
            "by_quantity" => Some(Self::ByQuantity),
            "by_current_cost" => Some(Self::ByCurrentCost),
            "by_weight" => Some(Self::ByWeight),
            "by_volume" => Some(Self::ByVolume),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::ByQuantity => "by_quantity",
            Self::ByCurrentCost => "by_current_cost",
            Self::ByWeight => "by_weight",
            Self::ByVolume => "by_volume",
        }
    }
}

/// A receipt the costs go to (Odoo: a valuation adjustment line).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub quantity: BigDecimal,
    /// Total weight and volume (per unit times quantity).
    pub weight: BigDecimal,
    pub volume: BigDecimal,
    /// The value of the receipt's layers (Odoo `former_cost`).
    pub former_cost: BigDecimal,
}

/// The share of `amount` for each target, in the order given.
pub fn split(amount: &BigDecimal, method: SplitMethod, targets: &[Target]) -> Vec<BigDecimal> {
    if targets.is_empty() {
        return Vec::new();
    }
    let total = |f: fn(&Target) -> &BigDecimal| -> BigDecimal { targets.iter().map(f).sum() };
    let basis: Option<(BigDecimal, fn(&Target) -> &BigDecimal)> = match method {
        SplitMethod::Equal => None,
        SplitMethod::ByQuantity => Some((total(|t| &t.quantity), |t| &t.quantity)),
        SplitMethod::ByWeight => Some((total(|t| &t.weight), |t| &t.weight)),
        SplitMethod::ByVolume => Some((total(|t| &t.volume), |t| &t.volume)),
        SplitMethod::ByCurrentCost => Some((total(|t| &t.former_cost), |t| &t.former_cost)),
    };
    let count = BigDecimal::from(targets.len() as i64);
    let mut shares: Vec<BigDecimal> = targets
        .iter()
        .map(|t| match &basis {
            Some((sum, field)) if !sum.is_zero() => money(&(amount * field(t) / sum)),
            _ => money(&(amount / &count)),
        })
        .collect();
    let split: BigDecimal = shares.iter().sum();
    let rest = money(&(amount - split));
    if !rest.is_zero()
        && let Some(last) = shares.last_mut()
    {
        *last += rest;
    }
    shares
}

/// Of a share `cost` of a receipt of `quantity`, of which `remaining` is
/// still in stock: `(to the layer, to the cost of goods sold)`.
pub fn in_stock_share(
    cost: &BigDecimal,
    quantity: &BigDecimal,
    remaining: &BigDecimal,
) -> (BigDecimal, BigDecimal) {
    if quantity.is_zero() {
        return (BigDecimal::zero(), cost.clone());
    }
    let in_stock = money(&(cost * remaining / quantity));
    let out = cost - &in_stock;
    (in_stock, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    /// Two receipts as in Odoo's landed cost tests (a refrigerator, 5 at
    /// 15, 10 kg and 1 m3 each; an oven, 10 at 10, 20 kg and 1.5 m3 each),
    /// with the four cost lines of those tests (equal 10, by quantity 150,
    /// by weight 250, by volume 20). The shares are recomputed here.
    fn receipts() -> Vec<Target> {
        vec![
            Target {
                quantity: d("5"),
                weight: d("50"),
                volume: d("5"),
                former_cost: d("75"),
            },
            Target {
                quantity: d("10"),
                weight: d("200"),
                volume: d("15"),
                former_cost: d("100"),
            },
        ]
    }

    #[test]
    fn the_four_split_methods() {
        let t = receipts();
        assert_eq!(
            split(&d("10"), SplitMethod::Equal, &t),
            [d("5.00"), d("5.00")]
        );
        assert_eq!(
            split(&d("150"), SplitMethod::ByQuantity, &t),
            [d("50.00"), d("100.00")]
        );
        assert_eq!(
            split(&d("250"), SplitMethod::ByWeight, &t),
            [d("50.00"), d("200.00")]
        );
        assert_eq!(
            split(&d("20"), SplitMethod::ByVolume, &t),
            [d("5.00"), d("15.00")]
        );
        assert_eq!(
            split(&d("35"), SplitMethod::ByCurrentCost, &t),
            [d("15.00"), d("20.00")]
        );
    }

    #[test]
    fn the_rounding_rest_goes_to_the_last_receipt() {
        let three = vec![receipts()[0].clone(); 3];
        assert_eq!(
            split(&d("10"), SplitMethod::Equal, &three),
            [d("3.33"), d("3.33"), d("3.34")]
        );
    }

    #[test]
    fn a_zero_basis_falls_back_to_equal() {
        let mut t = receipts();
        t[0].weight = d("0");
        t[1].weight = d("0");
        assert_eq!(
            split(&d("9"), SplitMethod::ByWeight, &t),
            [d("4.50"), d("4.50")]
        );
    }

    #[test]
    fn only_the_part_in_stock_goes_to_the_layer() {
        assert_eq!(
            in_stock_share(&d("50"), &d("5"), &d("2")),
            (d("20.00"), d("30.00"))
        );
        assert_eq!(
            in_stock_share(&d("50"), &d("5"), &d("5")),
            (d("50.00"), d("0.00"))
        );
    }
}
