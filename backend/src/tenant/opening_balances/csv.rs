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
//! document date; due date; payment reference. Separator `;`, `,` or tab,
//! fields may be in double quotes (RFC 4180, the `csv` crate), an optional
//! header line. Separator and header are given by the caller or detected;
//! the result says which were used, so the screen can show them and read
//! the file again with others. UTF-8 (with or without BOM), else read as
//! Windows-1252 (Excel on Windows). Amounts are checked strictly: a
//! grouping that is not in threes is refused with the text of the file.

use crate::common::i18n::{tr, tr_format};
use crate::tenant::opening_balances::dto::LineInput;
use crate::tenant::opening_balances::model::{
    ImportContact, ImportError, ImportResult, ImportedLine,
};

pub const FILE_EMPTY: &str = "A fájl nem tartalmaz sorokat";
pub const TOO_FEW_COLUMNS: &str = "Legalább három oszlop szükséges: számla, partner, tartozik";
pub const CONTACT_UNKNOWN: &str = "Nincs partner ezzel az adószámmal vagy névvel";
pub const CONTACT_AMBIGUOUS: &str =
    "Több partner felel meg ennek (azonos adószám vagy név); javítsa a partnereket";
pub const AMOUNT_INVALID: &str = "Érvénytelen összeg (tizedesjel vagy ezres tagolás hibás): {0}";
pub const QUOTE_UNCLOSED: &str = "Az idézőjel nincs lezárva: a fájl ettől a sortól nem olvasható";

/// Separators a file may use, in order of preference when two fit equally.
pub const SEPARATORS: [u8; 3] = *b";,\t";

/// How to read the file; `None` is detected from the file.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CsvOptions {
    pub separator: Option<u8>,
    pub header: Option<bool>,
}

/// An amount as the database reads it (`1234.56`), or None when the text
/// is not an amount. Decimal separator `,` or `.`; grouping by `.`, `,`, a
/// space or `'` only in threes (`1.234.567,89`, `1,234.56`, `1 234,56`).
/// `12.34,56` and `10 20` are refused, not guessed. One `.` or `,` alone is
/// the decimal separator (`1234,56`); empty stays empty.
pub fn normalize_amount(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some(String::new());
    }
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let grouping_space = |c: char| matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'');
    if !body
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',' || grouping_space(c))
    {
        return None;
    }
    let dots = body.matches('.').count();
    let commas = body.matches(',').count();
    let decimal = match (dots, commas) {
        (0, 0) => None,
        (1, 0) => Some('.'),
        (0, 1) => Some(','),
        (_, 0) | (0, _) => None,
        _ => {
            let last = if body.rfind('.') > body.rfind(',') {
                '.'
            } else {
                ','
            };
            if body.matches(last).count() != 1 {
                return None;
            }
            Some(last)
        }
    };
    let (integer, fraction) = match decimal.and_then(|d| body.rsplit_once(d)) {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (body, None),
    };
    if fraction.is_some_and(|f| f.is_empty() || !f.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let digits: String = integer.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    if let Some(group) = integer.chars().find(|c| !c.is_ascii_digit()) {
        if integer.chars().any(|c| !c.is_ascii_digit() && c != group) {
            return None;
        }
        let mut groups = integer.split(group);
        let first = groups.next().unwrap_or_default();
        let in_threes = (1..=3).contains(&first.len())
            && groups.all(|g| g.len() == 3 && g.chars().all(|c| c.is_ascii_digit()));
        if !in_threes {
            return None;
        }
    }
    Some(match fraction {
        Some(fraction) => format!("{sign}{digits}.{fraction}"),
        None => format!("{sign}{digits}"),
    })
}

/// A VAT number to compare: letters and digits, upper case, a Belgian one
/// without `BE` (stored with or without it).
fn normalize_vat(text: &str) -> String {
    let vat = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    match vat.strip_prefix("BE") {
        Some(rest) if rest.bytes().all(|b| b.is_ascii_digit()) => rest.to_string(),
        _ => vat,
    }
}

