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

//! The margin scheme for second-hand goods (Belgium: art. 58 §4 WBTW, KB
//! nr. 53). The invoice shows no VAT; the reseller owes VAT on the margin,
//! the difference between the sale price and the purchase price, the VAT
//! being part of that margin ("de maatstaf van heffing is de winstmarge
//! verminderd met het bedrag van de btw op de winstmarge zelf", FPS Finance,
//! "Regeling van belastingheffing over de marge"). The margin is worked out
//! per supply (per invoice line); a negative margin gives no VAT and is not
//! set off against other supplies.
//! Pure functions; no database.

use crate::tenant::sales::calc::cents;
use bigdecimal::{BigDecimal, Zero};

/// The VAT on the margin of one supply and the margin without it.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginVat {
    /// The taxable amount: the margin minus the VAT on it.
    pub base: BigDecimal,
    pub vat: BigDecimal,
}

/// The VAT at `rate` (percent) included in the margin `sale - cost`,
/// rounded to cents; nothing when there is no margin.
pub fn margin_vat(rate: &BigDecimal, sale: &BigDecimal, cost: &BigDecimal) -> MarginVat {
    let margin = sale - cost;
    if margin <= BigDecimal::zero() {
        return MarginVat {
            base: BigDecimal::zero().with_scale(2),
            vat: BigDecimal::zero().with_scale(2),
        };
    }
    let margin = cents(&margin);
    let vat = cents(&(&margin * rate / (BigDecimal::from(100) + rate)));
    MarginVat {
        base: (&margin - &vat).with_scale(2),
        vat,
    }
}

/// What a final margin-scheme line put in the books and the return: the
/// margin without VAT, the VAT on it and the purchase price (grid 00). On a
/// credit note: what it takes back.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginPosted {
    pub base: BigDecimal,
    pub vat: BigDecimal,
    pub purchase: BigDecimal,
}

/// The sale (price `sale`, purchase price `cost`, posted as `posted`) as
/// it stands after credit notes for `credited` in all.
fn remaining(
    rate: &BigDecimal,
    sale: &BigDecimal,
    cost: &BigDecimal,
    posted: &MarginPosted,
    credited: &BigDecimal,
) -> MarginPosted {
    let zero = BigDecimal::zero();
    if credited <= &zero {
        return posted.clone();
    }
    let credited = credited.min(sale).clone();
    let left = margin_vat(rate, &(sale - &credited), cost);
    let purchase = if sale.is_zero() {
        zero.clone()
    } else {
        &posted.purchase - cents(&(&posted.purchase * &credited / sale))
    };
    MarginPosted {
        base: left.base.min(posted.base.clone()),
        vat: left.vat.min(posted.vat.clone()),
        purchase: purchase.max(zero),
    }
}

/// What a credit note of `amount` takes back of a margin sale, after
/// earlier credit notes of `before`. A price reduction lowers the margin
/// by its amount: 100 off a sale of 1 500 bought at 1 000 takes back
/// 100 × 21/121 = 17.36; crediting the whole sale takes back exactly the
/// VAT posted, never more. Grid 00 is reduced in proportion to the price
/// credited.
pub fn margin_credit(
    rate: &BigDecimal,
    sale: &BigDecimal,
    cost: &BigDecimal,
    posted: &MarginPosted,
    before: &BigDecimal,
    amount: &BigDecimal,
) -> MarginPosted {
    let was = remaining(rate, sale, cost, posted, before);
    let now = remaining(rate, sale, cost, posted, &(before + amount));
    let zero = BigDecimal::zero();
    MarginPosted {
        base: (&was.base - &now.base).max(zero.clone()).with_scale(2),
        vat: (&was.vat - &now.vat).max(zero.clone()).with_scale(2),
        purchase: (&was.purchase - &now.purchase).max(zero).with_scale(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn posted(base: &str, vat: &str, purchase: &str) -> MarginPosted {
        MarginPosted {
            base: d(base),
            vat: d(vat),
            purchase: d(purchase),
        }
    }

    /// Art. 58 §4 WBTW with a price reduction (art. 77 §1 WBTW): the margin
    /// falls by the amount credited; 100 × 21/121 = 17.36.
    #[test]
    fn test_margin_credit_art_77_price_reduction() {
        let sale = posted("413.22", "86.78", "1000.00");
        let r = d("21");
        assert_eq!(
            margin_credit(
                &r,
                &d("1500.00"),
                &d("1000.00"),
                &sale,
                &d("0"),
                &d("100.00")
            ),
            posted("82.64", "17.36", "66.67")
        );
        // A second reduction of 100 after the first.
        assert_eq!(
            margin_credit(
                &r,
                &d("1500.00"),
                &d("1000.00"),
                &sale,
                &d("100.00"),
                &d("100.00")
            ),
            posted("82.65", "17.35", "66.66")
        );
    }

    /// Crediting the whole sale takes back exactly what was posted, also in
    /// steps, and never more.
    #[test]
    fn test_margin_credit_full_takes_back_what_was_posted() {
        let sale = posted("413.22", "86.78", "1000.00");
        let r = d("21");
        let (n, c) = (d("1500.00"), d("1000.00"));
        assert_eq!(margin_credit(&r, &n, &c, &sale, &d("0"), &n), sale);
        // 600 (the margin is gone after 500) and then the rest.
        let first = margin_credit(&r, &n, &c, &sale, &d("0"), &d("600.00"));
        assert_eq!(
            (first.vat.clone(), first.base.clone()),
            (d("86.78"), d("413.22"))
        );
        let rest = margin_credit(&r, &n, &c, &sale, &d("600.00"), &d("900.00"));
        assert_eq!(rest.vat, d("0.00"));
        assert_eq!(&first.purchase + &rest.purchase, d("1000.00"));
        // More than the sale: nothing more.
        assert_eq!(
            margin_credit(&r, &n, &c, &sale, &n, &d("10.00")),
            posted("0.00", "0.00", "0.00")
        );
    }

    /// Art. 58 §4 WBTW: VAT 21/121 of the margin, the base is the margin
    /// without that VAT.
    #[test]
    fn test_margin_scheme_art_58_4_vat_is_part_of_the_margin() {
        // Sold for 1 500, bought for 1 000: margin 500, VAT 86.78, base 413.22.
        assert_eq!(
            margin_vat(&d("21"), &d("1500.00"), &d("1000.00")),
            MarginVat {
                base: d("413.22"),
                vat: d("86.78")
            }
        );
    }

    /// Art. 58 §4 WBTW: no margin, no VAT (per supply, no set-off).
    #[test]
    fn test_margin_scheme_art_58_4_no_vat_without_margin() {
        for cost in ["1000.00", "1200.00"] {
            let m = margin_vat(&d("21"), &d("1000.00"), &d(cost));
            assert_eq!((m.base, m.vat), (d("0.00"), d("0.00")));
        }
    }

    #[test]
    fn test_margin_scheme_rounding_and_other_rate() {
        let m = margin_vat(&d("21"), &d("10.00"), &d("0.01"));
        assert_eq!((m.base, m.vat), (d("8.26"), d("1.73")));
        let m = margin_vat(&d("6"), &d("106.00"), &d("0.00"));
        assert_eq!((m.base, m.vat), (d("100.00"), d("6.00")));
    }
}
