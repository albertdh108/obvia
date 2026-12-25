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

//! The first worksheet of an XLSX workbook (Office Open XML, ECMA-376),
//! turned into a CSV file as a stream: the sheet is read tag by tag from
//! the ZIP, never as a whole document. Shared strings are kept in memory,
//! within a limit. Values are written as stored: numbers with a `.`,
//! dates as Excel's serial numbers (the import reads those in date
//! columns), yes/no as `1`/`0`.

use crate::messages::{FILE_UNREADABLE, TOO_MANY_ROWS, XLSX_TOO_LARGE};
use crate::source::csv::Writer;
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::Path;

/// The most bytes the shared strings may have once unpacked.
const MAX_SHARED_STRINGS: u64 = 32 * 1024 * 1024;
/// The most bytes the worksheet XML may have once unpacked: a ZIP bomb
/// stops here. The sheet XML is some eight times its CSV (tags around
/// every cell), so this is about the CSV limit of a default server
/// (`[migration] max_file_mb`, 50); the CSV written is also held to that
/// limit (`to_csv`).
const MAX_SHEET: u64 = 400 * 1024 * 1024;
/// The most bytes of one XML token (a tag with its attributes, or a text).
const MAX_TOKEN: u64 = 256 * 1024;
/// The most bytes of one cell's value (Excel: 32,767 characters).
const MAX_CELL: usize = 128 * 1024;
/// The most bytes of one row's values.
const MAX_ROW: usize = 1024 * 1024;
/// Excel's widest sheet.
const MAX_COLUMNS: usize = 16_384;

/// A limit was reached: the workbook is refused, never cut.
fn too_large() -> std::io::Error {
    std::io::Error::new(ErrorKind::FileTooLarge, XLSX_TOO_LARGE)
}

fn io_problem(e: std::io::Error) -> &'static str {
    if e.kind() == ErrorKind::FileTooLarge {
        XLSX_TOO_LARGE
    } else {
        FILE_UNREADABLE
    }
}

/// A reader that fails, instead of ending, past `left` bytes.
struct Capped<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(too_large());
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// One piece of XML.
#[derive(Debug, PartialEq)]
enum Event {
    Start {
        name: String,
        attrs: String,
        empty: bool,
    },
    End {
        name: String,
    },
    Text(String),
}

/// A pull reader of the few XML shapes a workbook uses.
struct Pull<R: BufRead> {
    reader: R,
    pending: Option<Event>,
    buf: Vec<u8>,
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// XML entities in a text or an attribute.
fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") => u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32),
            _ if entity.starts_with('#') => entity[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The value of an attribute (`name="value"` or `name='value'`).
fn attr(attrs: &str, name: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some(i) = rest.find(name) {
        let before_ok = i == 0 || rest.as_bytes()[i - 1].is_ascii_whitespace();
        let after = &rest[i + name.len()..];
        let after_trim = after.trim_start();
        if before_ok && let Some(eq) = after_trim.strip_prefix('=') {
            let eq = eq.trim_start();
            let quote = eq.chars().next()?;
            if quote == '"' || quote == '\'' {
                let body = &eq[1..];
                let end = body.find(quote)?;
                return Some(unescape(&body[..end]));
            }
        }
        rest = &rest[i + name.len()..];
    }
    None
}

impl<R: BufRead> Pull<R> {
    fn new(reader: R) -> Self {
        Pull {
            reader,
            pending: None,
            buf: Vec::new(),
        }
    }

    /// Reads up to and with `delimiter`, at most `MAX_TOKEN` bytes.
    fn token(&mut self, delimiter: u8) -> std::io::Result<usize> {
        self.buf.clear();
        let n = (&mut self.reader)
            .take(MAX_TOKEN + 1)
            .read_until(delimiter, &mut self.buf)?;
        if n as u64 > MAX_TOKEN {
            return Err(too_large());
        }
        Ok(n)
    }

    fn next(&mut self) -> std::io::Result<Option<Event>> {
        if let Some(event) = self.pending.take() {
            return Ok(Some(event));
        }
        loop {
            let n = self.token(b'<')?;
            if n == 0 {
                return Ok(None);
            }
            let ended = self.buf.last() == Some(&b'<');
            let text_len = if ended {
                self.buf.len() - 1
            } else {
                self.buf.len()
            };
            let text = String::from_utf8_lossy(&self.buf[..text_len]).into_owned();
            if !ended {
                return Ok((!text.is_empty()).then(|| Event::Text(unescape(&text))));
            }
            self.token(b'>')?;
            let raw = String::from_utf8_lossy(&self.buf).into_owned();
            let raw = raw.trim_end_matches('>');
            let tag = if raw.starts_with('?') || raw.starts_with('!') {
                None
            } else if let Some(name) = raw.strip_prefix('/') {
                Some(Event::End {
                    name: local(name.trim()).to_string(),
                })
            } else {
                let empty = raw.ends_with('/');
                let raw = raw.trim_end_matches('/');
                let (name, attrs) = raw
                    .split_once(|c: char| c.is_ascii_whitespace())
                    .unwrap_or((raw, ""));
                Some(Event::Start {
                    name: local(name).to_string(),
                    attrs: attrs.to_string(),
                    empty,
                })
            };
            match (text.is_empty(), tag) {
                (true, Some(tag)) => return Ok(Some(tag)),
                (true, None) => continue,
                (false, tag) => {
                    self.pending = tag;
                    return Ok(Some(Event::Text(unescape(&text))));
                }
            }
        }
    }
}

fn entry_text(
    archive: &mut zip::ZipArchive<File>,
    name: &str,
    limit: u64,
) -> Result<Option<String>, &'static str> {
    let Ok(file) = archive.by_name(name) else {
        return Ok(None);
    };
    if file.size() > limit {
        return Err(XLSX_TOO_LARGE);
    }
    let mut text = String::new();
    file.take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| FILE_UNREADABLE)?;
    if text.len() as u64 > limit {
        return Err(XLSX_TOO_LARGE);
    }
    Ok(Some(text))
}