/// The contact with this VAT number (with or without BE, in the file or in
/// Obvia), else with this name (case ignored). More than one: ambiguous.
fn find_contact<'a>(
    text: &str,
    contacts: &'a [ImportContact],
) -> Result<&'a ImportContact, &'static str> {
    let vat = normalize_vat(text);
    if vat.chars().filter(char::is_ascii_digit).count() >= 8 {
        let by_vat: Vec<_> = contacts
            .iter()
            .filter(|c| c.vat_number.as_deref().map(normalize_vat) == Some(vat.clone()))
            .collect();
        match by_vat.as_slice() {
            [contact] => return Ok(contact),
            [] => {}
            _ => return Err(CONTACT_AMBIGUOUS),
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

/// A record of the file with the line it starts on.
type Record = (usize, Vec<String>);

/// The line of a quoted field that is never closed, as the csv crate reads
/// it: a quote at the very start of a field opens it, `""` inside is a
/// quote, the next single quote closes it. The crate gives no error for
/// this and reads the rest of the file into that one field.
fn unclosed_quote(text: &str, separator: u8) -> Option<usize> {
    let separator = char::from(separator);
    let mut line = 1;
    let mut opened_on = None;
    let mut field_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if opened_on.is_some() {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                } else {
                    opened_on = None;
                }
            } else if c == '\n' {
                line += 1;
            }
            continue;
        }
        match c {
            '"' if field_start => opened_on = Some(line),
            '\n' => {
                line += 1;
                field_start = true;
                continue;
            }
            '\r' => {
                field_start = true;
                continue;
            }
            c if c == separator => {
                field_start = true;
                continue;
            }
            _ => {}
        }
        field_start = false;
    }
    opened_on
}

/// The records of the text with this separator, blank lines left out, and
/// the line of an unclosed quote: the records from that line on are
/// dropped (the crate would have read the rest of the file as one field).
fn records(text: &str, separator: u8) -> (Vec<Record>, Option<usize>) {
    let unclosed = unclosed_quote(text, separator);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    // The line a record starts on, from its byte offset: the position the
    // reader gives includes the blank lines skipped before the record.
    let line_at = |position: Option<&csv::Position>| {
        let start = position.map_or(0, |p| usize::try_from(p.byte()).unwrap_or(0));
        let bytes = text.as_bytes();
        let start = (start..bytes.len())
            .find(|&i| !matches!(bytes[i], b'\r' | b'\n'))
            .unwrap_or(bytes.len());
        1 + bytes[..start].iter().filter(|&&b| b == b'\n').count()
    };
    let mut rows = Vec::new();
    // Reading a &str with flexible records gives no errors; a record that
    // did would be skipped.
    for record in reader.records().flatten() {
        let line = line_at(record.position());
        if unclosed.is_some_and(|bad| line >= bad) {
            break;
        }
        let fields: Vec<String> = record.iter().map(str::to_string).collect();
        if fields.iter().any(|f| !f.is_empty()) {
            rows.push((line, fields));
        }
    }
    (rows, unclosed)
}

/// The separator that reads the first lines best: no stray or unclosed
/// quotes, most lines with at least three columns, then most columns; `;`
/// first on a tie.
fn detect_separator(text: &str) -> u8 {
    let score = |separator: u8| {
        let (rows, unclosed) = records(text, separator);
        let sample = &rows[..rows.len().min(20)];
        let clean = unclosed.is_none()
            && sample
                .iter()
                .all(|(_, f)| f.iter().all(|f| !f.contains('"')));
        let wide = sample.iter().filter(|(_, f)| f.len() >= 3).count();
        (clean, wide, sample.first().map_or(0, |(_, f)| f.len()))
    };
    let mut best = SEPARATORS[0];
    let mut best_score = score(best);
    for separator in &SEPARATORS[1..] {
        let candidate = score(*separator);
        if candidate > best_score {
            best = *separator;
            best_score = candidate;
        }
    }
    best
}

