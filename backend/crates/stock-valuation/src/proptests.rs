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

//! Property-based tests of the valuation engine (docs/security.md,
//! "Accounting integrity"): for any sequence of receipts, issues and value
//! layers, the stock value is what came in minus what went out (with the
//! corrections of negative stock), and under FIFO it equals the sum of
//! the open layers.

use bigdecimal::{BigDecimal, Zero};
use proptest::prelude::*;
use uuid::Uuid;

use crate::engine::{CostMethod, ProductState, unit};
use crate::landed::{SplitMethod, Target, split};

#[derive(Clone, Debug)]
enum Move {
    /// Quantity (3 decimals) and unit cost (4 decimals).
    In(i64, i64),
    /// Quantity (3 decimals).
    Out(i64),
    /// A value layer (price difference, landed cost) in cents on the last
    /// open layer.
    Value(i64),
}

fn moves(allow_negative: bool) -> impl Strategy<Value = Vec<Move>> {
    prop::collection::vec(
        prop_oneof![
            4 => (1i64..=1_000_000, 0i64..=5_000_000).prop_map(|(q, c)| Move::In(q, c)),
            3 => (1i64..=1_500_000).prop_map(Move::Out),
            1 => (-10_000i64..=10_000).prop_map(Move::Value),
        ],
        1..40,
    )
    .prop_map(move |list| {
        if allow_negative {
            return list;
        }
        // Without negative stock: an issue takes at most what is on hand.
        let mut on_hand = 0i64;
        list.into_iter()
            .filter_map(|m| match m {
                Move::In(q, c) => {
                    on_hand += q;
                    Some(Move::In(q, c))
                }
                Move::Out(q) if on_hand > 0 => {
                    let q = q.min(on_hand);
                    on_hand -= q;
                    Some(Move::Out(q))
                }
                Move::Out(_) => None,
                other => Some(other),
            })
            .collect()
    })
}

fn qty(n: i64) -> BigDecimal {
    BigDecimal::new(n.into(), 3)
}

/// Runs the moves; returns the state and what came in, went out and was
/// corrected, by value.
fn run(method: CostMethod, list: &[Move]) -> (ProductState, BigDecimal) {
    let mut state = ProductState::new(method, BigDecimal::new(1234.into(), 2));
    let mut booked = BigDecimal::zero();
    for m in list {
        match m {
            Move::In(q, c) => {
                let incoming =
                    state.incoming(Uuid::now_v7(), &qty(*q), &BigDecimal::new((*c).into(), 4));
                booked += &incoming.value;
                for v in &incoming.vacuum {
                    booked += &v.correction;
                }
            }
            Move::Out(q) => {
                let out = state.outgoing(Uuid::now_v7(), &qty(*q));
                booked -= &out.value;
            }
            Move::Value(cents) => {
                if let Some(layer) = state.open.last().map(|l| l.id) {
                    let amount = BigDecimal::new((*cents).into(), 2);
                    state.add_value(layer, &amount);
                    booked += &amount;
                }
            }
        }
    }
    (state, booked)
}

fn open_sum(state: &ProductState) -> (BigDecimal, BigDecimal) {
    state
        .open
        .iter()
        .fold((BigDecimal::zero(), BigDecimal::zero()), |(q, v), l| {
            (q + &l.remaining_qty, v + &l.remaining_value)
        })
}

/// `n` cases, unless `PROPTEST_CASES` asks for another number (a longer
/// run: `PROPTEST_CASES=20000 cargo test proptests`).
fn cases_or_env(n: u32) -> ProptestConfig {
    let mut config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = n;
    }
    config
}