/// The path in the ZIP of the first worksheet of the workbook.
fn first_sheet(archive: &mut zip::ZipArchive<File>) -> Result<String, &'static str> {
    let fallback = "xl/worksheets/sheet1.xml".to_string();
    let Some(workbook) = entry_text(archive, "xl/workbook.xml", 16 * 1024 * 1024)? else {
        return Err(FILE_UNREADABLE);
    };
    let mut pull = Pull::new(workbook.as_bytes());
    let mut rid = None;
    while let Some(event) = pull.next().map_err(io_problem)? {
        if let Event::Start { name, attrs, .. } = event
            && name == "sheet"
        {
            rid = attr(&attrs, "r:id").or_else(|| attr(&attrs, "id"));
            break;
        }
    }
    let Some(rid) = rid else { return Ok(fallback) };
    let Some(rels) = entry_text(archive, "xl/_rels/workbook.xml.rels", 16 * 1024 * 1024)? else {
        return Ok(fallback);
    };
    let mut pull = Pull::new(rels.as_bytes());
    while let Some(event) = pull.next().map_err(io_problem)? {
        if let Event::Start { name, attrs, .. } = event
            && name == "Relationship"
            && attr(&attrs, "Id").as_deref() == Some(rid.as_str())
            && let Some(target) = attr(&attrs, "Target")
        {
            return Ok(match target.strip_prefix('/') {
                Some(absolute) => absolute.to_string(),
                None => format!("xl/{target}"),
            });
        }
    }
    Ok(fallback)
}

fn shared_strings(archive: &mut zip::ZipArchive<File>) -> Result<Vec<String>, &'static str> {
    let Some(text) = entry_text(archive, "xl/sharedStrings.xml", MAX_SHARED_STRINGS)? else {
        return Ok(Vec::new());
    };
    let mut pull = Pull::new(text.as_bytes());
    let mut strings = Vec::new();
    let (mut current, mut in_t, mut in_phonetic) = (String::new(), false, false);
    while let Some(event) = pull.next().map_err(io_problem)? {
        match event {
            Event::Start { name, empty, .. } => match name.as_str() {
                "si" if empty => strings.push(String::new()),
                "si" => current.clear(),
                "t" if !empty => in_t = true,
                "rPh" if !empty => in_phonetic = true,
                _ => {}
            },
            Event::End { name } => match name.as_str() {
                "si" => strings.push(std::mem::take(&mut current)),
                "t" => in_t = false,
                "rPh" => in_phonetic = false,
                _ => {}
            },
            Event::Text(text) if in_t && !in_phonetic => current.push_str(&text),
            Event::Text(_) => {}
        }
    }
    Ok(strings)
}

/// The column index (0-based) of a cell reference such as `AB12`.
fn column_of(reference: &str) -> Option<usize> {
    let letters: String = reference
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    if letters.is_empty() {
        return None;
    }
    Some(
        letters
            .to_ascii_uppercase()
            .bytes()
            .fold(0usize, |n, b| n * 26 + (b - b'A' + 1) as usize)
            - 1,
    )
}