/// A header line: no account number first and text, not an amount, in the
/// debit column (and in the credit column if there is one). `;;100;0` is a
/// line with a missing account, not a header.
fn is_header(fields: &[String]) -> bool {
    let account_first = fields
        .first()
        .and_then(|f| f.chars().next())
        .is_some_and(|c| c.is_ascii_digit());
    let not_amount = |f: &String| normalize_amount(f).is_none();
    let debit_text = fields
        .get(2)
        .is_some_and(|f| !f.is_empty() && not_amount(f));
    let credit_not_amount = fields.get(3).is_none_or(|f| f.is_empty() || not_amount(f));
    !account_first && debit_text && credit_not_amount
}

/// The text of the file: UTF-8 (a BOM is dropped), else Windows-1252.
fn decode(data: &[u8]) -> std::borrow::Cow<'_, str> {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    match std::str::from_utf8(data) {
        Ok(text) => std::borrow::Cow::Borrowed(text),
        Err(_) => {
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(data)
                .0
        }
    }
}

/// The lines of the file, or why the file cannot be read at all.
pub fn read_csv(
    data: &[u8],
    contacts: &[ImportContact],
    options: CsvOptions,
) -> Result<ImportResult, &'static str> {
    let text = decode(data);
    if text.trim().is_empty() {
        return Err(FILE_EMPTY);
    }
    let separator = options.separator.unwrap_or_else(|| detect_separator(&text));
    let mut result = ImportResult {
        separator: char::from(separator).to_string(),
        ..ImportResult::default()
    };
    let (rows, unclosed) = records(&text, separator);
    if let Some(line) = unclosed {
        result.errors.push(ImportError {
            line,
            message: tr(QUOTE_UNCLOSED),
        });
    }
    let Some((_, first)) = rows.first() else {
        return if unclosed.is_some() {
            Ok(result)
        } else {
            Err(FILE_EMPTY)
        };
    };
    result.header = options.header.unwrap_or_else(|| is_header(first));
    for (index, (number, fields)) in rows.iter().enumerate() {
        if index == 0 && result.header {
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
        let debit = normalize_amount(&field(2));
        let credit = normalize_amount(&field(3));
        if debit.is_none() || credit.is_none() {
            let wrong: Vec<String> = [(2, debit.is_none()), (3, credit.is_none())]
                .into_iter()
                .filter(|(_, wrong)| *wrong)
                .map(|(i, _)| tr_format(AMOUNT_INVALID, field(i)))
                .collect();
            problem(wrong.join("; "));
            continue;
        }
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
            debit: debit.unwrap_or_default(),
            credit: credit.unwrap_or_default(),
            document_number: field(4),
            document_date: field(5),
            due_date: field(6),
            payment_reference: field(7),
            currency_code: field(8),
            amount_currency: field(9),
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

    const AUTO: CsvOptions = CsvOptions {
        separator: None,
        header: None,
    };

    #[test]
    fn amounts() {
        for (text, amount) in [
            ("1.234,56", "1234.56"),
            ("1,234.56", "1234.56"),
            ("1234,56", "1234.56"),
            ("1234.56", "1234.56"),
            (" 12 ", "12"),
            ("1 234,56", "1234.56"),
            ("1\u{a0}234,56", "1234.56"),
            ("1.234.567,89", "1234567.89"),
            ("1.234.567", "1234567"),
            ("1,234,567", "1234567"),
            ("1,234,567.89", "1234567.89"),
            ("1'234.50", "1234.50"),
            ("-10,00", "-10.00"),
            ("", ""),
        ] {
            assert_eq!(normalize_amount(text), Some(amount.to_string()), "{text}");
        }
        for text in [
            "12.34,56",
            "10 20",
            "1.23.456",
            "1,234,56",
            "12,3456.7",
            "1.2.3",
            "1,",
            ",5",
            "1 234 5",
            "12a",
            "+5",
            "1.234,5.6",
            "1  234",
        ] {
            assert_eq!(normalize_amount(text), None, "{text}");
        }
    }

    /// The cases of issue #8.
    #[test]
    fn invalid_grouping_is_reported_with_the_original_text() {
        let result = read_csv(b"400;;12.34,56\n400;;10 20\n", &[], AUTO).unwrap();
        assert_eq!(result.lines, vec![]);
        let errors: Vec<(usize, &str)> = result
            .errors
            .iter()
            .map(|e| (e.line, e.message.as_str()))
            .collect();
        assert_eq!(
            errors,
            vec![
                (
                    1,
                    "Érvénytelen összeg (tizedesjel vagy ezres tagolás hibás): 12.34,56"
                ),
                (
                    2,
                    "Érvénytelen összeg (tizedesjel vagy ezres tagolás hibás): 10 20"
                ),
            ]
        );
    }

    #[test]
    fn a_first_line_without_account_is_a_line_not_a_header() {
        let result = read_csv(b";;100;0\n550;;;100\n", &[], AUTO).unwrap();
        assert!(!result.header);
        assert_eq!(result.lines.len(), 1);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].line, 1);
    }

    #[test]
    fn quoted_commas_stay_in_their_field() {
        let mut contacts = contacts();
        contacts.push(ImportContact {
            id: Uuid::from_u128(9),
            name: "Atelier, Brussel, Noord".into(),
            vat_number: None,
        });
        let result = read_csv(b"400;\"Atelier, Brussel, Noord\";10,00\n", &contacts, AUTO).unwrap();
        assert_eq!(result.separator, ";");
        assert!(!result.header);
        assert_eq!(result.errors, vec![]);
        assert_eq!(result.lines[0].contact_id, Some(Uuid::from_u128(9)));
        assert_eq!(format!("{:.2}", result.lines[0].debit), "10.00");
    }

    #[test]
    fn us_file_with_commas_and_quotes() {
        let file = "account,contact,debit,credit\n\
                    550,,\"1,210.00\",\n\
                    100,,,\"1,210.00\"\n";
        let result = read_csv(file.as_bytes(), &[], AUTO).unwrap();
        assert_eq!(result.separator, ",");
        assert!(result.header);
        assert_eq!(result.errors, vec![]);
        assert_eq!(format!("{:.2}", result.lines[0].debit), "1210.00");
        assert_eq!(format!("{:.2}", result.lines[1].credit), "1210.00");
    }

    #[test]
    fn separator_and_header_can_be_given() {
        // Detected: header skipped. Given: the first line is a line (and
        // wrong), the line numbers stay those of the file.
        let file = "rekening;klant;debet\n550;;10\n";
        let auto = read_csv(file.as_bytes(), &[], AUTO).unwrap();
        assert!(auto.header);
        assert_eq!(auto.lines.len(), 1);
        let given = CsvOptions {
            separator: Some(b';'),
            header: Some(false),
        };
        let result = read_csv(file.as_bytes(), &[], given).unwrap();
        assert!(!result.header);
        assert_eq!(result.lines.len(), 1);
        assert_eq!(result.errors[0].line, 1);
        // A tab-separated file.
        let result = read_csv(b"550\t\t10\n", &[], AUTO).unwrap();
        assert_eq!(result.separator, "\t");
        assert_eq!(result.lines.len(), 1);
    }

    #[test]
    fn an_unclosed_quote_is_reported_not_swallowed() {
        let file = "550;;10\n400;\"Klant NV;100;0\n401;;5\n";
        let result = read_csv(file.as_bytes(), &contacts(), AUTO).unwrap();
        assert_eq!(result.separator, ";");
        assert_eq!(result.lines.len(), 1);
        assert_eq!(
            result.errors,
            vec![ImportError {
                line: 2,
                message: QUOTE_UNCLOSED.to_string()
            }]
        );
        // On the first line: nothing read, the error only.
        let result = read_csv(b"400;\"Klant NV;100;0\n", &[], AUTO).unwrap();
        assert_eq!(result.lines, vec![]);
        assert_eq!(result.errors[0].line, 1);
        // Closed quotes, doubled quotes and a quote inside a field are fine.
        for text in [
            "400;\"A \"\"B\"\"\";1\n",
            "400;A \"B;1\n",
            "400;\"x\ny\";1\n",
        ] {
            assert_eq!(unclosed_quote(text, b';'), None, "{text}");
        }
    }

    #[test]
    fn utf8_bom_is_dropped() {
        let mut file = b"\xef\xbb\xbf".to_vec();
        file.extend_from_slice("rekening;klant;debet\n550;;1.210,00\n".as_bytes());
        let result = read_csv(&file, &[], AUTO).unwrap();
        assert!(result.header);
        assert_eq!(result.errors, vec![]);
        assert_eq!(result.lines[0].account_code, "550");
    }

    #[test]
    fn line_numbers_count_blank_and_multi_line_records() {
        let file = "550;;10\n\n400;\"Twee\nregels\";5\n499;;x\n";
        let result = read_csv(file.as_bytes(), &contacts(), AUTO).unwrap();
        let lines: Vec<usize> = result.errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, vec![3, 5]);
    }

    #[test]
    fn reads_a_file_with_header() {
        let file = "rekening;klant;debet;credit;nummer;datum;verval;ogm\n\
                    550;;1.210,00;;;;;\n\
                    \n\
                    400;0123456749;121;;F-17;15/11/2026;;+++090/9337/55493+++\n\
                    100;;;\"1.331,00\"\n";
        let result = read_csv(file.as_bytes(), &contacts(), AUTO).unwrap();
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
        let result = read_csv(file.as_bytes(), &contacts(), AUTO).unwrap();
        assert_eq!(result.lines.len(), 1);
        let lines: Vec<usize> = result.errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, vec![2, 3, 4, 5]);
        assert!(result.errors[0].message.ends_with(CONTACT_AMBIGUOUS));
        assert!(result.errors[1].message.ends_with(CONTACT_UNKNOWN));
        assert_eq!(result.errors[3].message, TOO_FEW_COLUMNS);
    }

    #[test]
    fn refuses_empty_files() {
        assert_eq!(read_csv(b"\n \n", &[], AUTO), Err(FILE_EMPTY));
    }

    #[test]
    fn reads_windows_1252() {
        let mut contacts = contacts();
        contacts.push(ImportContact {
            id: Uuid::from_u128(4),
            name: "Café Noël".into(),
            vat_number: None,
        });
        // "400;Café Noël;10" in Windows-1252: é = 0xE9, ë = 0xEB.
        let mut file = b"400;Caf".to_vec();
        file.push(0xe9);
        file.extend_from_slice(b" No");
        file.push(0xeb);
        file.extend_from_slice(b"l;10\n");
        let result = read_csv(&file, &contacts, AUTO).unwrap();
        assert_eq!(result.errors, vec![]);
        assert_eq!(result.lines[0].contact_id, Some(Uuid::from_u128(4)));
        assert_eq!(result.lines[0].contact_name.as_deref(), Some("Café Noël"));
        // The same file in UTF-8.
        let result = read_csv("400;café noël;10\n".as_bytes(), &contacts, AUTO).unwrap();
        assert_eq!(result.lines[0].contact_id, Some(Uuid::from_u128(4)));
    }

    #[test]
    fn vat_numbers_with_or_without_be() {
        let contacts = vec![
            ImportContact {
                id: Uuid::from_u128(1),
                name: "Zonder BE".into(),
                vat_number: Some("0123.456.749".into()),
            },
            ImportContact {
                id: Uuid::from_u128(2),
                name: "Dubbel A".into(),
                vat_number: Some("BE0987654321".into()),
            },
            ImportContact {
                id: Uuid::from_u128(3),
                name: "Dubbel B".into(),
                vat_number: Some("0987 654 321".into()),
            },
        ];
        let file = "400;BE 0123.456.749;10\n400;0123456749;10\n400;BE0987654321;10\n";
        let result = read_csv(file.as_bytes(), &contacts, AUTO).unwrap();
        assert_eq!(result.lines.len(), 2);
        assert!(
            result
                .lines
                .iter()
                .all(|l| l.contact_id == Some(Uuid::from_u128(1)))
        );
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].line, 3);
        assert!(result.errors[0].message.ends_with(CONTACT_AMBIGUOUS));
    }
}
