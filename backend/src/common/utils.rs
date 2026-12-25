/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use bigdecimal::BigDecimal;
use rand::rngs::{StdRng, SysRng};
use rand::{RngExt, SeedableRng};

pub fn generate_string_csprng(length: usize) -> Result<String, &'static str> {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

    let mut rng = StdRng::try_from_rng(&mut SysRng).map_err(|_| "could not construct rng")?;

    Ok((0..length)
        .map(|_| {
            let idx = rng.random_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect())
}

pub fn thousand_separated_number_i64(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);

    for (i, ch) in s.chars().rev().enumerate() {
        if i != 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }

    let mut out: String = out.chars().rev().collect();

    if n < 0 {
        out.insert(0, '-');
    }

    out
}

pub fn thousand_separated_number_bigdecimal(x: &BigDecimal, decimals: usize) -> String {
    let rounded = x.round(decimals as i64);
    let formatted = rounded.to_string();

    let (sign, rest) = if let Some(stripped) = formatted.strip_prefix('-') {
        ("-", stripped)
    } else {
        ("", formatted.as_str())
    };

    let (int_part, frac_part) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };

    let mut grouped_rev = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (i, ch) in int_part.chars().rev().enumerate() {
        if i != 0 && i % 3 == 0 {
            grouped_rev.push(' ');
        }
        grouped_rev.push(ch);
    }

    let int_with_spaces: String = grouped_rev.chars().rev().collect();

    match frac_part {
        Some(f) if decimals > 0 => {
            let padded = format!("{f:0<width$}", width = decimals);
            format!("{sign}{int_with_spaces}.{padded}")
        }
        Some(_) => format!("{sign}{int_with_spaces}"),
        None if decimals > 0 => {
            format!("{sign}{int_with_spaces}.{}", "0".repeat(decimals))
        }
        None => format!("{sign}{int_with_spaces}"),
    }
}

pub fn thousand_separated_number_f64(x: f64, decimals: usize) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }

    if x.is_infinite() {
        return if x.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }

    let sign = if x.is_sign_negative() { "-" } else { "" };
    let abs = x.abs();
    let formatted = format!("{:.*}", decimals, abs);

    // If Rust ever emits scientific notation here, leave it untouched except for sign.
    if formatted.contains('e') || formatted.contains('E') {
        return format!("{sign}{formatted}");
    }

    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (formatted.as_str(), None),
    };

    let mut grouped_rev = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (i, ch) in int_part.chars().rev().enumerate() {
        if i != 0 && i % 3 == 0 {
            grouped_rev.push(' ');
        }
        grouped_rev.push(ch);
    }

    let int_with_spaces: String = grouped_rev.chars().rev().collect();

    match frac_part {
        Some(f) => format!("{sign}{int_with_spaces}.{f}"),
        None => format!("{sign}{int_with_spaces}"),
    }
}

/// A document number as shown: at least five digits, never cut. 1 is
/// 00001, 100000 stays 100000. The SQL queries use the same rule:
/// `lpad(n::TEXT, greatest(5, length(n::TEXT)), '0')` (plain `lpad(n, 5)`
/// would cut 100000 to 10000).
pub fn document_number(number: i64) -> String {
    format!("{number:05}")
}