/// Writes the first worksheet of `xlsx` to `csv`; returns the number of
/// rows written (the header included). Refuses more than `max_rows` rows,
/// a CSV of more than `max_bytes`, and a sheet, token, cell or row past
/// its limit (above): an error, never a cut file.
pub fn to_csv(xlsx: &Path, csv: &Path, max_rows: u64, max_bytes: u64) -> Result<u64, &'static str> {
    let file = File::open(xlsx).map_err(|_| FILE_UNREADABLE)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| FILE_UNREADABLE)?;
    let sheet = first_sheet(&mut archive)?;
    let strings = shared_strings(&mut archive)?;
    let entry = archive.by_name(&sheet).map_err(|_| FILE_UNREADABLE)?;
    if entry.size() > MAX_SHEET {
        return Err(XLSX_TOO_LARGE);
    }
    let mut pull = Pull::new(BufReader::new(Capped {
        inner: entry,
        left: MAX_SHEET,
    }));
    let mut writer = Writer::create(csv).map_err(|_| FILE_UNREADABLE)?;
    let mut csv_bytes = 0u64;
    let mut rows = 0u64;
    let mut row: Vec<String> = Vec::new();
    let mut cell: Option<(usize, String)> = None;
    let mut value = String::new();
    let (mut in_v, mut in_t, mut in_f) = (false, false, false);
    while let Some(event) = pull.next().map_err(io_problem)? {
        match event {
            Event::Start { name, attrs, empty } => match name.as_str() {
                "row" => {
                    row.clear();
                    if empty {
                        rows += write_row(
                            &mut writer,
                            &mut row,
                            rows,
                            max_rows,
                            &mut csv_bytes,
                            max_bytes,
                        )?;
                    }
                }
                "c" => {
                    let index = attr(&attrs, "r")
                        .as_deref()
                        .and_then(column_of)
                        .unwrap_or(row.len());
                    let kind = attr(&attrs, "t").unwrap_or_default();
                    value.clear();
                    if empty {
                        place(&mut row, index, String::new())?;
                    } else {
                        cell = Some((index, kind));
                    }
                }
                "v" if !empty => in_v = true,
                "t" if !empty => in_t = true,
                "f" if !empty => in_f = true,
                _ => {}
            },
            Event::End { name } => match name.as_str() {
                "v" => in_v = false,
                "t" => in_t = false,
                "f" => in_f = false,
                "c" => {
                    if let Some((index, kind)) = cell.take() {
                        let text = match kind.as_str() {
                            "s" => value
                                .trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|i| strings.get(i).cloned())
                                .unwrap_or_default(),
                            _ => std::mem::take(&mut value),
                        };
                        place(&mut row, index, text)?;
                    }
                    value.clear();
                }
                "row" => {
                    rows += write_row(
                        &mut writer,
                        &mut row,
                        rows,
                        max_rows,
                        &mut csv_bytes,
                        max_bytes,
                    )?;
                }
                _ => {}
            },
            Event::Text(text) => {
                if cell.is_some() && !in_f && (in_v || in_t) {
                    if value.len() + text.len() > MAX_CELL {
                        return Err(XLSX_TOO_LARGE);
                    }
                    value.push_str(&text);
                }
            }
        }
    }
    writer.finish().map_err(|_| FILE_UNREADABLE)?;
    Ok(rows)
}

fn place(row: &mut Vec<String>, index: usize, text: String) -> Result<(), &'static str> {
    if index >= MAX_COLUMNS {
        return Err(XLSX_TOO_LARGE);
    }
    if row.len() <= index {
        row.resize(index + 1, String::new());
    }
    row[index] = text;
    if row.iter().map(String::len).sum::<usize>() > MAX_ROW {
        return Err(XLSX_TOO_LARGE);
    }
    Ok(())
}

