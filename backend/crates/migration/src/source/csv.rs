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

//! CSV files, read as a stream (never the whole file in memory): the
//! separator is found on the first line, text is UTF-8 (with or without
//! byte order mark) or, when a field is not valid UTF-8, Windows-1252 (as
//! Excel writes CSV on Windows).

use crate::messages::{FILE_EMPTY, FILE_UNREADABLE, TOO_MANY_ROWS};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// The separator of a file: the one of `;`, `,`, tab and `|` that occurs
/// most often outside quotes on the first line; `,` when none does.
pub fn detect_separator(first_line: &str) -> u8 {
    let mut counts = [(b';', 0usize), (b',', 0), (b'\t', 0), (b'|', 0)];
    let mut quoted = false;
    for c in first_line.bytes() {
        if c == b'"' {
            quoted = !quoted;
        } else if !quoted && let Some(slot) = counts.iter_mut().find(|(s, _)| *s == c) {
            slot.1 += 1;
        }
    }
    counts
        .iter()
        .filter(|(_, n)| *n > 0)
        .max_by_key(|(_, n)| *n)
        .map(|(s, _)| *s)
        .unwrap_or(b',')
}

/// A field as text: UTF-8 when it is, else Windows-1252.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// The first line of a file, decoded.
pub fn first_line(path: &Path) -> std::io::Result<String> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut line = Vec::new();
    reader.read_until(b'\n', &mut line)?;
    Ok(decode(&line))
}

fn reader(path: &Path, separator: u8) -> std::io::Result<::csv::Reader<File>> {
    Ok(::csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .flexible(true)
        .from_reader(File::open(path)?))
}

/// What the upload shows of a file: its columns, the first rows and how
/// many data rows it has.
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    pub columns: Vec<String>,
    pub preview: Vec<Vec<String>>,
    pub rows: u64,
}

/// Reads the whole file once, keeping only the header and `preview` rows;
/// refuses a file with more than `max_rows` data rows.
pub fn scan(
    path: &Path,
    separator: u8,
    header: bool,
    preview: usize,
    max_rows: u64,
) -> Result<Scan, &'static str> {
    let mut reader = reader(path, separator).map_err(|_| FILE_UNREADABLE)?;
    let mut record = ::csv::ByteRecord::new();
    let mut columns = Vec::new();
    let mut shown = Vec::new();
    let mut rows = 0u64;
    let mut first = true;
    loop {
        match reader.read_byte_record(&mut record) {
            Ok(false) => break,
            Ok(true) => {}
            Err(_) => return Err(FILE_UNREADABLE),
        }
        let fields: Vec<String> = record.iter().map(decode).collect();
        if fields.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        if first && header {
            columns = fields.iter().map(|f| f.trim().to_string()).collect();
            first = false;
            continue;
        }
        first = false;
        rows += 1;
        if rows > max_rows {
            return Err(TOO_MANY_ROWS);
        }
        if shown.len() < preview {
            shown.push(fields);
        }
    }
    if !header {
        let width = shown.iter().map(Vec::len).max().unwrap_or(0);
        columns = (1..=width).map(|i| format!("#{i}")).collect();
    }
    if columns.is_empty() && rows == 0 {
        return Err(FILE_EMPTY);
    }
    Ok(Scan {
        columns,
        preview: shown,
        rows,
    })
}

/// The data rows of a file with their number (1 = the first data row),
/// as a stream; empty lines are skipped.
pub struct Rows {
    reader: ::csv::Reader<File>,
    record: ::csv::ByteRecord,
    skip_header: bool,
    number: usize,
}

pub fn rows(path: &Path, separator: u8, header: bool) -> std::io::Result<Rows> {
    Ok(Rows {
        reader: reader(path, separator)?,
        record: ::csv::ByteRecord::new(),
        skip_header: header,
        number: 0,
    })
}

impl Iterator for Rows {
    type Item = Result<(usize, Vec<String>), &'static str>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.reader.read_byte_record(&mut self.record) {
                Ok(false) => return None,
                Ok(true) => {}
                Err(_) => return Some(Err(FILE_UNREADABLE)),
            }
            let fields: Vec<String> = self.record.iter().map(decode).collect();
            if fields.iter().all(|f| f.trim().is_empty()) {
                continue;
            }
            if self.skip_header {
                self.skip_header = false;
                continue;
            }
            self.number += 1;
            return Some(Ok((self.number, fields)));
        }
    }
}

/// Writes rows as CSV (comma, quoted where needed): the file of an XLSX
/// upload and of a fetch from Odoo.
pub struct Writer {
    inner: ::csv::Writer<File>,
}

impl Writer {
    pub fn create(path: &Path) -> std::io::Result<Self> {
        Ok(Writer {
            inner: ::csv::WriterBuilder::new()
                .flexible(true)
                .from_writer(File::create(path)?),
        })
    }

    pub fn row<I, S>(&mut self, fields: I) -> std::io::Result<()>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<[u8]>,
    {
        self.inner
            .write_record(fields)
            .map_err(std::io::Error::other)
    }

    pub fn finish(mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::io::Write;

    #[test]
    fn the_separator_of_the_first_line() {
        assert_eq!(detect_separator("naam;btw;stad"), b';');
        assert_eq!(detect_separator("name,vat"), b',');
        assert_eq!(detect_separator("\"a;b\",c,d"), b',');
        assert_eq!(detect_separator("a\tb"), b'\t');
        assert_eq!(detect_separator("alone"), b',');
    }

    #[test]
    fn windows_1252_and_bom() {
        assert_eq!(decode(b"\xef\xbb\xbfnaam"), "naam");
        assert_eq!(
            decode("Zonnebloem caf\u{e9}".as_bytes()),
            "Zonnebloem caf\u{e9}"
        );
        assert_eq!(decode(b"caf\xe9"), "caf\u{e9}");
    }

    #[test]
    fn scan_and_rows_skip_empty_lines() {
        let dir = std::env::temp_dir().join(format!("obvia-csv-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.csv");
        let mut f = File::create(&path).unwrap();
        f.write_all("\u{feff}naam;btw\nTulp NV;BE0000000097\n\n;\n\"Iris; BV\";\n".as_bytes())
            .unwrap();
        drop(f);
        let scan = scan(&path, b';', true, 10, 100).unwrap();
        assert_eq!(scan.columns, vec!["naam", "btw"]);
        assert_eq!(scan.rows, 2);
        assert_eq!(scan.preview[1], vec!["Iris; BV".to_string(), String::new()]);
        let all: Vec<_> = rows(&path, b';', true)
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].0, 2);
        assert_eq!(super::scan(&path, b';', true, 10, 1), Err(TOO_MANY_ROWS));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