/// Splits `total` (rounded to the cent first) over `weights` in whole
/// cents, by the largest remainder: each share is rounded towards zero,
/// and the cents still missing go one each to the shares with the largest
/// rest (the first one on a tie). The shares sum exactly to the total. With
/// weights of zero or more, no share has the other sign than the total and
/// a weight of zero gets nothing (unless all weights are zero: then the
/// split is equal). The usual "round each, the last one takes the rest"
/// can give the last share the other sign (issue #9: 0.02 over four is
/// 0.01, 0.01, 0.01, -0.01; here 0.01, 0.01, 0, 0).
pub fn allocate_cents(total: &BigDecimal, weights: &[BigDecimal]) -> Vec<BigDecimal> {
    use bigdecimal::num_bigint::BigInt;
    use bigdecimal::{RoundingMode, Signed, Zero};
    if weights.is_empty() {
        return Vec::new();
    }
    let cents = (total * BigDecimal::from(100)).with_scale_round(0, RoundingMode::HalfUp);
    let negative = cents.is_negative();
    let cents = cents.abs();
    let sum: BigDecimal = weights.iter().sum();
    let equal = vec![BigDecimal::from(1); weights.len()];
    let (weights, sum) = if sum.is_zero() {
        (&equal[..], BigDecimal::from(weights.len() as i64))
    } else {
        (weights, sum)
    };
    // Exact shares in cents, rounded down, and their rests (in [0, 1)).
    let mut shares: Vec<(BigInt, BigDecimal)> = weights
        .iter()
        .map(|w| {
            let exact = &cents * w / &sum;
            let down = exact.with_scale_round(0, RoundingMode::Floor);
            let rest = &exact - &down;
            (down.into_bigint_and_exponent().0, rest)
        })
        .collect();
    let given: BigInt = shares.iter().map(|(c, _)| c).sum();
    let (missing, _) = cents.into_bigint_and_exponent();
    let mut missing = missing - given;
    let mut order: Vec<usize> = (0..shares.len()).collect();
    // Largest rest first; a stable sort keeps the first one first on a tie.
    order.sort_by(|a, b| shares[*b].1.cmp(&shares[*a].1));
    let one = BigInt::from(1);
    let mut i = 0;
    while missing > BigInt::zero() {
        shares[order[i % order.len()]].0 += &one;
        missing -= &one;
        i += 1;
    }
    shares
        .into_iter()
        .map(|(c, _)| {
            let c = if negative { -c } else { c };
            BigDecimal::new(c, 2)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    // ---------- i64 tests ----------

    #[test]
    fn i64_zero() {
        assert_eq!(thousand_separated_number_i64(0), "0");
    }

    #[test]
    fn i64_small_positive_values() {
        assert_eq!(thousand_separated_number_i64(7), "7");
        assert_eq!(thousand_separated_number_i64(42), "42");
        assert_eq!(thousand_separated_number_i64(999), "999");
    }

    #[test]
    fn i64_grouping_boundaries() {
        assert_eq!(thousand_separated_number_i64(1_000), "1 000");
        assert_eq!(thousand_separated_number_i64(1_001), "1 001");
        assert_eq!(thousand_separated_number_i64(12_345), "12 345");
        assert_eq!(thousand_separated_number_i64(123_456), "123 456");
        assert_eq!(thousand_separated_number_i64(1_234_567), "1 234 567");
    }

    #[test]
    fn i64_large_positive_values() {
        assert_eq!(
            thousand_separated_number_i64(9_223_372_036_854_775_807),
            "9 223 372 036 854 775 807"
        );
        assert_eq!(
            thousand_separated_number_i64(1_000_000_000_000_000_000),
            "1 000 000 000 000 000 000"
        );
    }

    #[test]
    fn i64_small_negative_values() {
        assert_eq!(thousand_separated_number_i64(-7), "-7");
        assert_eq!(thousand_separated_number_i64(-42), "-42");
        assert_eq!(thousand_separated_number_i64(-999), "-999");
    }

    #[test]
    fn i64_negative_grouping_boundaries() {
        assert_eq!(thousand_separated_number_i64(-1_000), "-1 000");
        assert_eq!(thousand_separated_number_i64(-1_001), "-1 001");
        assert_eq!(thousand_separated_number_i64(-12_345), "-12 345");
        assert_eq!(thousand_separated_number_i64(-123_456), "-123 456");
        assert_eq!(thousand_separated_number_i64(-1_234_567), "-1 234 567");
    }

    #[test]
    fn i64_large_negative_values() {
        assert_eq!(
            thousand_separated_number_i64(-9_223_372_036_854_775_807),
            "-9 223 372 036 854 775 807"
        );
        assert_eq!(
            thousand_separated_number_i64(-1_000_000_000_000_000_000),
            "-1 000 000 000 000 000 000"
        );
    }

    #[test]
    fn i64_boundary_transitions() {
        assert_eq!(thousand_separated_number_i64(999), "999");
        assert_eq!(thousand_separated_number_i64(1_000), "1 000");
        assert_eq!(thousand_separated_number_i64(999_999), "999 999");
        assert_eq!(thousand_separated_number_i64(1_000_000), "1 000 000");

        assert_eq!(thousand_separated_number_i64(-999), "-999");
        assert_eq!(thousand_separated_number_i64(-1_000), "-1 000");
        assert_eq!(thousand_separated_number_i64(-999_999), "-999 999");
        assert_eq!(thousand_separated_number_i64(-1_000_000), "-1 000 000");
    }

    // ---------- f64 tests ----------
    //
    // These tests intentionally avoid:
    // - tie-to-even / halfway cases like x.5
    // - values like x.995 that are sensitive to binary FP representation
    // - integers larger than 2^53 - 1, which are not exactly representable in f64

    #[test]
    fn f64_zero_formatting() {
        assert_eq!(thousand_separated_number_f64(0.0, 0), "0");
        assert_eq!(thousand_separated_number_f64(0.0, 2), "0.00");
        assert_eq!(thousand_separated_number_f64(0.0, 5), "0.00000");
    }

    #[test]
    fn f64_negative_zero_keeps_sign() {
        assert_eq!(thousand_separated_number_f64(-0.0, 0), "-0");
        assert_eq!(thousand_separated_number_f64(-0.0, 2), "-0.00");
    }

    #[test]
    fn f64_positive_without_grouping() {
        assert_eq!(thousand_separated_number_f64(12.25, 2), "12.25");
        assert_eq!(thousand_separated_number_f64(999.12, 2), "999.12");
    }

    #[test]
    fn f64_positive_with_grouping() {
        assert_eq!(thousand_separated_number_f64(1_234.25, 2), "1 234.25");
        assert_eq!(thousand_separated_number_f64(12_345.125, 3), "12 345.125");
        assert_eq!(
            thousand_separated_number_f64(1_234_567.875, 3),
            "1 234 567.875"
        );
    }

    #[test]
    fn f64_negative_with_grouping() {
        assert_eq!(thousand_separated_number_f64(-1_234.25, 2), "-1 234.25");
        assert_eq!(thousand_separated_number_f64(-12_345.125, 3), "-12 345.125");
        assert_eq!(
            thousand_separated_number_f64(-1_234_567.875, 3),
            "-1 234 567.875"
        );
    }

    #[test]
    fn f64_fractional_padding() {
        assert_eq!(thousand_separated_number_f64(1_234.25, 4), "1 234.2500");
        assert_eq!(thousand_separated_number_f64(-1_234.25, 4), "-1 234.2500");
    }

    #[test]
    fn f64_rounding_down_is_stable() {
        assert_eq!(thousand_separated_number_f64(1_234.24, 1), "1 234.2");
        assert_eq!(thousand_separated_number_f64(1_234.249, 2), "1 234.25");
        assert_eq!(thousand_separated_number_f64(98765.4321, 3), "98 765.432");
    }

    #[test]
    fn f64_rounding_up_is_stable() {
        assert_eq!(thousand_separated_number_f64(1_234.26, 1), "1 234.3");
        assert_eq!(thousand_separated_number_f64(1_234.251, 2), "1 234.25");
        assert_eq!(thousand_separated_number_f64(98765.4329, 3), "98 765.433");
    }

    #[test]
    fn f64_rounding_can_change_integer_part() {
        assert_eq!(thousand_separated_number_f64(999.999, 2), "1 000.00");
        assert_eq!(thousand_separated_number_f64(9_999.999, 2), "10 000.00");
    }

    #[test]
    fn f64_rounding_can_change_grouped_integer_part() {
        assert_eq!(
            thousand_separated_number_f64(999_999.999, 2),
            "1 000 000.00"
        );
        assert_eq!(
            thousand_separated_number_f64(-999_999.999, 2),
            "-1 000 000.00"
        );
    }

    #[test]
    fn f64_integer_values() {
        assert_eq!(thousand_separated_number_f64(1_234_567.0, 0), "1 234 567");
        assert_eq!(
            thousand_separated_number_f64(1_234_567.0, 3),
            "1 234 567.000"
        );
        assert_eq!(
            thousand_separated_number_f64(-1_234_567.0, 3),
            "-1 234 567.000"
        );
    }

    #[test]
    fn f64_large_exact_integer_values_within_safe_range() {
        assert_eq!(
            thousand_separated_number_f64(9_007_199_254_740_991.0, 0),
            "9 007 199 254 740 991"
        );
        assert_eq!(
            thousand_separated_number_f64(-9_007_199_254_740_991.0, 0),
            "-9 007 199 254 740 991"
        );
    }

    #[test]
    fn f64_nan_formats_as_nan() {
        assert_eq!(thousand_separated_number_f64(f64::NAN, 2), "NaN");
    }

    #[test]
    fn f64_positive_infinity_formats_as_inf() {
        assert_eq!(thousand_separated_number_f64(f64::INFINITY, 2), "inf");
    }

    #[test]
    fn f64_negative_infinity_formats_as_negative_inf() {
        assert_eq!(thousand_separated_number_f64(f64::NEG_INFINITY, 2), "-inf");
    }

    // ---------- BigDecimal tests ----------

    fn bd(s: &str) -> BigDecimal {
        BigDecimal::from_str(s).unwrap()
    }

    #[test]
    fn bigdecimal_zero_formatting() {
        assert_eq!(thousand_separated_number_bigdecimal(&bd("0"), 0), "0");
        assert_eq!(thousand_separated_number_bigdecimal(&bd("0"), 2), "0.00");
        assert_eq!(thousand_separated_number_bigdecimal(&bd("0"), 5), "0.00000");
    }

    #[test]
    fn bigdecimal_negative_zero_formats_as_zero() {
        assert_eq!(thousand_separated_number_bigdecimal(&bd("0"), 0), "0");
        assert_eq!(thousand_separated_number_bigdecimal(&bd("0"), 2), "0.00");
    }

    #[test]
    fn bigdecimal_positive_without_grouping() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("12.25"), 2),
            "12.25"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("999.12"), 2),
            "999.12"
        );
    }

    #[test]
    fn bigdecimal_positive_with_grouping() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.25"), 2),
            "1 234.25"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("12345.125"), 3),
            "12 345.125"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234567.875"), 3),
            "1 234 567.875"
        );
    }

    #[test]
    fn bigdecimal_negative_with_grouping() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-1234.25"), 2),
            "-1 234.25"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-12345.125"), 3),
            "-12 345.125"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-1234567.875"), 3),
            "-1 234 567.875"
        );
    }

    #[test]
    fn bigdecimal_fractional_padding() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.25"), 4),
            "1 234.2500"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-1234.25"), 4),
            "-1 234.2500"
        );
    }

    #[test]
    fn bigdecimal_rounding_down() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.24"), 1),
            "1 234.2"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.249"), 2),
            "1 234.25"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("98765.4321"), 3),
            "98 765.432"
        );
    }

    #[test]
    fn bigdecimal_rounding_up() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.26"), 1),
            "1 234.3"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.251"), 2),
            "1 234.25"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("98765.4329"), 3),
            "98 765.433"
        );
    }

    #[test]
    fn bigdecimal_rounding_can_change_integer_part() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("999.999"), 2),
            "1 000.00"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("9999.999"), 2),
            "10 000.00"
        );
    }

    #[test]
    fn bigdecimal_rounding_can_change_grouped_integer_part() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("999999.999"), 2),
            "1 000 000.00"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-999999.999"), 2),
            "-1 000 000.00"
        );
    }

    #[test]
    fn bigdecimal_integer_values() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234567"), 0),
            "1 234 567"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234567"), 3),
            "1 234 567.000"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-1234567"), 3),
            "-1 234 567.000"
        );
    }

    #[test]
    fn bigdecimal_large_integer_values() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("9007199254740991"), 0),
            "9 007 199 254 740 991"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-9007199254740991"), 0),
            "-9 007 199 254 740 991"
        );
    }

    #[test]
    fn bigdecimal_very_large_values_beyond_f64_safe_range() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("9223372036854775808"), 0),
            "9 223 372 036 854 775 808"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("123456789012345678901234567890.12"), 2),
            "123 456 789 012 345 678 901 234 567 890.12"
        );
    }

    #[test]
    fn bigdecimal_zero_decimals_removes_fraction() {
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.999"), 0),
            "1 235"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("-1234.999"), 0),
            "-1 235"
        );
    }

    #[test]
    fn bigdecimal_halfway_rounding_behavior() {
        // Documents actual BigDecimal::round behavior used by the function.
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("1234.5"), 0),
            "1 234"
        );
        assert_eq!(
            thousand_separated_number_bigdecimal(&bd("999999.995"), 2),
            "1 000 000.00"
        );
    }

    #[test]
    fn document_number_has_at_least_five_digits_and_is_never_cut() {
        for (n, shown) in [
            (1, "00001"),
            (10000, "10000"),
            (99999, "99999"),
            (100000, "100000"),
            (100001, "100001"),
        ] {
            assert_eq!(super::document_number(n), shown);
        }
    }

    fn cents(list: &[&str]) -> Vec<BigDecimal> {
        list.iter().map(|t| bd(t)).collect()
    }

    #[test]
    fn allocate_cents_by_the_largest_remainder() {
        let four = cents(&["1", "1", "1", "1"]);
        assert_eq!(
            super::allocate_cents(&bd("0.02"), &four),
            cents(&["0.01", "0.01", "0", "0"])
        );
        assert_eq!(
            super::allocate_cents(&bd("-0.02"), &four),
            cents(&["-0.01", "-0.01", "0", "0"])
        );
        assert_eq!(
            super::allocate_cents(&bd("10"), &cents(&["1", "1", "1"])),
            cents(&["3.34", "3.33", "3.33"])
        );
        // The largest rest first, not the first line.
        assert_eq!(
            super::allocate_cents(&bd("0.05"), &cents(&["1", "0", "2"])),
            cents(&["0.02", "0", "0.03"])
        );
        assert_eq!(
            super::allocate_cents(&bd("0.01"), &cents(&["0", "3", "0"])),
            cents(&["0", "0.01", "0"])
        );
        // All weights zero: equal.
        assert_eq!(
            super::allocate_cents(&bd("0.03"), &cents(&["0", "0"])),
            cents(&["0.02", "0.01"])
        );
        assert!(super::allocate_cents(&bd("1"), &[]).is_empty());
    }

    /// Where the test module of a source starts: `#[cfg(test)]` directly
    /// followed by `mod <name> {` (a `#[cfg(test)]` on a function, a use
    /// or `mod db_tests;` does not end the scanned code).
    fn test_module_start(source: &str) -> Option<usize> {
        source
            .match_indices("#[cfg(test)]")
            .find_map(|(at, marker)| {
                let rest = source[at + marker.len()..].trim_start();
                let name = rest.strip_prefix("mod ")?.trim_start();
                let end = name.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
                (end > 0 && name[end..].trim_start().starts_with('{')).then_some(at)
            })
    }

    /// Source text without comments: `//` to the end of the line and
    /// `/* ... */` become spaces (a `//` inside a string, such as a URL,
    /// blanks the rest of that line, which is harmless for these checks).
    fn without_comments(source: &str) -> String {
        let mut out = String::with_capacity(source.len());
        let mut rest = source;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("//") {
                let end = after.find('\n').unwrap_or(after.len());
                rest = &after[end..];
                out.push(' ');
            } else if let Some(after) = rest.strip_prefix("/*") {
                let end = after.find("*/").map(|e| e + 2).unwrap_or(after.len());
                rest = &after[end..];
                out.push(' ');
            } else {
                let c = rest.chars().next().unwrap();
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        out
    }

    /// The Rust sources of the server and the module crates, without their
    /// test modules and comments, lower case.
    fn backend_sources() -> Vec<(std::path::PathBuf, String)> {
        let backend = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut stack = vec![backend.join("src"), backend.join("crates")];
        let mut out = Vec::new();
        while let Some(dir) = stack.pop() {
            for item in std::fs::read_dir(&dir).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    let code = &source[..test_module_start(&source).unwrap_or(source.len())];
                    out.push((path, without_comments(code).to_lowercase()));
                }
            }
        }
        out
    }

    /// A short, char-safe excerpt for a failure message.
    fn excerpt(source: &str, at: usize) -> String {
        source[at..].chars().take(50).collect()
    }

    /// Whether the first argument of an `lpad(` call is a number turned
    /// into text (`::text`, `::varchar`, `::character varying` or
    /// `cast(... as text|varchar)`), and the rest of the call.
    fn lpad_of_a_number(call: &str) -> Option<(&str, &str)> {
        let args = call.strip_prefix("lpad")?.trim_start().strip_prefix('(')?;
        let mut depth = 0;
        let comma = args.char_indices().find_map(|(i, c)| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => return Some(i),
                _ => {}
            }
            None
        })?;
        let arg = args[..comma].trim();
        let cast = ["::text", "::varchar", "::character varying"]
            .iter()
            .any(|t| arg.ends_with(t))
            || (arg.starts_with("cast(")
                && (arg.ends_with("as text)") || arg.ends_with("as varchar)")));
        cast.then(|| (arg, args[comma + 1..].trim_start()))
    }

    /// Every lpad of a number in the queries keeps longer numbers whole
    /// (issue #8), in the server and in the module crates (issue #9).
    #[test]
    fn sql_lpad_never_cuts_a_number() {
        let mut wrong = Vec::new();
        for (path, source) in backend_sources() {
            for (start, _) in source.match_indices("lpad") {
                let Some((arg, rest)) = lpad_of_a_number(&source[start..]) else {
                    continue;
                };
                let ok = rest.starts_with("greatest(") && rest.contains(&format!("length({arg})"));
                if !ok {
                    wrong.push(format!("{}: {}", path.display(), excerpt(&source, start)));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "lpad that cuts numbers:\n{}",
            wrong.join("\n")
        );
    }

    #[test]
    fn the_lpad_check_sees_every_cast() {
        for call in [
            "lpad(e.number::text, 5, '0')",
            "lpad(e.number::varchar, 5, '0')",
            "lpad (cast(e.number as text), 5, '0')",
        ] {
            let (arg, rest) = lpad_of_a_number(call).unwrap();
            assert!(!rest.starts_with("greatest("), "{call} {arg}");
        }
        let (arg, rest) =
            lpad_of_a_number("lpad(n::text, greatest(5, length(n::text)), '0')").unwrap();
        assert!(rest.contains(&format!("length({arg})")));
        assert!(lpad_of_a_number("lpad(name, 10, ' ')").is_none());
    }

    /// Matching code never finds a reference inside a longer text (issue
    /// #9: PAY/2026/10000 inside PAY/2026/100000): no SQL `position(` or
    /// `strpos(` anywhere, and no `like '%' ||` on a line about references,
    /// communications, end-to-end ids or IBANs (the list filters may search
    /// a column for a part of what the user typed). Rust's `.position(` and
    /// SQL's `array_position(` are something else.
    #[test]
    fn sql_never_matches_a_substring() {
        let mut wrong = Vec::new();
        for (path, source) in backend_sources() {
            wrong.extend(
                substring_matches(&source)
                    .into_iter()
                    .map(|at| format!("{}: {}", path.display(), excerpt(&source, at))),
            );
        }
        assert!(
            wrong.is_empty(),
            "substring match in SQL:\n{}",
            wrong.join("\n")
        );
    }

    /// Where `source` (lower case, without comments) matches a substring.
    fn substring_matches(source: &str) -> Vec<usize> {
        let mut found = Vec::new();
        for word in ["position", "strpos"] {
            for (at, _) in source.match_indices(word) {
                let before = source[..at].chars().next_back().unwrap_or(' ');
                if before.is_alphanumeric() || before == '_' || before == '.' {
                    continue;
                }
                let after = &source[at + word.len()..];
                if after.starts_with(|c: char| c.is_whitespace() || c == '(')
                    && after.trim_start().starts_with('(')
                {
                    found.push(at);
                }
            }
        }
        for (at, _) in source.match_indices("like") {
            let rest = source[at + 4..].trim_start();
            let Some(rest) = rest.strip_prefix("'%'") else {
                continue;
            };
            if !rest.trim_start().starts_with("||") {
                continue;
            }
            let line_start = source[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let line_end = source[at..]
                .find('\n')
                .map(|i| at + i)
                .unwrap_or(source.len());
            let line = &source[line_start..line_end];
            if ["reference", "communication", "end_to_end", "iban"]
                .iter()
                .any(|w| line.contains(w))
            {
                found.push(at);
            }
        }
        found
    }

    #[test]
    fn the_substring_check_sees_the_forms() {
        for sql in [
            "select position(p.reference in $2) > 0",
            "where position (p.reference in $2) > 0",
            "where strpos($2, b.reference) > 0",
            "where $2 like '%' || p.reference || '%'",
            "where l.communication ilike '%' ||  b.reference || '%'",
        ] {
            assert_eq!(substring_matches(sql).len(), 1, "{sql}");
        }
        for code in [
            "let at = list.iter().position(|x| x == y);",
            "list\n    .position(|x| x == y)",
            "order by array_position($1, code)",
            "fn disposition(name: &str)",
            "and name::text ilike '%' || $1 || '%'",
        ] {
            assert!(substring_matches(code).is_empty(), "{code}");
        }
        assert_eq!(
            without_comments("a // position(x in y)\nb /* strpos(a, b) */ c"),
            "a  \nb   c"
        );
        assert_eq!(
            test_module_start("x\n#[cfg(test)]\nmod db_tests;\n#[cfg(test)]\nmod tests {\n}"),
            Some(29)
        );
        assert_eq!(test_module_start("#[cfg(test)]\nfn helper() {}"), None);
    }

    /// The SQL rule on PostgreSQL, next to plain lpad that cuts:
    /// OBVIA_TEST_DATABASE_URL=... cargo test sql_document_number -- --ignored
    #[tokio::test]
    #[ignore]
    async fn sql_document_number_on_a_database() {
        let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let rows: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT n, lpad(n::TEXT, 5, '0'), lpad(n::TEXT, greatest(5, length(n::TEXT)), '0') \
             FROM (VALUES (1::BIGINT), (10000), (99999), (100000), (100001)) AS sample(n) ORDER BY n",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let cut: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(cut, ["00001", "10000", "99999", "10000", "10000"]);
        for (n, _, shown) in &rows {
            assert_eq!(shown, &super::document_number(*n));
        }
    }
}

#[cfg(test)]
mod allocate_proptests {
    use bigdecimal::{BigDecimal, Signed, Zero};
    use proptest::prelude::*;

    proptest! {
        /// The shares sum exactly to the total, none has the other sign,
        /// a weight of zero gets nothing while others have weight, and each
        /// share is within a cent of its exact part.
        #[test]
        fn allocations_keep_the_total_and_its_sign(
            total in -10_000_000i64..=10_000_000,
            weights in prop::collection::vec(prop_oneof![Just(0i64), 0i64..=1_000_000], 1..12),
        ) {
            let total = BigDecimal::new(total.into(), 2);
            let weights: Vec<BigDecimal> =
                weights.iter().map(|w| BigDecimal::new((*w).into(), 3)).collect();
            let shares = super::allocate_cents(&total, &weights);
            prop_assert_eq!(shares.len(), weights.len());
            prop_assert_eq!(shares.iter().sum::<BigDecimal>(), total.clone());
            let sum: BigDecimal = weights.iter().sum();
            for (share, weight) in shares.iter().zip(&weights) {
                prop_assert!(share.fractional_digit_count() <= 2);
                prop_assert!(
                    !(share.is_positive() && total.is_negative())
                        && !(share.is_negative() && total.is_positive()),
                    "{share} of {total}"
                );
                if !sum.is_zero() {
                    if weight.is_zero() {
                        prop_assert!(share.is_zero());
                    }
                    let exact = &total * weight / &sum;
                    prop_assert!((share - exact).abs() < BigDecimal::new(1.into(), 2));
                }
            }
        }
    }
}
