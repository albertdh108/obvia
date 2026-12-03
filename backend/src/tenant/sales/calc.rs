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

//! Calculation of sales documents (quotes, invoices, credit notes). The
//! server is the only place that calculates; see docs/invoicing.md.

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

pub const DECIMAL_ERROR: &str = "Hibás számformátum!";
pub const TOO_MANY_DECIMALS: &str = "Túl sok tizedesjegy";
pub const TOO_LARGE: &str = "Az érték túl nagy";
pub const PERCENT_TOO_LARGE: &str = "A kedvezmény legfeljebb 100% lehet";
pub const DISCOUNT_TOO_LARGE: &str = "A kedvezmény nem lehet nagyobb a sor összegénél";
pub const QUANTITY_ZERO: &str = "A mennyiségnek nagyobbnak kell lennie nullánál";

/// Reads a non-negative decimal written with digits, an optional comma or
/// dot, at most `max_integer` digits before and `max_decimals` after it. The
/// text is checked before parsing, so exponents ("1e999") never reach
/// BigDecimal. An empty text is `None`.
pub fn parse_decimal(
    text: &str,
    max_integer: usize,
    max_decimals: usize,
) -> Result<Option<BigDecimal>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (integer, decimals) = match text.split_once(['.', ',']) {
        Some((integer, decimals)) => (integer, Some(decimals)),
        None => (text, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits(integer) || decimals.is_some_and(|d| !digits(d)) {
        return Err(DECIMAL_ERROR);
    }
    if integer.len() > max_integer {
        return Err(TOO_LARGE);
    }
    if decimals.is_some_and(|d| d.len() > max_decimals) {
        return Err(TOO_MANY_DECIMALS);
    }
    BigDecimal::from_str(&text.replace(',', "."))
        .map(Some)
        .map_err(|_| DECIMAL_ERROR)
}

/// Rounds to cents, half away from zero.
pub fn cents(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discount {
    None,
    Percent,
    Amount,
}

impl Discount {
    pub fn parse(text: &str) -> Option<Discount> {
        match text {
            "" | "none" => Some(Discount::None),
            "percent" => Some(Discount::Percent),
            "amount" => Some(Discount::Amount),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Discount::None => "none",
            Discount::Percent => "percent",
            Discount::Amount => "amount",
        }
    }
}

/// The net amount (excl. VAT) of a line: quantity × unit price minus the
/// discount, rounded to cents. Fails when the discount is too large.
pub fn line_net(
    quantity: &BigDecimal,
    unit_price: &BigDecimal,
    discount: Discount,
    discount_value: &BigDecimal,
) -> Result<BigDecimal, &'static str> {
    let gross = quantity * unit_price;
    let reduction = match discount {
        Discount::None => BigDecimal::zero(),
        Discount::Percent => {
            let hundred = BigDecimal::from(100);
            if discount_value > &hundred {
                return Err(PERCENT_TOO_LARGE);
            }
            &gross * discount_value / hundred
        }
        Discount::Amount => discount_value.clone(),
    };
    let net = cents(&(gross - reduction));
    if net < BigDecimal::zero() {
        return Err(DISCOUNT_TOO_LARGE);
    }
    Ok(net)
}

/// A line as far as VAT is concerned: its tax, rate (None when no rate
/// applies) and net amount.
#[derive(Clone, Debug)]
pub struct VatInput {
    pub tax_id: Uuid,
    pub rate: Option<BigDecimal>,
    pub net: BigDecimal,
}

/// VAT of one tax rate: the base is the sum of the nets with that tax, the
/// VAT is calculated once on that base and rounded to cents.
#[derive(Clone, Debug, PartialEq)]
pub struct VatLine {
    pub tax_id: Uuid,
    pub rate: Option<BigDecimal>,
    pub base: BigDecimal,
    pub vat: BigDecimal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Totals {
    pub total_net: BigDecimal,
    pub total_vat: BigDecimal,
    pub total: BigDecimal,
    pub breakdown: Vec<VatLine>,
}

/// Totals of a document, VAT per tax in the order the taxes first appear.
pub fn totals(lines: &[VatInput]) -> Totals {
    let mut order: Vec<Uuid> = Vec::new();
    let mut bases: BTreeMap<Uuid, (Option<BigDecimal>, BigDecimal)> = BTreeMap::new();
    for line in lines {
        let entry = bases.entry(line.tax_id).or_insert_with(|| {
            order.push(line.tax_id);
            (line.rate.clone(), BigDecimal::zero())
        });
        entry.1 += &line.net;
    }
    let breakdown: Vec<VatLine> = order
        .into_iter()
        .map(|tax_id| {
            let (rate, base) = bases.remove(&tax_id).unwrap_or_default();
            let vat = match &rate {
                Some(rate) => cents(&(&base * rate / BigDecimal::from(100))),
                None => BigDecimal::zero().with_scale(2),
            };
            VatLine {
                tax_id,
                rate,
                base: base.with_scale(2),
                vat,
            }
        })
        .collect();
    let total_net = breakdown
        .iter()
        .fold(BigDecimal::zero(), |sum, l| sum + &l.base)
        .with_scale(2);
    let total_vat = breakdown
        .iter()
        .fold(BigDecimal::zero(), |sum, l| sum + &l.vat)
        .with_scale(2);
    let total = (&total_net + &total_vat).with_scale(2);
    Totals {
        total_net,
        total_vat,
        total,
        breakdown,
    }
}

/// A price including VAT, for showing to private customers only.
pub fn incl_vat(amount: &BigDecimal, rate: Option<&BigDecimal>) -> BigDecimal {
    incl_vat_at(amount, rate, 2)
}

/// `amount` including VAT, rounded half away from zero to `decimals`
/// (4 for a unit price, 2 for amounts).
pub fn incl_vat_at(amount: &BigDecimal, rate: Option<&BigDecimal>, decimals: i64) -> BigDecimal {
    let value = match rate {
        Some(rate) => amount * (BigDecimal::from(100) + rate) / BigDecimal::from(100),
        None => amount.clone(),
    };
    value.with_scale_round(decimals, RoundingMode::HalfUp)
}

/// An amount must stay below this to fit `numeric(15, 2)` (13 digits
/// before the decimal point).
pub fn fits_amount(value: &BigDecimal) -> bool {
    value.abs() < 10_000_000_000_000_i64
}

/// Whether credit notes together credit more than their invoice: per VAT
/// rate, the sum of their bases or of their VAT is larger than the
/// invoice's.
pub fn credits_exceed(invoice: &Totals, credits: &[Totals]) -> bool {
    let key = |rate: &Option<BigDecimal>| rate.as_ref().map(|r| r.normalized().to_string());
    let mut sums: BTreeMap<Option<String>, (BigDecimal, BigDecimal)> = BTreeMap::new();
    for line in &invoice.breakdown {
        let entry = sums.entry(key(&line.rate)).or_default();
        entry.0 += &line.base;
        entry.1 += &line.vat;
    }
    let mut credited: BTreeMap<Option<String>, (BigDecimal, BigDecimal)> = BTreeMap::new();
    for line in credits.iter().flat_map(|c| &c.breakdown) {
        let entry = credited.entry(key(&line.rate)).or_default();
        entry.0 += &line.base;
        entry.1 += &line.vat;
    }
    credited
        .iter()
        .any(|(rate, (base, vat))| match sums.get(rate) {
            Some((max_base, max_vat)) => base > max_base || vat > max_vat,
            None => !base.is_zero() || !vat.is_zero(),
        })
}

/// Belgian structured reference ("OGM") for a document number: ten digits
/// (the year and the number on six digits) and two check digits (the ten
/// digits modulo 97, 97 when that is 0), written +++123/4567/89012+++.
pub fn structured_reference(year: i32, number: i32) -> String {
    let base = i64::from(year) * 1_000_000 + i64::from(number % 1_000_000);
    let check = match base % 97 {
        0 => 97,
        rest => rest,
    };
    let digits = format!("{:010}{:02}", base % 10_000_000_000, check);
    format!(
        "+++{}/{}/{}+++",
        &digits[0..3],
        &digits[3..7],
        &digits[7..12]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(value: &str) -> BigDecimal {
        BigDecimal::from_str(value).unwrap()
    }

    #[test]
    fn test_parse_decimal() {
        assert_eq!(parse_decimal("12,5", 11, 4), Ok(Some(d("12.5"))));
        assert_eq!(parse_decimal(" ", 11, 4), Ok(None));
        assert_eq!(parse_decimal("1e9999999999", 11, 4), Err(DECIMAL_ERROR));
        assert_eq!(parse_decimal("-1", 11, 4), Err(DECIMAL_ERROR));
        assert_eq!(parse_decimal("1.12345", 11, 4), Err(TOO_MANY_DECIMALS));
        assert_eq!(parse_decimal("123456789012", 11, 4), Err(TOO_LARGE));
    }

    #[test]
    fn test_line_net_with_discounts() {
        assert_eq!(
            line_net(&d("3"), &d("10"), Discount::None, &d("0")),
            Ok(d("30.00"))
        );
        assert_eq!(
            line_net(&d("3"), &d("10"), Discount::Percent, &d("10")),
            Ok(d("27.00"))
        );
        assert_eq!(
            line_net(&d("3"), &d("10"), Discount::Amount, &d("5")),
            Ok(d("25.00"))
        );
        assert_eq!(
            line_net(&d("1"), &d("10"), Discount::Amount, &d("10.01")),
            Err(DISCOUNT_TOO_LARGE)
        );
        assert_eq!(
            line_net(&d("1"), &d("10"), Discount::Percent, &d("100.5")),
            Err(PERCENT_TOO_LARGE)
        );
    }

    #[test]
    fn test_line_net_rounds_half_away_from_zero() {
        // 3 × 0.3350 = 1.005 -> 1.01
        assert_eq!(
            line_net(&d("3"), &d("0.335"), Discount::None, &d("0")),
            Ok(d("1.01"))
        );
        // 33.333 % of 10 = 3.3333 -> 6.6667 -> 6.67
        assert_eq!(
            line_net(&d("1"), &d("10"), Discount::Percent, &d("33.333")),
            Ok(d("6.67"))
        );
    }

    #[test]
    fn test_vat_per_rate_on_the_sum_of_the_nets() {
        let (a, b, c) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let lines = vec![
            VatInput {
                tax_id: a,
                rate: Some(d("21")),
                net: d("0.10"),
            },
            VatInput {
                tax_id: a,
                rate: Some(d("21")),
                net: d("0.10"),
            },
            VatInput {
                tax_id: b,
                rate: Some(d("6")),
                net: d("10.00"),
            },
            VatInput {
                tax_id: c,
                rate: None,
                net: d("5.00"),
            },
        ];
        let totals = totals(&lines);
        // 21 % of 0.20 = 0.042 -> 0.04 (per line it would be 0.02 + 0.02)
        assert_eq!(totals.breakdown[0].base, d("0.20"));
        assert_eq!(totals.breakdown[0].vat, d("0.04"));
        assert_eq!(totals.breakdown[1].vat, d("0.60"));
        assert_eq!(totals.breakdown[2].vat, d("0.00"));
        assert_eq!(totals.total_net, d("15.20"));
        assert_eq!(totals.total_vat, d("0.64"));
        assert_eq!(totals.total, d("15.84"));
    }

    #[test]
    fn test_price_incl_vat_for_display() {
        assert_eq!(incl_vat(&d("100"), Some(&d("21"))), d("121.00"));
        assert_eq!(incl_vat(&d("9.99"), Some(&d("6"))), d("10.59"));
        assert_eq!(incl_vat(&d("100"), None), d("100.00"));
        // Unit prices keep four decimals, as the screen shows them.
        assert_eq!(incl_vat_at(&d("33.3333"), Some(&d("21")), 4), d("40.3333"));
        assert_eq!(incl_vat_at(&d("0.0125"), Some(&d("6")), 4), d("0.0133"));
    }

    #[test]
    fn test_fits_amount() {
        assert!(fits_amount(&d("9999999999999.99")));
        assert!(!fits_amount(&d("10000000000000")));
    }

    #[test]
    fn test_credits_may_not_exceed_the_invoice_per_rate() {
        let (t21, t6, t0) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let doc = |lines: &[(Uuid, Option<&str>, &str)]| {
            totals(
                &lines
                    .iter()
                    .map(|(tax_id, rate, net)| VatInput {
                        tax_id: *tax_id,
                        rate: rate.map(d),
                        net: d(net),
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let invoice = doc(&[
            (t21, Some("21"), "100"),
            (t6, Some("6"), "50"),
            (t0, None, "20"),
        ]);
        // Everything once, in two credit notes: fine.
        let first = doc(&[(t21, Some("21"), "60"), (t0, None, "20")]);
        let second = doc(&[(t21, Some("21"), "40"), (t6, Some("6"), "50")]);
        assert!(!credits_exceed(&invoice, &[first.clone(), second]));
        // More of the 21% rate than invoiced, even though the total is lower.
        let too_much = doc(&[(t21, Some("21"), "40.01")]);
        assert!(credits_exceed(&invoice, &[first.clone(), too_much]));
        // A rate the invoice does not have.
        let other_rate = doc(&[(Uuid::now_v7(), Some("12"), "1")]);
        assert!(credits_exceed(&invoice, &[other_rate]));
        // Crediting 0.10 at 21% in two halves: 0.01 + 0.01 VAT, as invoiced.
        let small = doc(&[(t21, Some("21"), "0.10")]);
        let half = doc(&[(t21, Some("21"), "0.05")]);
        assert!(!credits_exceed(&small, &[half.clone(), half]));
    }

    #[test]
    fn test_structured_reference_check_digits() {
        // 2027000001 mod 97 = 2027000001 - 97 × 20896907 = 22
        assert_eq!(structured_reference(2027, 1), "+++202/7000/00122+++");
        let reference = structured_reference(2027, 12345);
        let digits: String = reference.chars().filter(char::is_ascii_digit).collect();
        let base: i64 = digits[..10].parse().unwrap();
        let check: i64 = digits[10..].parse().unwrap();
        assert_eq!(if base % 97 == 0 { 97 } else { base % 97 }, check);
    }
}
