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

//! Writing CSV for a spreadsheet. A field a spreadsheet would read as a
//! formula (starting with `=`, `+`, `-`, `@`, a tab or a carriage return)
//! gets a leading `'`, so a name like `=HYPERLINK(...)` stays text (OWASP
//! "CSV injection"). A plain number such as `-12,50` stays a number.

use std::borrow::Cow;

/// A number as the exports write it: a sign, digits, at most one `.` or `,`.
fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    !digits.is_empty()
        && digits.chars().any(|c| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        && digits.chars().filter(|c| *c == '.' || *c == ',').count() <= 1
}

/// The text, with a `'` in front when a spreadsheet would run it.
pub fn neutralize(text: &str) -> Cow<'_, str> {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) && !is_number(text) {
        Cow::Owned(format!("'{text}"))
    } else {
        Cow::Borrowed(text)
    }
}

/// One field: neutralized, and quoted when it holds the separator, a
/// quote or a line break (RFC 4180).
pub fn field(text: &str, separator: char) -> String {
    let text = neutralize(text);
    if text.contains([separator, '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.into_owned()
    }
}

/// One line of fields, ended by CRLF.
pub fn line<S: AsRef<str>>(fields: &[S], separator: char) -> String {
    let mut out = fields
        .iter()
        .map(|f| field(f.as_ref(), separator))
        .collect::<Vec<_>>()
        .join(&separator.to_string());
    out.push_str("\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn formulas_become_text() {
        assert_eq!(neutralize("=1+2"), "'=1+2");
        assert_eq!(neutralize("+32 470"), "'+32 470");
        assert_eq!(neutralize("-cmd"), "'-cmd");
        assert_eq!(neutralize("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(neutralize("\tx"), "'\tx");
        assert_eq!(neutralize("\rx"), "'\rx");
        assert_eq!(neutralize("Klant = BV"), "Klant = BV");
        assert_eq!(neutralize(""), "");
    }

    #[test]
    fn numbers_stay_numbers() {
        assert_eq!(neutralize("-12,50"), "-12,50");
        assert_eq!(neutralize("-12.50"), "-12.50");
        assert_eq!(neutralize("+3"), "+3");
        assert_eq!(neutralize("-"), "'-");
        assert_eq!(neutralize("-1,2,3"), "'-1,2,3");
    }

    #[test]
    fn fields_are_quoted_after_neutralizing() {
        assert_eq!(field("=A1;B1", ';'), "\"'=A1;B1\"");
        assert_eq!(field("a\"b", ','), "\"a\"\"b\"");
        assert_eq!(line(&["=x", "y"], ';'), "'=x;y\r\n");
    }
}