/// Writes a row unless it is empty; 1 when written.
fn write_row(
    writer: &mut Writer,
    row: &mut Vec<String>,
    written: u64,
    max_rows: u64,
    csv_bytes: &mut u64,
    max_bytes: u64,
) -> Result<u64, &'static str> {
    while row.last().is_some_and(|c| c.trim().is_empty()) {
        row.pop();
    }
    if row.is_empty() {
        return Ok(0);
    }
    // The header and max_rows data rows.
    if written > max_rows {
        return Err(TOO_MANY_ROWS);
    }
    // Each value, its separator or line end, and quotes at most doubled.
    *csv_bytes += row.iter().map(|c| c.len() as u64 * 2 + 3).sum::<u64>();
    if *csv_bytes > max_bytes {
        return Err(XLSX_TOO_LARGE);
    }
    writer.row(row.iter()).map_err(|_| FILE_UNREADABLE)?;
    row.clear();
    Ok(1)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::io::Write;

    /// A small workbook as Excel writes it: shared strings, an inline
    /// string, a formula with its value, a skipped column, a date serial.
    pub fn workbook(path: &Path) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        let mut put = |name: &str, body: &str| {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        };
        put(
            "xl/workbook.xml",
            r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Klanten" sheetId="1" r:id="rId3"/></sheets></workbook>"#,
        );
        put(
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId3" Type="worksheet" Target="worksheets/klanten.xml"/></Relationships>"#,
        );
        put(
            "xl/sharedStrings.xml",
            r#"<?xml version="1.0"?><sst count="4"><si><t>naam</t></si><si><t>btw</t></si><si><r><t>Tulp </t></r><r><t>NV</t></r><rPh><t>x</t></rPh></si><si><t>A &amp; B</t></si></sst>"#,
        );
        put(
            "xl/worksheets/klanten.xml",
            r#"<?xml version="1.0"?><worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="D1" t="inlineStr"><is><t>datum</t></is></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2" t="str"><f>"BE"&amp;"0000000097"</f><v>BE0000000097</v></c><c r="D2" s="1"><v>46418</v></c></row><row r="3"/><row r="4"><c r="A4" t="s"><v>3</v></c><c r="C4"><v>12.5</v></c></row></sheetData></worksheet>"#,
        );
        zip.finish().unwrap();
    }

    #[test]
    fn the_first_sheet_becomes_csv() {
        let dir = std::env::temp_dir().join(format!("obvia-xlsx-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let (xlsx, csv) = (dir.join("k.xlsx"), dir.join("k.csv"));
        workbook(&xlsx);
        assert_eq!(to_csv(&xlsx, &csv, 100, 1 << 20).unwrap(), 3);
        assert_eq!(
            std::fs::read_to_string(&csv).unwrap(),
            "naam,btw,,datum\nTulp NV,BE0000000097,,46418\nA & B,,12.5\n"
        );
        assert_eq!(to_csv(&xlsx, &csv, 1, 1 << 20), Err(TOO_MANY_ROWS));
        assert_eq!(to_csv(&xlsx, &csv, 100, 40), Err(XLSX_TOO_LARGE));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn columns_attributes_and_entities() {
        assert_eq!(column_of("A1"), Some(0));
        assert_eq!(column_of("AB12"), Some(27));
        assert_eq!(column_of("12"), None);
        assert_eq!(attr(r#"r="B2" t="s""#, "t").as_deref(), Some("s"));
        assert_eq!(
            attr(r#"r:id='rId1' id="x""#, "r:id").as_deref(),
            Some("rId1")
        );
        assert_eq!(attr(r#"r:id="rId1""#, "id"), None);
        assert_eq!(unescape("a &amp; b &#233; &#x41;"), "a & b \u{e9} A");
    }

    fn sheet(path: &Path, body: &[u8]) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("xl/workbook.xml", options).unwrap();
        zip.write_all(br#"<workbook><sheets><sheet name="a"/></sheets></workbook>"#)
            .unwrap();
        zip.start_file("xl/worksheets/sheet1.xml", options).unwrap();
        zip.write_all(body).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn a_token_cell_or_column_past_its_limit_refuses_the_workbook() {
        let dir = std::env::temp_dir().join(format!("obvia-xlsx-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let (xlsx, csv) = (dir.join("k.xlsx"), dir.join("k.csv"));
        // One endless tag.
        let mut body = b"<worksheet><sheetData><row ".to_vec();
        body.extend(std::iter::repeat_n(b'a', MAX_TOKEN as usize + 10));
        sheet(&xlsx, &body);
        assert_eq!(to_csv(&xlsx, &csv, 100, u64::MAX), Err(XLSX_TOO_LARGE));
        // A cell of many texts, each below the token limit.
        let mut body = b"<worksheet><sheetData><row><c><is>".to_vec();
        for _ in 0..(MAX_CELL / 1000 + 2) {
            body.extend(b"<t>");
            body.extend(std::iter::repeat_n(b'x', 1000));
            body.extend(b"</t>");
        }
        body.extend(b"</is></c></row></sheetData></worksheet>");
        sheet(&xlsx, &body);
        assert_eq!(to_csv(&xlsx, &csv, 100, u64::MAX), Err(XLSX_TOO_LARGE));
        // A column past Excel's last.
        sheet(
            &xlsx,
            b"<worksheet><sheetData><row><c r=\"ZZZZ1\"><v>1</v></c></row></sheetData></worksheet>",
        );
        assert_eq!(to_csv(&xlsx, &csv, 100, u64::MAX), Err(XLSX_TOO_LARGE));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
