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

//! Reading the values of a file: numbers with either decimal separator,
//! dates in the usual orders (and Excel's serial numbers), yes/no, and the
//! header names compared without case, accents or punctuation.

use crate::messages::{BOOL_INVALID, DATE_INVALID, NUMBER_INVALID};
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use std::str::FromStr;

/// The order of day, month and year in dates written with `/`, `-` or `.`
/// (an ISO date `2027-01-31` is always read as such).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum DateOrder {
    Dmy,
    Mdy,
    Ymd,
}

/// A decimal number as written in a file: `1234.56`, `1.234,56`,
/// `1,234.56`, `1 234,56`, `-12,5`, `(12.50)`, `€ 12`, `1E3`. `decimal` is
/// the decimal separator the file normally uses (`,` or `.`); a lone
/// separator of the other kind is a thousands separator only when exactly
/// three digits follow it.
pub fn parse_decimal(text: &str, decimal: char) -> Result<Option<BigDecimal>, &'static str> {
    let mut t: String = text
        .trim()
        .chars()
        .filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'' | '€' | '$' | '£'))
        .collect();
    if t.is_empty() {
        return Ok(None);
    }
    let negative_brackets = t.starts_with('(') && t.ends_with(')');
    if negative_brackets {
        t = t[1..t.len() - 1].to_string();
    }
    if let Some(rest) = t.strip_suffix('-') {
        // `12,50-`, as some accounting exports write a negative amount.
        t = format!("-{rest}");
    }
    let commas = t.matches(',').count();
    let points = t.matches('.').count();
    let normalized = if commas > 0 && points > 0 {
        // The rightmost one is the decimal separator.
        let last_comma = t.rfind(',').unwrap_or(0);
        let last_point = t.rfind('.').unwrap_or(0);
        if last_comma > last_point {
            t.replace('.', "").replace(',', ".")
        } else {
            t.replace(',', "")
        }
    } else if commas + points == 0 {
        t
    } else {
        let sep = if commas > 0 { ',' } else { '.' };
        let count = commas + points;
        let after = t.rsplit(sep).next().unwrap_or("");
        let thousands = count > 1
            || (sep != decimal && after.len() == 3 && after.chars().all(|c| c.is_ascii_digit()));
        if thousands {
            t.replace(sep, "")
        } else {
            t.replace(sep, ".")
        }
    };
    let value = BigDecimal::from_str(&normalized).map_err(|_| NUMBER_INVALID)?;
    Ok(Some(if negative_brackets { -value } else { value }))
}

/// A date: ISO `2027-01-31` (also with a time after it), the order of
/// `order` for `31/01/2027`, `31-01-2027`, `31.01.2027` (also with a
/// two-digit year), or, from a spreadsheet, Excel's serial day number.
pub fn parse_date(
    text: &str,
    order: DateOrder,
    excel_serials: bool,
) -> Result<Option<NaiveDate>, &'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    // A date with a time (Odoo exports `2027-01-31 00:00:00`).
    let t = t.split(['T', ' ']).next().unwrap_or(t);
    if let Ok(date) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        return Ok(Some(date));
    }
    if excel_serials && let Ok(serial) = t.parse::<f64>() {
        // 1900 date system; day 60 is Excel's 29 February 1900, which never
        // existed, so serials from 61 on are counted from 30 December 1899.
        if (61.0..2_958_466.0).contains(&serial) {
            let base = NaiveDate::from_ymd_opt(1899, 12, 30).unwrap();
            return Ok(base.checked_add_days(chrono::Days::new(serial.trunc() as u64)));
        }
        return Err(DATE_INVALID);
    }
    let parts: Vec<&str> = t.split(['/', '-', '.']).collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(DATE_INVALID);
    }
    let n = |s: &str| s.parse::<u32>().map_err(|_| DATE_INVALID);
    let (y, m, d) = match order {
        DateOrder::Dmy => (parts[2], n(parts[1])?, n(parts[0])?),
        DateOrder::Mdy => (parts[2], n(parts[0])?, n(parts[1])?),
        DateOrder::Ymd => (parts[0], n(parts[1])?, n(parts[2])?),
    };
    let year: i32 = match y.len() {
        4 => y.parse().map_err(|_| DATE_INVALID)?,
        2 => 2000 + y.parse::<i32>().map_err(|_| DATE_INVALID)?,
        _ => return Err(DATE_INVALID),
    };
    NaiveDate::from_ymd_opt(year, m, d)
        .map(Some)
        .ok_or(DATE_INVALID)
}

