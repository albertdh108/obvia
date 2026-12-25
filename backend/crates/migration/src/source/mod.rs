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

//! The files of an import. A CSV file is read as it is; an XLSX file is
//! turned into a CSV file once, at upload, so every later step streams the
//! same way. UBL files (one XML, or several in a ZIP) are read by the UBL
//! target.

pub mod csv;
pub mod xlsx;

use std::path::{Path, PathBuf};
use uuid::Uuid;

/// What an uploaded file is, from its first bytes and its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Xlsx,
    Xml,
    Zip,
}

impl Format {
    pub fn key(self) -> &'static str {
        match self {
            Format::Csv => "csv",
            Format::Xlsx => "xlsx",
            Format::Xml => "xml",
            Format::Zip => "zip",
        }
    }

    /// The extension of the stored file: an XLSX file is stored as CSV.
    pub fn stored(self) -> &'static str {
        match self {
            Format::Csv | Format::Xlsx => "csv",
            Format::Xml => "xml",
            Format::Zip => "zip",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "csv" => Some(Format::Csv),
            "xlsx" => Some(Format::Xlsx),
            "xml" => Some(Format::Xml),
            "zip" => Some(Format::Zip),
            _ => None,
        }
    }

    /// A ZIP is an XLSX workbook when its name says so; XML from its first
    /// characters; anything else is read as CSV.
    pub fn sniff(name: &str, head: &[u8]) -> Self {
        let lower = name.to_ascii_lowercase();
        if head.starts_with(b"PK") {
            if lower.ends_with(".zip") {
                Format::Zip
            } else {
                Format::Xlsx
            }
        } else {
            let text = String::from_utf8_lossy(&head[..head.len().min(64)]);
            let text = text.trim_start_matches('\u{feff}').trim_start();
            if text.starts_with("<?xml") || (text.starts_with('<') && lower.ends_with(".xml")) {
                Format::Xml
            } else {
                Format::Csv
            }
        }
    }
}

/// The folder of a company's import files.
pub fn company_dir(upload_dir: &str, tenant: Uuid) -> PathBuf {
    Path::new(upload_dir).join(tenant.to_string())
}

/// The stored file of a job.
pub fn job_path(upload_dir: &str, tenant: Uuid, job: Uuid, stored: &str) -> PathBuf {
    company_dir(upload_dir, tenant).join(format!("{job}.{stored}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_from_bytes_and_name() {
        assert_eq!(Format::sniff("klanten.xlsx", b"PK\x03\x04"), Format::Xlsx);
        assert_eq!(Format::sniff("facturen.zip", b"PK\x03\x04"), Format::Zip);
        assert_eq!(
            Format::sniff("f.xml", b"\xef\xbb\xbf<?xml version"),
            Format::Xml
        );
        assert_eq!(Format::sniff("f.xml", b"<Invoice xmlns"), Format::Xml);
        assert_eq!(Format::sniff("klanten.csv", b"naam;btw\n"), Format::Csv);
        assert_eq!(Format::Xlsx.stored(), "csv");
    }
}
