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

//! A plain report table for CSV and PDF (the stock valuation report, the
//! asset register): a title, a subtitle, a header, rows (totals bold),
//! notes under the table. The CSV has `;` between the fields and a byte
//! order mark; fields that would be formulas are neutralized
//! (`common::csv`).

use crate::common::pdf::{PdfGenError, PdfGenerator, PdfTemplates};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct TableRow {
    pub cells: Vec<String>,
    pub strong: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReportTable {
    pub title: String,
    pub subtitle: String,
    pub header: Vec<String>,
    pub rows: Vec<TableRow>,
    /// Columns from this one on are numbers (aligned right).
    pub numeric_from: usize,
    pub notes: Vec<String>,
}

impl ReportTable {
    /// The table as CSV: the header, the rows, then the notes.
    pub fn csv(&self) -> String {
        let mut out = String::from("\u{feff}");
        out.push_str(&crate::common::csv::line(&self.header, ';'));
        for row in &self.rows {
            out.push_str(&crate::common::csv::line(&row.cells, ';'));
        }
        for note in &self.notes {
            out.push_str(&crate::common::csv::line(&[note], ';'));
        }
        out
    }

    pub fn pdf(&self) -> Result<Vec<u8>, PdfGenError> {
        PdfGenerator::gen_pdf_temporary(&PdfTemplates::ReportTableView, self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_csv_neutralizes_formulas() {
        let table = ReportTable {
            title: "T".into(),
            subtitle: String::new(),
            header: vec!["Product".into(), "Value".into()],
            rows: vec![TableRow {
                cells: vec!["=HYPERLINK(\"x\")".into(), "-12,50".into()],
                strong: false,
            }],
            numeric_from: 1,
            notes: vec!["@note".into()],
        };
        let csv = table.csv();
        assert!(csv.contains("'=HYPERLINK"));
        assert!(csv.contains(";-12,50"));
        assert!(csv.contains("'@note"));
    }
}
