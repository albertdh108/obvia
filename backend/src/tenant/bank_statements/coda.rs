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

//! Reader for Belgian CODA bank statement files (Febelfin, version 2).
//!
//! A file holds one or more blocks `0 ... 9`; each statement inside runs from
//! record 1 (old balance) to record 8 (new balance). Movements are records
//! 2.1 with detail number 0000; records 2.1 with a higher detail number are
//! the details of a globalised movement and only kept as information, so no
//! amount is counted twice. Records 2.2, 2.3 and 3.x add to the movement (or
//! detail) before them. Positions below are 1-based, as in the Febelfin
//! standard.

use crate::countries::be::ogm;
use crate::tenant::invoicing_settings::dto::normalize_iban;
use bigdecimal::num_bigint::BigInt;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};

pub const CODA_LINE: &str = "A CODA-fájl hibás ebben a sorban: {0}";
pub const CODA_EMPTY: &str = "A fájl nem tartalmaz CODA-kivonatot";
pub const CODA_TOTALS: &str = "A CODA-fájl végösszegei nem egyeznek a mozgásokkal";
pub const CODA_BALANCE: &str = "A kivonat záró egyenlege nem egyezik a mozgásokkal: {0}";

/// Why a file is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodaError {
    /// Line (1-based) that is not a valid CODA record where it stands.
    Line(usize),
    /// No statement in the file.
    Empty,
    /// Record 9 does not match the movements.
    Totals,
    /// New balance is not old balance plus movements (statement number).
    Balance(i32),
}

