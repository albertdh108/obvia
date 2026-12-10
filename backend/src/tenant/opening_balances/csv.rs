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

//! Reading an opening balance from a CSV file. Columns: account;
//! contact (VAT number or exact name); debit; credit; document number;
//! document date; due date; payment reference. Separator `;` or `,`,
//! fields may be in double quotes, an optional header line.

use crate::common::i18n::tr;
use crate::tenant::opening_balances::dto::LineInput;
use crate::tenant::opening_balances::model::{
    ImportContact, ImportError, ImportResult, ImportedLine,
};

pub const NOT_UTF8: &str = "A fájl nem UTF-8 kódolású";
pub const FILE_EMPTY: &str = "A fájl nem tartalmaz sorokat";
pub const TOO_FEW_COLUMNS: &str = "Legalább három oszlop szükséges: számla, partner, tartozik";
pub const CONTACT_UNKNOWN: &str = "Nincs partner ezzel az adószámmal vagy névvel";
pub const CONTACT_AMBIGUOUS: &str = "Több partner van ezzel a névvel; adja meg az adószámot";

/// Splits a line on the separator; double quotes keep separators in a field.
fn split(line: &str, separator: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == separator && !quoted => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    fields.into_iter().map(|f| f.trim().to_string()).collect()
}

/// `1.234,56`, `1,234.56`, `1234,56` and `1234.56` as `1234.56`.
pub fn normalize_amount(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    match (text.rfind('.'), text.rfind(',')) {
        (Some(dot), Some(comma)) if comma > dot => text.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => text.replace(',', ""),
        _ => text,
    }
}

fn normalize_vat(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

/// The contact with this VAT number (with or without BE), else with
/// exactly this name.
fn find_contact<'a>(
    text: &str,
    contacts: &'a [ImportContact],
) -> Result<&'a ImportContact, &'static str> {
    let vat = normalize_vat(text);
    if vat.chars().filter(char::is_ascii_digit).count() >= 8 {
        let by_vat: Vec<_> = contacts
            .iter()
            .filter(|c| {
                c.vat_number.as_deref().map(normalize_vat).is_some_and(|v| {
                    v == vat || (vat.bytes().all(|b| b.is_ascii_digit()) && v == format!("BE{vat}"))
                })
            })
            .collect();
        if let [contact] = by_vat.as_slice() {
            return Ok(contact);
        }
    }
    let wanted = text.trim().to_lowercase();
    let by_name: Vec<_> = contacts
        .iter()
        .filter(|c| c.name.trim().to_lowercase() == wanted)
        .collect();
    match by_name.as_slice() {
        [contact] => Ok(contact),
        [] => Err(CONTACT_UNKNOWN),
        _ => Err(CONTACT_AMBIGUOUS),
    }
}

/// A header line: its first field does not start with a digit.
fn is_header(fields: &[String]) -> bool {
    !fields
        .first()
        .and_then(|f| f.chars().next())
        .is_some_and(|c| c.is_ascii_digit())
}

