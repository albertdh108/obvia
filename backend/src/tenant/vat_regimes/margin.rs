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

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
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