impl CodaError {
    /// The Hungarian message (catalog key) with its value filled in.
    pub fn message(&self) -> String {
        match self {
            CodaError::Line(line) => CODA_LINE.replace("{0}", &line.to_string()),
            CodaError::Empty => CODA_EMPTY.to_string(),
            CodaError::Totals => CODA_TOTALS.to_string(),
            CodaError::Balance(sequence) => CODA_BALANCE.replace("{0}", &sequence.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodaStatement {
    /// IBAN (or old account number) of the own account, without spaces.
    pub account: String,
    pub currency: String,
    /// Number of the coded statement (record 1, positions 126-128): starts
    /// at 001 each year and goes up by one for every file, with or without
    /// movements. When a bank leaves it at zero, the paper statement number
    /// (positions 3-5) is used.
    pub sequence: i32,
    /// Year the sequence belongs to: of the creation date of the file
    /// (record 0, positions 6-11).
    pub year: i32,
    pub old_balance: BigDecimal,
    pub old_balance_date: NaiveDate,
    pub new_balance: BigDecimal,
    pub new_balance_date: NaiveDate,
    pub holder_name: String,
    pub lines: Vec<CodaLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodaLine {
    pub entry_date: NaiveDate,
    pub value_date: Option<NaiveDate>,
    /// Positive: money in; negative: money out.
    pub amount: BigDecimal,
    pub counterparty_name: String,
    pub counterparty_iban: Option<String>,
    pub counterparty_bic: Option<String>,
    pub communication: String,
    /// 12 digits, without `+++` or `/`.
    pub structured_reference: Option<String>,
    pub bank_reference: String,
    pub transaction_code: String,
    /// Globalisation details and information records, one per line.
    pub details: String,
    /// Record 2.2, positions 64-98: the customer reference, for a SEPA
    /// credit transfer the end-to-end identification.
    pub end_to_end_id: Option<String>,
}

/// Text from position `from` to `to` (1-based, inclusive).
fn field(line: &[char], from: usize, to: usize) -> String {
    line[from - 1..to].iter().collect()
}

fn trimmed(line: &[char], from: usize, to: usize) -> String {
    field(line, from, to).trim().to_string()
}

fn number(line: &[char], from: usize, to: usize, at: usize) -> Result<i64, CodaError> {
    let text = field(line, from, to);
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
        return Err(CodaError::Line(at));
    }
    text.parse().map_err(|_| CodaError::Line(at))
}

/// 15 digits with 3 decimals and a sign position (0 credit, 1 debit). The
/// third decimal must be 0: amounts are kept in cents.
fn amount(line: &[char], sign_at: usize, from: usize, at: usize) -> Result<BigDecimal, CodaError> {
    let thousandths = number(line, from, from + 14, at)?;
    if thousandths % 10 != 0 {
        return Err(CodaError::Line(at));
    }
    let value = BigDecimal::new(BigInt::from(thousandths / 10), 2);
    match line[sign_at - 1] {
        '0' => Ok(value),
        '1' => Ok(-value),
        _ => Err(CodaError::Line(at)),
    }
}

/// DDMMYY; `None` for 000000.
fn date(line: &[char], from: usize, at: usize) -> Result<Option<NaiveDate>, CodaError> {
    let text = field(line, from, from + 5);
    if text == "000000" {
        return Ok(None);
    }
    if !text.chars().all(|c| c.is_ascii_digit()) {
        return Err(CodaError::Line(at));
    }
    let day: u32 = text[0..2].parse().map_err(|_| CodaError::Line(at))?;
    let month: u32 = text[2..4].parse().map_err(|_| CodaError::Line(at))?;
    let year: i32 = text[4..6].parse().map_err(|_| CodaError::Line(at))?;
    NaiveDate::from_ymd_opt(2000 + year, month, day)
        .map(Some)
        .ok_or(CodaError::Line(at))
}

fn required_date(line: &[char], from: usize, at: usize) -> Result<NaiveDate, CodaError> {
    date(line, from, at)?.ok_or(CodaError::Line(at))
}

/// Own account and currency of a record 1.
fn account(line: &[char], start: usize) -> (String, String) {
    // `start` is the first position of the 37-character account field.
    let structure = line[1];
    let (account, currency) = if structure == '0' {
        (
            field(line, start, start + 11),
            field(line, start + 13, start + 15),
        )
    } else {
        (
            field(line, start, start + 33),
            field(line, start + 34, start + 36),
        )
    };
    let account: String = account.chars().filter(|c| !c.is_whitespace()).collect();
    (account, currency.trim().to_string())
}

/// A structured reference written in free text, such as
/// `+++090/9337/55493+++` or `***090/9337/55493***`.
fn structured_in_text(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    for start in 0..chars.len() {
        if !matches!(chars[start], '+' | '*') {
            continue;
        }
        let candidate: String = chars[start..].iter().take(20).collect();
        let marker = chars[start];
        let wanted: String = std::iter::repeat_n(marker, 3).collect();
        if candidate.len() == 20
            && candidate.starts_with(&wanted)
            && candidate.ends_with(&wanted)
            && candidate.chars().nth(6) == Some('/')
            && candidate.chars().nth(11) == Some('/')
            && let Some(digits) = ogm::digits_if_valid(&candidate)
        {
            return Some(digits);
        }
    }
    None
}

/// Collapses runs of spaces and trims.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Bytes as text: UTF-8 when valid, otherwise Latin-1 (the usual encoding).
fn decode(data: &[u8]) -> String {
    match std::str::from_utf8(data) {
        Ok(text) => text.to_string(),
        Err(_) => data.iter().map(|&b| b as char).collect(),
    }
}

struct Movement {
    sequence: i64,
    line: CodaLine,
    /// Free communication still being collected over 2.1, 2.2 and 2.3.
    free: String,
    structured: bool,
}

struct OpenStatement {
    statement: CodaStatement,
    movements: Vec<Movement>,
}

enum Target {
    None,
    Movement,
    Detail,
}

/// Movements become lines. A movement of 0.00 (some banks report
/// information this way) is no line: its text goes to the details of the
/// movement before it, or is dropped when there is none.
fn close_movements(movements: Vec<Movement>, fallback: NaiveDate) -> Vec<CodaLine> {
    let lines = movements
        .into_iter()
        .map(|m| {
            let mut line = m.line;
            if !m.structured {
                line.communication = tidy(&m.free);
                if line.structured_reference.is_none() {
                    line.structured_reference = structured_in_text(&line.communication);
                }
            }
            if line.entry_date == NaiveDate::MIN {
                line.entry_date = fallback;
            }
            line.details = line.details.trim().to_string();
            line
        })
        .collect::<Vec<_>>();
    let mut kept: Vec<CodaLine> = Vec::with_capacity(lines.len());
    for line in lines {
        if !line.amount.is_zero() {
            kept.push(line);
            continue;
        }
        let Some(previous) = kept.last_mut() else {
            continue;
        };
        let text = [
            line.counterparty_name.as_str(),
            line.counterparty_iban.as_deref().unwrap_or_default(),
            line.structured_reference.as_deref().unwrap_or_default(),
            line.communication.as_str(),
            line.details.as_str(),
        ]
        .iter()
        .filter(|t| !t.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
        if !text.is_empty() {
            if !previous.details.is_empty() {
                previous.details.push('\n');
            }
            previous.details.push_str(&tidy(&format!("0.00 {text}")));
        }
    }
    kept
}

/// Reads a CODA file. Lines shorter than 128 characters are padded with
/// spaces (some tools strip trailing spaces); longer lines are refused.
pub fn parse(data: &[u8]) -> Result<Vec<CodaStatement>, CodaError> {
    let text = decode(data);
    let mut statements = Vec::new();
    let mut open: Option<OpenStatement> = None;
    let mut in_file = false;
    let mut file_year = 0;
    let mut target = Target::None;
    // Sums of the file block being read, for record 9.
    let mut booked_debit = BigDecimal::zero();
    let mut booked_credit = BigDecimal::zero();
    let mut all_debit = BigDecimal::zero();
    let mut all_credit = BigDecimal::zero();

    for (index, raw) in text.lines().enumerate() {
        let at = index + 1;
        let raw = raw.trim_end_matches('\r');
        if raw.trim().is_empty() {
            continue;
        }
        let mut line: Vec<char> = raw.chars().collect();
        if line.len() > 128 {
            return Err(CodaError::Line(at));
        }
        line.resize(128, ' ');
        match (line[0], line[1]) {
            ('0', _) => {
                if in_file || open.is_some() || field(&line, 2, 5) != "0000" {
                    return Err(CodaError::Line(at));
                }
                in_file = true;
                file_year = required_date(&line, 6, at)?.year();
                booked_debit = BigDecimal::zero();
                booked_credit = BigDecimal::zero();
                all_debit = BigDecimal::zero();
                all_credit = BigDecimal::zero();
            }
            ('1', structure) => {
                if !in_file || open.is_some() || !('0'..='3').contains(&structure) {
                    return Err(CodaError::Line(at));
                }
                let (account, currency) = account(&line, 6);
                // Positions 3-5 may hold the paper number, a Julian date or
                // zeros (Febelfin); 126-128 is the number of the coded
                // statement, unique per year.
                let coded = field(&line, 126, 128);
                let sequence = match coded.parse::<i64>() {
                    Ok(n) if n > 0 && coded.chars().all(|c| c.is_ascii_digit()) => n,
                    _ => number(&line, 3, 5, at)?,
                };
                if sequence == 0 {
                    return Err(CodaError::Line(at));
                }
                open = Some(OpenStatement {
                    statement: CodaStatement {
                        account,
                        currency,
                        sequence: i32::try_from(sequence).map_err(|_| CodaError::Line(at))?,
                        year: file_year,
                        old_balance: amount(&line, 43, 44, at)?,
                        old_balance_date: required_date(&line, 59, at)?,
                        new_balance: BigDecimal::zero(),
                        new_balance_date: NaiveDate::MIN,
                        holder_name: trimmed(&line, 65, 90),
                        lines: Vec::new(),
                    },
                    movements: Vec::new(),
                });
                target = Target::None;
            }
            ('2', '1') => {
                let Some(current) = open.as_mut() else {
                    return Err(CodaError::Line(at));
                };
                let sequence = number(&line, 3, 6, at)?;
                let detail = number(&line, 7, 10, at)?;
                let value = amount(&line, 32, 33, at)?;
                if value < BigDecimal::zero() {
                    all_debit -= &value;
                } else {
                    all_credit += &value;
                }
                let structured = line[61] == '1';
                let communication_type = field(&line, 63, 65);
                if detail == 0 {
                    if value < BigDecimal::zero() {
                        booked_debit -= &value;
                    } else {
                        booked_credit += &value;
                    }
                    let (communication, reference) = if structured {
                        if communication_type == "101" || communication_type == "102" {
                            let digits = field(&line, 66, 77);
                            match ogm::digits_if_valid(&digits) {
                                Some(digits) => (String::new(), Some(digits)),
                                None => (tidy(&digits), None),
                            }
                        } else {
                            // Type code in 63-65, the communication from 66.
                            (tidy(&field(&line, 66, 115)), None)
                        }
                    } else {
                        (String::new(), None)
                    };
                    current.movements.push(Movement {
                        sequence,
                        line: CodaLine {
                            entry_date: date(&line, 116, at)?.unwrap_or(NaiveDate::MIN),
                            value_date: date(&line, 48, at)?,
                            amount: value,
                            counterparty_name: String::new(),
                            counterparty_iban: None,
                            counterparty_bic: None,
                            communication,
                            structured_reference: reference,
                            bank_reference: trimmed(&line, 11, 31),
                            transaction_code: trimmed(&line, 54, 61),
                            details: String::new(),
                            end_to_end_id: None,
                        },
                        free: if structured {
                            String::new()
                        } else {
                            field(&line, 63, 115)
                        },
                        structured,
                    });
                    target = Target::Movement;
                } else {
                    let Some(parent) = current
                        .movements
                        .iter_mut()
                        .rev()
                        .find(|m| m.sequence == sequence)
                    else {
                        return Err(CodaError::Line(at));
                    };
                    let communication = tidy(&field(&line, 63, 115));
                    parent
                        .line
                        .details
                        .push_str(&format!("{value} {communication}\n"));
                    target = Target::Detail;
                }
            }
            ('2', '2') => {
                let current = open.as_mut().ok_or(CodaError::Line(at))?;
                match target {
                    Target::Movement => {
                        let movement = current.movements.last_mut().ok_or(CodaError::Line(at))?;
                        if !movement.structured {
                            movement.free.push_str(&field(&line, 11, 63));
                        }
                        let bic = trimmed(&line, 99, 109);
                        if !bic.is_empty() {
                            movement.line.counterparty_bic = Some(bic);
                        }
                        let reference = trimmed(&line, 64, 98);
                        if !reference.is_empty() && reference != "NOTPROVIDED" {
                            movement.line.end_to_end_id = Some(reference);
                        }
                    }
                    Target::Detail => {
                        let movement = current.movements.last_mut().ok_or(CodaError::Line(at))?;
                        let text = tidy(&field(&line, 11, 63));
                        if !text.is_empty() {
                            movement.line.details.push_str(&format!("{text}\n"));
                        }
                    }
                    Target::None => return Err(CodaError::Line(at)),
                }
            }
            ('2', '3') => {
                let current = open.as_mut().ok_or(CodaError::Line(at))?;
                match target {
                    Target::Movement => {
                        let movement = current.movements.last_mut().ok_or(CodaError::Line(at))?;
                        let account = trimmed(&line, 11, 44);
                        if let Ok(Some(iban)) = normalize_iban(&account) {
                            movement.line.counterparty_iban = Some(iban);
                        } else if !account.is_empty() {
                            movement.line.details.push_str(&format!("{account}\n"));
                        }
                        movement.line.counterparty_name = trimmed(&line, 48, 82);
                        if !movement.structured {
                            movement.free.push_str(&field(&line, 83, 125));
                        }
                    }
                    Target::Detail => {
                        let movement = current.movements.last_mut().ok_or(CodaError::Line(at))?;
                        let text = tidy(&format!(
                            "{} {}",
                            field(&line, 48, 82),
                            field(&line, 83, 125)
                        ));
                        if !text.is_empty() {
                            movement.line.details.push_str(&format!("{text}\n"));
                        }
                    }
                    Target::None => return Err(CodaError::Line(at)),
                }
            }
            ('3', kind @ ('1' | '2' | '3')) => {
                let current = open.as_mut().ok_or(CodaError::Line(at))?;
                let movement = current.movements.last_mut().ok_or(CodaError::Line(at))?;
                let text = match kind {
                    '1' => tidy(&field(&line, 41, 113)),
                    '2' => tidy(&field(&line, 11, 115)),
                    _ => tidy(&field(&line, 11, 100)),
                };
                if !text.is_empty() {
                    movement.line.details.push_str(&format!("{text}\n"));
                }
            }
            ('4', _) => {
                // Free communication of the bank: not part of a movement.
                if open.is_none() {
                    return Err(CodaError::Line(at));
                }
            }
            ('8', _) => {
                let Some(current) = open.take() else {
                    return Err(CodaError::Line(at));
                };
                let mut statement = current.statement;
                statement.new_balance = amount(&line, 42, 43, at)?;
                statement.new_balance_date = required_date(&line, 58, at)?;
                statement.lines = close_movements(current.movements, statement.new_balance_date);
                let sum = statement
                    .lines
                    .iter()
                    .fold(BigDecimal::zero(), |sum, l| sum + &l.amount);
                if &statement.old_balance + sum != statement.new_balance {
                    return Err(CodaError::Balance(statement.sequence));
                }
                statements.push(statement);
                target = Target::None;
            }
            ('9', _) => {
                if !in_file || open.is_some() {
                    return Err(CodaError::Line(at));
                }
                let debit = amount_unsigned(&line, 23, at)?;
                let credit = amount_unsigned(&line, 38, at)?;
                let booked = debit == booked_debit && credit == booked_credit;
                let all = debit == all_debit && credit == all_credit;
                if !booked && !all {
                    return Err(CodaError::Totals);
                }
                in_file = false;
            }
            _ => return Err(CodaError::Line(at)),
        }
    }
    if in_file || open.is_some() {
        return Err(CodaError::Line(text.lines().count()));
    }
    if statements.is_empty() {
        return Err(CodaError::Empty);
    }
    Ok(statements)
}

fn amount_unsigned(line: &[char], from: usize, at: usize) -> Result<BigDecimal, CodaError> {
    let thousandths = number(line, from, from + 14, at)?;
    if thousandths % 10 != 0 {
        return Err(CodaError::Line(at));
    }
    Ok(BigDecimal::new(BigInt::from(thousandths / 10), 2))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::str::FromStr;

    /// Puts `parts` (1-based start position, text) in a 128-character line.
    fn record(parts: &[(usize, &str)]) -> String {
        let mut line = vec![' '; 128];
        for (start, text) in parts {
            for (i, c) in text.chars().enumerate() {
                line[start - 1 + i] = c;
            }
        }
        line.into_iter().collect()
    }

    fn amount15(cents: i64) -> String {
        format!("{:015}", cents.abs() * 10)
    }

    fn sign(cents: i64) -> &'static str {
        if cents < 0 { "1" } else { "0" }
    }

    pub const OWN_IBAN: &str = "BE21001234567803";
    pub const SUPPLIER_IBAN: &str = "BE95735000123458";
    pub const CUSTOMER_IBAN: &str = "BE57063000000035";

    pub fn header() -> String {
        record(&[
            (1, "00000"),
            (6, "150127"),
            (12, "001"),
            (15, "05"),
            (128, "2"),
        ])
    }

    pub fn old_balance(sequence: i32, cents: i64, date: &str) -> String {
        record(&[
            (1, "12"),
            (3, &format!("{sequence:03}")),
            (6, OWN_IBAN),
            (40, "EUR"),
            (43, sign(cents)),
            (44, &amount15(cents)),
            (59, date),
            (65, "Proefbedrijf BV"),
            (126, &format!("{sequence:03}")),
        ])
    }

    /// Record 2.1 with free (`structured` false) or structured communication.
    pub fn movement(
        sequence: i32,
        detail: i32,
        cents: i64,
        communication: &str,
        structured: bool,
        date: &str,
    ) -> String {
        let mut parts = vec![
            (1, "21".to_string()),
            (3, format!("{sequence:04}")),
            (7, format!("{detail:04}")),
            (11, format!("REF{sequence:04}{detail:04}")),
            (32, sign(cents).to_string()),
            (33, amount15(cents)),
            (48, date.to_string()),
            (54, "00150000".to_string()),
            (116, date.to_string()),
            (122, "001".to_string()),
            (126, "1".to_string()),
        ];
        if structured {
            parts.push((62, "1".to_string()));
            parts.push((63, format!("101{communication}")));
        } else {
            parts.push((62, "0".to_string()));
            parts.push((63, communication.to_string()));
        }
        let parts: Vec<(usize, &str)> = parts.iter().map(|(p, t)| (*p, t.as_str())).collect();
        record(&parts)
    }

    pub fn movement_2(sequence: i32, detail: i32, communication: &str, bic: &str) -> String {
        record(&[
            (1, "22"),
            (3, &format!("{sequence:04}")),
            (7, &format!("{detail:04}")),
            (11, communication),
            (99, bic),
            (126, "1"),
        ])
    }

    pub fn movement_3(sequence: i32, detail: i32, iban: &str, name: &str, more: &str) -> String {
        record(&[
            (1, "23"),
            (3, &format!("{sequence:04}")),
            (7, &format!("{detail:04}")),
            (11, iban),
            (45, "EUR"),
            (48, name),
            (83, more),
            (126, "0"),
        ])
    }

    pub fn new_balance(sequence: i32, cents: i64, date: &str) -> String {
        record(&[
            (1, "8"),
            (2, &format!("{sequence:03}")),
            (5, OWN_IBAN),
            (39, "EUR"),
            (42, sign(cents)),
            (43, &amount15(cents)),
            (58, date),
        ])
    }

    pub fn trailer(count: usize, debit_cents: i64, credit_cents: i64) -> String {
        record(&[
            (1, "9"),
            (17, &format!("{count:06}")),
            (23, &amount15(debit_cents)),
            (38, &amount15(credit_cents)),
            (128, "2"),
        ])
    }

    /// One statement: a customer pays an invoice with a structured
    /// reference, the company pays a supplier, the bank takes a fee.
    pub fn sample(structured: &str) -> String {
        [
            header(),
            old_balance(1, 100_000, "140127"),
            movement(1, 0, 36_300, structured, true, "150127"),
            movement_2(1, 0, "", "GEBABEBB"),
            movement_3(1, 0, CUSTOMER_IBAN, "Klant Proef", ""),
            movement(2, 0, -18_150, "Factuur F-2027-0042", false, "150127"),
            movement_3(2, 0, SUPPLIER_IBAN, "Proefleverancier NV", " betaling"),
            movement(3, 0, -250, "Kosten rekening", false, "150127"),
            new_balance(1, 117_900, "150127"),
            trailer(7, 18_400, 36_300),
        ]
        .join("\r\n")
    }

    fn money(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn reads_a_statement_with_structured_and_free_communication() {
        let statements = parse(sample("090933755493").as_bytes()).unwrap();
        assert_eq!(statements.len(), 1);
        let s = &statements[0];
        assert_eq!(s.account, OWN_IBAN);
        assert_eq!(s.currency, "EUR");
        assert_eq!(s.sequence, 1);
        assert_eq!(s.old_balance, money("1000.00"));
        assert_eq!(s.new_balance, money("1179.00"));
        assert_eq!(
            s.old_balance_date,
            NaiveDate::from_ymd_opt(2027, 1, 14).unwrap()
        );
        assert_eq!(
            s.new_balance_date,
            NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
        );
        assert_eq!(s.holder_name, "Proefbedrijf BV");
        assert_eq!(s.lines.len(), 3);

        let paid = &s.lines[0];
        assert_eq!(paid.amount, money("363.00"));
        assert_eq!(paid.structured_reference.as_deref(), Some("090933755493"));
        assert_eq!(paid.communication, "");
        assert_eq!(paid.counterparty_iban.as_deref(), Some(CUSTOMER_IBAN));
        assert_eq!(paid.counterparty_bic.as_deref(), Some("GEBABEBB"));
        assert_eq!(paid.counterparty_name, "Klant Proef");
        assert_eq!(paid.bank_reference, "REF00010000");
        assert_eq!(paid.transaction_code, "00150000");

        let out = &s.lines[1];
        assert_eq!(out.amount, money("-181.50"));
        assert_eq!(out.communication, "Factuur F-2027-0042 betaling");
        assert_eq!(out.structured_reference, None);
        assert_eq!(out.counterparty_iban.as_deref(), Some(SUPPLIER_IBAN));

        let fee = &s.lines[2];
        assert_eq!(fee.amount, money("-2.50"));
        assert_eq!(fee.counterparty_iban, None);
    }

    /// Record 2.2, positions 64-98: the end-to-end identification of an
    /// outgoing SEPA credit transfer (a payment's reference).
    #[test]
    fn reads_the_end_to_end_identification() {
        let file = [
            header(),
            old_balance(1, 100_000, "140127"),
            movement(1, 0, -18_150, "Factuur F-2027-0042", false, "150127"),
            record(&[
                (1, "22"),
                (3, "0001"),
                (7, "0000"),
                (64, "PAY/2027/00001"),
                (99, "GEBABEBB"),
                (126, "1"),
            ]),
            movement_3(1, 0, SUPPLIER_IBAN, "Proefleverancier NV", ""),
            movement(2, 0, -250, "Kosten", false, "150127"),
            record(&[
                (1, "22"),
                (3, "0002"),
                (7, "0000"),
                (64, "NOTPROVIDED"),
                (126, "0"),
            ]),
            new_balance(1, 81_600, "150127"),
            trailer(7, 18_400, 0),
        ]
        .join("\r\n");
        let statements = parse(file.as_bytes()).unwrap();
        let lines = &statements[0].lines;
        assert_eq!(lines[0].end_to_end_id.as_deref(), Some("PAY/2027/00001"));
        assert_eq!(lines[0].counterparty_bic.as_deref(), Some("GEBABEBB"));
        assert_eq!(lines[1].end_to_end_id, None);
    }

    #[test]
    fn reads_several_statements_and_files() {
        let one = [
            old_balance(1, 0, "140127"),
            movement(1, 0, 1_000, "a", false, "140127"),
            new_balance(1, 1_000, "140127"),
            old_balance(2, 1_000, "140127"),
            movement(1, 0, -500, "b", false, "150127"),
            new_balance(2, 500, "150127"),
        ]
        .join("\n");
        let file = format!(
            "{}\n{one}\n{}\n{}",
            header(),
            trailer(6, 500, 1_000),
            sample("090933755493")
        );
        let statements = parse(file.as_bytes()).unwrap();
        assert_eq!(
            statements.iter().map(|s| s.sequence).collect::<Vec<_>>(),
            vec![1, 2, 1]
        );
        assert_eq!(statements[1].lines[0].amount, money("-5.00"));
    }

    #[test]
    fn globalisation_details_are_information_only() {
        let file = [
            header(),
            old_balance(3, 0, "140127"),
            movement(1, 0, -3_000, "Verzamelbetaling", false, "150127"),
            movement(1, 1, -1_000, "Loon A", false, "150127"),
            movement_3(1, 1, SUPPLIER_IBAN, "Werknemer A", ""),
            movement(1, 2, -2_000, "Loon B", false, "150127"),
            new_balance(3, -3_000, "150127"),
            trailer(6, 3_000, 0),
        ]
        .join("\n");
        let statements = parse(file.as_bytes()).unwrap();
        let lines = &statements[0].lines;
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].amount, money("-30.00"));
        assert!(lines[0].details.contains("Loon A"));
        assert!(lines[0].details.contains("Werknemer A"));
        assert!(lines[0].details.contains("Loon B"));
        assert_eq!(statements[0].new_balance, money("-30.00"));
    }

    #[test]
    fn trailer_with_the_detail_amounts_is_accepted_too() {
        let file = [
            header(),
            old_balance(3, 0, "140127"),
            movement(1, 0, -3_000, "Verzamelbetaling", false, "150127"),
            movement(1, 1, -1_000, "Loon A", false, "150127"),
            movement(1, 2, -2_000, "Loon B", false, "150127"),
            new_balance(3, -3_000, "150127"),
            trailer(5, 6_000, 0),
        ]
        .join("\n");
        assert!(parse(file.as_bytes()).is_ok());
    }

    #[test]
    fn structured_reference_in_free_text_is_found() {
        let file = [
            header(),
            old_balance(1, 0, "140127"),
            movement(1, 0, 36_300, "+++090/9337/55493+++", false, "150127"),
            new_balance(1, 36_300, "150127"),
            trailer(3, 0, 36_300),
        ]
        .join("\n");
        let statements = parse(file.as_bytes()).unwrap();
        assert_eq!(
            statements[0].lines[0].structured_reference.as_deref(),
            Some("090933755493")
        );
    }

    #[test]
    fn invalid_structured_reference_is_kept_as_text() {
        let statements = parse(sample("090933755400").as_bytes()).unwrap();
        assert_eq!(statements[0].lines[0].structured_reference, None);
        assert_eq!(statements[0].lines[0].communication, "090933755400");
    }

    #[test]
    fn refuses_a_wrong_balance() {
        let file = sample("090933755493").replace(
            &new_balance(1, 117_900, "150127"),
            &new_balance(1, 117_901, "150127"),
        );
        assert_eq!(parse(file.as_bytes()), Err(CodaError::Balance(1)));
    }

    #[test]
    fn refuses_wrong_totals() {
        let file = sample("090933755493")
            .replace(&trailer(7, 18_400, 36_300), &trailer(7, 18_400, 36_301));
        assert_eq!(parse(file.as_bytes()), Err(CodaError::Totals));
    }

    #[test]
    fn refuses_a_long_line_and_unknown_records() {
        let long = sample("090933755493").replacen("\r\n", " x\r\n", 1);
        assert_eq!(parse(long.as_bytes()), Err(CodaError::Line(1)));
        let unknown = format!("{}\n{}", header(), record(&[(1, "7")]));
        assert_eq!(parse(unknown.as_bytes()), Err(CodaError::Line(2)));
    }

    #[test]
    fn refuses_a_movement_outside_a_statement_and_an_open_end() {
        let file = [header(), movement(1, 0, 100, "x", false, "150127")].join("\n");
        assert_eq!(parse(file.as_bytes()), Err(CodaError::Line(2)));
        let file = [header(), old_balance(1, 0, "140127")].join("\n");
        assert_eq!(parse(file.as_bytes()), Err(CodaError::Line(2)));
    }

    #[test]
    fn refuses_an_empty_file_and_a_third_decimal() {
        assert_eq!(parse(b""), Err(CodaError::Empty));
        let file = sample("090933755493").replace(&amount15(36_300), &format!("{:015}", 363_001));
        assert!(matches!(parse(file.as_bytes()), Err(CodaError::Line(_))));
    }

    #[test]
    fn pads_short_lines_and_reads_latin1() {
        let mut file: Vec<u8> = sample("090933755493")
            .split("\r\n")
            .map(|l| l.trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
            .into_bytes();
        // "Klant Proef" -> "Klänt Proef" in Latin-1.
        let at = file.windows(5).position(|w| w == b"Klant").unwrap();
        file[at + 2] = 0xE4;
        let statements = parse(&file).unwrap();
        assert_eq!(statements[0].lines[0].counterparty_name, "Klänt Proef");
    }

    #[test]
    fn checks_structured_digits() {
        assert_eq!(
            ogm::digits_if_valid("090/9337/55493").as_deref(),
            Some("090933755493")
        );
        assert_eq!(
            ogm::digits_if_valid("000000009797").as_deref(),
            Some("000000009797")
        );
        assert_eq!(ogm::digits_if_valid("090933755494"), None);
        assert_eq!(ogm::digits_if_valid("12345"), None);
    }

    fn file(records: &[String], debit: i64, credit: i64) -> String {
        let mut all = vec![header()];
        all.extend_from_slice(records);
        all.push(trailer(records.len(), debit, credit));
        all.join("\n")
    }

    #[test]
    fn a_zero_movement_goes_to_the_details_of_the_previous_line() {
        let text = file(
            &[
                old_balance(1, 0, "140127"),
                movement(1, 0, 1_000, "Betaling", false, "150127"),
                movement(2, 0, 0, "Kaartinfo 1234", false, "150127"),
                movement(3, 0, -200, "Kosten", false, "150127"),
                new_balance(1, 800, "150127"),
            ],
            200,
            1_000,
        );
        let s = &parse(text.as_bytes()).unwrap()[0];
        assert_eq!(s.lines.len(), 2);
        assert_eq!(s.lines[0].details, "0.00 Kaartinfo 1234");
        assert_eq!(s.lines[1].amount, money("-2.00"));
        // A zero movement first in the statement is dropped.
        let text = file(
            &[
                old_balance(1, 0, "140127"),
                movement(1, 0, 0, "Info", false, "150127"),
                new_balance(1, 0, "150127"),
            ],
            0,
            0,
        );
        assert!(parse(text.as_bytes()).unwrap()[0].lines.is_empty());
    }

    #[test]
    fn the_coded_statement_number_is_the_sequence() {
        // Paper number 42 in 3-5, coded number 7 in 126-128: 7 counts.
        let mut first = old_balance(7, 0, "140127");
        first.replace_range(2..5, "042");
        let text = file(&[first, new_balance(42, 0, "150127")], 0, 0);
        let s = &parse(text.as_bytes()).unwrap()[0];
        assert_eq!((s.year, s.sequence), (2027, 7));
        // Zeros in 126-128: the paper number.
        let mut first = old_balance(5, 0, "140127");
        first.replace_range(125..128, "000");
        let text = file(&[first.clone(), new_balance(5, 0, "150127")], 0, 0);
        assert_eq!(parse(text.as_bytes()).unwrap()[0].sequence, 5);
        // Both zero: refused.
        first.replace_range(2..5, "000");
        let text = file(&[first, new_balance(0, 0, "150127")], 0, 0);
        assert_eq!(parse(text.as_bytes()), Err(CodaError::Line(2)));
    }

    #[test]
    fn structured_communication_other_than_101_drops_its_type() {
        let mut line = movement(1, 0, 1_000, "", true, "150127");
        line.replace_range(62..115, &format!("{:<53}", "107Domiciliering 12345"));
        let text = file(
            &[
                old_balance(1, 0, "140127"),
                line,
                new_balance(1, 1_000, "150127"),
            ],
            0,
            1_000,
        );
        let l = &parse(text.as_bytes()).unwrap()[0].lines[0];
        assert_eq!(l.communication, "Domiciliering 12345");
        assert_eq!(l.structured_reference, None);
    }

    #[test]
    fn error_messages_carry_their_value() {
        assert_eq!(
            CodaError::Line(4).message(),
            "A CODA-fájl hibás ebben a sorban: 4"
        );
        assert_eq!(
            CodaError::Balance(2).message(),
            "A kivonat záró egyenlege nem egyezik a mozgásokkal: 2"
        );
    }
}