proptest! {
    #![proptest_config(cases_or_env(512))]

    /// FIFO without negative stock: the open layers hold exactly the
    /// quantity and the value on hand, and the value on hand is the sum of
    /// the booked movements.
    #[test]
    fn fifo_layers_sum_to_the_stock_value(list in moves(false)) {
        let (state, booked) = run(CostMethod::Fifo, &list);
        let (open_qty, open_value) = open_sum(&state);
        prop_assert!(state.negatives.is_empty());
        prop_assert_eq!(&open_qty, &state.quantity);
        prop_assert_eq!(&open_value, &state.value);
        prop_assert_eq!(&state.value, &booked);
        for layer in &state.open {
            prop_assert!(layer.remaining_qty > BigDecimal::zero());
        }
    }

    /// FIFO and AVCO with negative stock: the value is still the sum of
    /// the booked movements and corrections, and the quantity is the open
    /// layers minus the negative ones.
    #[test]
    fn the_stock_value_is_the_booked_movements(
        list in moves(true),
        method in prop_oneof![Just(CostMethod::Fifo), Just(CostMethod::Average)]
    ) {
        let (state, booked) = run(method, &list);
        prop_assert_eq!(&state.value, &booked);
        let (open_qty, _) = open_sum(&state);
        let negative: BigDecimal = state.negatives.iter().map(|n| &n.remaining_qty).sum();
        prop_assert_eq!(&(open_qty + negative), &state.quantity);
        for n in &state.negatives {
            prop_assert!(n.remaining_qty < BigDecimal::zero());
        }
    }

    /// AVCO without negative stock: the open layers carry the value on
    /// hand (spread by quantity), and an issue of everything leaves zero.
    #[test]
    fn average_layers_carry_the_value_on_hand(list in moves(false)) {
        let (mut state, booked) = run(CostMethod::Average, &list);
        let (open_qty, open_value) = open_sum(&state);
        prop_assert_eq!(&open_qty, &state.quantity);
        if !state.open.is_empty() {
            prop_assert_eq!(&open_value, &state.value);
        }
        prop_assert_eq!(&state.value, &booked);
        if state.quantity > BigDecimal::zero() {
            let all = state.quantity.clone();
            state.outgoing(Uuid::now_v7(), &all);
            prop_assert!(state.quantity.is_zero());
            prop_assert!(state.value.is_zero());
        }
    }

    /// Zero quantity is zero value: whenever FIFO or AVCO stock is back at
    /// quantity 0 (also after negative stock), nothing is left of its
    /// value; and clearing what is left, in two receipts or issues of
    /// half, ends at 0 too (issue #9: split receipts left 0.01).
    #[test]
    fn zero_quantity_is_zero_value(
        list in moves(true),
        method in prop_oneof![Just(CostMethod::Fifo), Just(CostMethod::Average)],
        cost in 0i64..=5_000_000,
    ) {
        let mut state = ProductState::new(method, BigDecimal::new(1234.into(), 2));
        let cost = BigDecimal::new(cost.into(), 4);
        for m in &list {
            match m {
                Move::In(q, c) => {
                    state.incoming(Uuid::now_v7(), &qty(*q), &BigDecimal::new((*c).into(), 4));
                }
                Move::Out(q) => {
                    state.outgoing(Uuid::now_v7(), &qty(*q));
                }
                Move::Value(cents) => {
                    if let Some(layer) = state.open.last().map(|l| l.id) {
                        state.add_value(layer, &BigDecimal::new((*cents).into(), 2));
                    }
                }
            }
            if state.quantity.is_zero() {
                prop_assert!(state.value.is_zero(), "{:?}", state);
            }
        }
        let half = (&state.quantity / BigDecimal::from(2)).with_scale_round(3, bigdecimal::RoundingMode::Down);
        let rest = &state.quantity - &half;
        if state.quantity < BigDecimal::zero() {
            state.incoming(Uuid::now_v7(), &-half.clone(), &cost);
            state.incoming(Uuid::now_v7(), &-rest.clone(), &cost);
        } else if state.quantity > BigDecimal::zero() {
            if half > BigDecimal::zero() {
                state.outgoing(Uuid::now_v7(), &half);
            }
            state.outgoing(Uuid::now_v7(), &rest);
        }
        prop_assert!(state.quantity.is_zero());
        prop_assert!(state.negatives.is_empty());
        prop_assert!(state.value.is_zero(), "{:?}", state);
    }

    /// A landed cost split over receipts: the shares sum exactly to the
    /// cost, none has the other sign, and a receipt without weight gets
    /// nothing while another has weight.
    #[test]
    fn landed_cost_shares_keep_the_cost_and_its_sign(
        cents in -1_000_000i64..=1_000_000,
        weights in prop::collection::vec(prop_oneof![Just(0i64), 1i64..=100_000], 1..10),
        method in prop_oneof![
            Just(SplitMethod::Equal),
            Just(SplitMethod::ByQuantity),
            Just(SplitMethod::ByWeight),
            Just(SplitMethod::ByVolume),
            Just(SplitMethod::ByCurrentCost)
        ],
    ) {
        let amount = BigDecimal::new(cents.into(), 2);
        let targets: Vec<Target> = weights
            .iter()
            .map(|w| {
                let w = BigDecimal::new((*w).into(), 2);
                Target { quantity: w.clone(), weight: w.clone(), volume: w.clone(), former_cost: w }
            })
            .collect();
        let shares = split(&amount, method, &targets);
        prop_assert_eq!(shares.iter().sum::<BigDecimal>(), amount.clone());
        let any_weight = weights.iter().any(|w| *w > 0);
        for (share, w) in shares.iter().zip(&weights) {
            prop_assert!(share.fractional_digit_count() <= 2);
            prop_assert!(!(share > &BigDecimal::zero() && amount < BigDecimal::zero()));
            prop_assert!(!(share < &BigDecimal::zero() && amount > BigDecimal::zero()));
            if method != SplitMethod::Equal && any_weight && *w == 0 {
                prop_assert!(share.is_zero());
            }
        }
    }

    /// FIFO with returns (a delivery coming back, valued at the unit cost
    /// it went out at): quantity and value are conserved (what came in,
    /// minus what went out, plus what came back), the open layers hold
    /// exactly the quantity and value on hand, and no layer is left with a
    /// negative quantity or value. The engine (`ProductState`) is the real
    /// one; the unit cost of a return is a model of the SQL of
    /// `repository::return_cost` (value of the delivery's layer over its
    /// quantity), which is tested on the database by
    /// `db_tests::fifo_price_difference_return_negative_stock_and_the_report`.
    #[test]
    fn fifo_returns_conserve_quantity_and_value(
        steps in prop::collection::vec(
            prop_oneof![
                3 => (1i64..=1_000_000, 0i64..=5_000_000).prop_map(|(q, c)| (0u8, q, c)),
                3 => (1i64..=1_500_000).prop_map(|q| (1u8, q, 0)),
                2 => (1i64..=100).prop_map(|pct| (2u8, pct, 0)),
            ],
            1..40,
        )
    ) {
        let mut state = ProductState::new(CostMethod::Fifo, BigDecimal::new(1234.into(), 2));
        let (mut quantity, mut booked) = (BigDecimal::zero(), BigDecimal::zero());
        // The last delivery: its quantity not yet returned and its unit cost.
        let mut last_out: Option<(BigDecimal, BigDecimal)> = None;
        for (kind, a, b) in steps {
            match kind {
                0 => {
                    let q = qty(a);
                    let incoming = state.incoming(Uuid::now_v7(), &q, &BigDecimal::new(b.into(), 4));
                    quantity += &q;
                    booked += &incoming.value;
                }
                1 => {
                    let q = qty(a).min(state.quantity.clone());
                    if q <= BigDecimal::zero() {
                        continue;
                    }
                    let out = state.outgoing(Uuid::now_v7(), &q);
                    prop_assert!(out.missing.is_zero());
                    quantity -= &q;
                    booked -= &out.value;
                    last_out = Some((q.clone(), unit(&(&out.value / &q))));
                }
                _ => {
                    let Some((left, cost)) = last_out.as_mut() else { continue };
                    let q = (&*left * BigDecimal::from(a) / BigDecimal::from(100))
                        .with_scale_round(3, bigdecimal::RoundingMode::Down);
                    if q <= BigDecimal::zero() {
                        continue;
                    }
                    let incoming = state.incoming(Uuid::now_v7(), &q, cost);
                    *left -= &q;
                    quantity += &q;
                    booked += &incoming.value;
                }
            }
            let (open_qty, open_value) = open_sum(&state);
            prop_assert_eq!(&state.quantity, &quantity);
            prop_assert_eq!(&open_qty, &quantity);
            prop_assert_eq!(&open_value, &state.value);
            prop_assert_eq!(&state.value, &booked);
            prop_assert!(state.negatives.is_empty());
            for layer in &state.open {
                prop_assert!(layer.remaining_qty > BigDecimal::zero());
                prop_assert!(layer.remaining_value >= BigDecimal::zero());
            }
        }
    }

}