/// Yes or no in the four languages, as `1`/`0`, or Odoo's `True`/`False`.
pub fn parse_bool(text: &str) -> Result<Option<bool>, &'static str> {
    match normalize(text).as_str() {
        "" => Ok(None),
        "1" | "true" | "yes" | "y" | "ja" | "j" | "oui" | "o" | "igen" | "x" | "waar" | "vrai" => {
            Ok(Some(true))
        }
        "0" | "false" | "no" | "n" | "nee" | "non" | "nem" | "onwaar" | "faux" => Ok(Some(false)),
        _ => Err(BOOL_INVALID),
    }
}

/// A header or a code compared loosely: lower case, accents removed,
/// everything but letters and digits dropped (`"BTW-nummer"` and
/// `"btw nummer"` are the same; `"Név"` is `"nev"`).
pub fn normalize(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .map(strip_accent)
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn strip_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ő' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// A VAT number compared without spaces, dots and case (`BE 0123.456.789`
/// is `BE0123456789`), as the Peppol import matches suppliers.
pub fn vat_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str, decimal: char) -> Option<String> {
        parse_decimal(text, decimal).unwrap().map(|v| v.to_string())
    }

    #[test]
    fn decimals_with_either_separator() {
        assert_eq!(d("1234.56", '.'), Some("1234.56".into()));
        assert_eq!(d("1234,56", ','), Some("1234.56".into()));
        assert_eq!(d("1.234,56", ','), Some("1234.56".into()));
        assert_eq!(d("1,234.56", ','), Some("1234.56".into()));
        assert_eq!(d("1 234,56", ','), Some("1234.56".into()));
        assert_eq!(d("1.234", ','), Some("1234".into()));
        assert_eq!(d("1.234", '.'), Some("1.234".into()));
        assert_eq!(d("12,5", '.'), Some("12.5".into()));
        assert_eq!(d("1.234.567", '.'), Some("1234567".into()));
        assert_eq!(d("-12,50", ','), Some("-12.50".into()));
        assert_eq!(d("12,50-", ','), Some("-12.50".into()));
        assert_eq!(d("(12.50)", '.'), Some("-12.50".into()));
        assert_eq!(d("€ 12", ','), Some("12".into()));
        assert_eq!(d("1E3", '.'), Some("1000".into()));
        assert_eq!(d("  ", ','), None);
        assert_eq!(parse_decimal("12a", ','), Err(NUMBER_INVALID));
    }

    #[test]
    fn dates_in_the_usual_orders() {
        let day = |y, m, d| Some(NaiveDate::from_ymd_opt(y, m, d).unwrap());
        assert_eq!(
            parse_date("2027-01-31", DateOrder::Dmy, false),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("2027-01-31 00:00:00", DateOrder::Mdy, false),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("31/01/2027", DateOrder::Dmy, false),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("31.01.27", DateOrder::Dmy, false),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("01/31/2027", DateOrder::Mdy, false),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("2027/01/31", DateOrder::Ymd, false),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("31/13/2027", DateOrder::Dmy, false),
            Err(DATE_INVALID)
        );
        assert_eq!(
            parse_date("46418", DateOrder::Dmy, true),
            Ok(day(2027, 1, 31))
        );
        assert_eq!(
            parse_date("46418", DateOrder::Dmy, false),
            Err(DATE_INVALID)
        );
        assert_eq!(parse_date("", DateOrder::Dmy, false), Ok(None));
    }

    #[test]
    fn yes_no_and_headers() {
        assert_eq!(parse_bool("Ja"), Ok(Some(true)));
        assert_eq!(parse_bool("False"), Ok(Some(false)));
        assert_eq!(parse_bool(""), Ok(None));
        assert_eq!(parse_bool("maybe"), Err(BOOL_INVALID));
        assert_eq!(normalize("BTW-nummer"), "btwnummer");
        assert_eq!(normalize(" N\u{e9}v "), "nev");
        assert_eq!(vat_key("be 0123.456.789"), "BE0123456789");
    }
}