/// The lines of the file, or why the file cannot be read at all.
pub fn read_csv(data: &[u8], contacts: &[ImportContact]) -> Result<ImportResult, &'static str> {
    let text = std::str::from_utf8(data).map_err(|_| NOT_UTF8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rows: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line))
        .filter(|(_, line)| !line.trim().is_empty())
        .collect();
    let Some((_, first)) = rows.first() else {
        return Err(FILE_EMPTY);
    };
    let separator = if first.matches(';').count() >= first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut result = ImportResult::default();
    for (index, (number, line)) in rows.iter().enumerate() {
        let fields = split(line, separator);
        if index == 0 && is_header(&fields) {
            continue;
        }
        let mut problem = |message: String| {
            result.errors.push(ImportError {
                line: *number,
                message,
            })
        };
        if fields.len() < 3 {
            problem(tr(TOO_FEW_COLUMNS));
            continue;
        }
        let field = |i: usize| fields.get(i).cloned().unwrap_or_default();
        let contact = match field(1) {
            text if text.is_empty() => None,
            text => match find_contact(&text, contacts) {
                Ok(contact) => Some(contact),
                Err(message) => {
                    problem(format!("{}: {}", text, tr(message)));
                    continue;
                }
            },
        };
        let input = LineInput {
            account_code: field(0),
            contact_id: contact.map(|c| c.id.to_string()).unwrap_or_default(),
            debit: normalize_amount(&field(2)),
            credit: normalize_amount(&field(3)),
            document_number: field(4),
            document_date: field(5),
            due_date: field(6),
            payment_reference: field(7),
        };
        match input.parse() {
            Ok(draft) => result.lines.push(ImportedLine {
                account_code: draft.account_code,
                contact_id: draft.customer_id,
                contact_name: contact.map(|c| c.name.clone()),
                debit: draft.debit,
                credit: draft.credit,
                document_number: draft.document_number,
                document_date: draft.document_date,
                due_date: draft.due_date,
                payment_reference: draft.payment_reference,
            }),
            Err(errors) => {
                let mut messages: Vec<String> =
                    errors.values().filter_map(|v| v.as_str()).map(tr).collect();
                messages.dedup();
                problem(messages.join("; "));
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn contacts() -> Vec<ImportContact> {
        vec![
            ImportContact {
                id: Uuid::from_u128(1),
                name: "Klant NV".into(),
                vat_number: Some("BE 0123.456.749".into()),
            },
            ImportContact {
                id: Uuid::from_u128(2),
                name: "Twee".into(),
                vat_number: None,
            },
            ImportContact {
                id: Uuid::from_u128(3),
                name: "Twee".into(),
                vat_number: None,
            },
        ]
    }

    #[test]
    fn amounts() {
        assert_eq!(normalize_amount("1.234,56"), "1234.56");
        assert_eq!(normalize_amount("1,234.56"), "1234.56");
        assert_eq!(normalize_amount("1234,56"), "1234,56");
        assert_eq!(normalize_amount(" 12 "), "12");
    }

    #[test]
    fn reads_a_file_with_header() {
        let file = "rekening;klant;debet;credit;nummer;datum;verval;ogm\n\
                    550;;1.210,00;;;;;\n\
                    \n\
                    400;0123456749;121;;F-17;15/11/2026;;+++090/9337/55493+++\n\
                    100;;;\"1.331,00\"\n";
        let result = read_csv(file.as_bytes(), &contacts()).unwrap();
        assert_eq!(result.errors, vec![]);
        assert_eq!(result.lines.len(), 3);
        assert_eq!(format!("{:.2}", result.lines[0].debit), "1210.00");
        assert_eq!(result.lines[1].contact_id, Some(Uuid::from_u128(1)));
        assert_eq!(result.lines[1].contact_name.as_deref(), Some("Klant NV"));
        assert_eq!(
            result.lines[1].payment_reference.as_deref(),
            Some("090933755493")
        );
        assert_eq!(format!("{:.2}", result.lines[2].credit), "1331.00");
    }

    #[test]
    fn reports_lines_with_errors() {
        let file = "550,,10.00\n400,Twee,5\n400,Niemand,5\n499,,x\n12\n";
        let result = read_csv(file.as_bytes(), &contacts()).unwrap();
        assert_eq!(result.lines.len(), 1);
        let lines: Vec<usize> = result.errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, vec![2, 3, 4, 5]);
        assert!(result.errors[0].message.ends_with(CONTACT_AMBIGUOUS));
        assert!(result.errors[1].message.ends_with(CONTACT_UNKNOWN));
        assert_eq!(result.errors[3].message, TOO_FEW_COLUMNS);
    }

    #[test]
    fn refuses_empty_and_non_utf8_files() {
        assert_eq!(read_csv(b"\n \n", &[]), Err(FILE_EMPTY));
        assert_eq!(read_csv(&[0xff, 0xfe, 0x41], &[]), Err(NOT_UTF8));
    }
}
