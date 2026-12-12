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

//! The Belgian national register number (and BIS number): eleven digits, a
//! possible birth date and two check digits.

use std::sync::LazyLock;

pub const NATIONAL_NUMBER_INVALID: &str = "Érvénytelen belga személyi azonosító szám";

/// Whether eleven digits are a national register (or BIS) number: a
/// possible birth date and the check digits (97 minus the first nine digits
/// modulo 97, with a "2" in front for births from 2000).
pub fn valid(number: &str) -> bool {
    static FORM: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"^[0-9]{2}(0[0-9]|1[0-2]|2[0-9]|3[0-2]|4[0-9]|5[0-2])([0-2][0-9]|3[01])[0-9]{3}([0-8][0-9]|9[0-7])$",
        )
        .expect("valid pattern")
    });
    if !FORM.is_match(number) {
        return false;
    }
    let (Ok(base), Ok(check)) = (number[..9].parse::<u64>(), number[9..].parse::<u64>()) else {
        return false;
    };
    97 - base % 97 == check || 97 - (2_000_000_000 + base) % 97 == check
}

/// A number as typed ("85.07.30-033.28") to its eleven digits; empty stays
/// empty.
pub fn parse(text: &str) -> Result<Option<String>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let number: String = text.chars().filter(char::is_ascii_digit).collect();
    if text
        .chars()
        .any(|c| !(c.is_ascii_digit() || " .-/".contains(c)))
        || !valid(&number)
    {
        return Err(NATIONAL_NUMBER_INVALID);
    }
    Ok(Some(number))
}

/// A number for lists: only the check digits show.
pub fn mask(number: &str) -> String {
    let tail = if number.len() == 11 { &number[9..] } else { "" };
    format!("**.**.**-***.{tail}")
}
