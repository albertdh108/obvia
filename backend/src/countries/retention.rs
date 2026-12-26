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

//! The legal retention periods of a country, as dated data
//! (`countries/<cc>/retention.json`, decision 35 in
//! `docs/country-pack.md`, approved by the owner on 26 Dec 2026): how many years the books and the documents
//! are kept. The core (`crate::retention`) refuses to delete a company
//! before the end of the period; a country without them gets the longest
//! period of the packs Obvia has.
//!
//! | Key | Kept | The period runs from |
//! |---|---|---|
//! | `books` | the entries, the ledgers and the fiscal years | 1 January after the end of the fiscal year |
//! | `documents` | final invoices, credit notes and purchase invoices, with their attachments | 1 January after the document date |
//!
//! Which date counts: the day of the delete (the rule in force when the
//! data would be destroyed), not the date of the data.

use crate::countries::dated::DatedList;
use chrono::{Datelike, NaiveDate};
use serde::Deserialize;

/// The keys a retention list may have.
pub const KEYS: [&str; 2] = [BOOKS, DOCUMENTS];
/// The books: entries, ledgers, fiscal years.
pub const BOOKS: &str = "books";
/// The final documents and their attachments.
pub const DOCUMENTS: &str = "documents";

/// From what the period runs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Start {
    /// 1 January after the last day of the fiscal year.
    FiscalYearEnd,
    /// 1 January after the date of the document.
    DocumentDate,
}

/// How long one kind of data is kept.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RetentionRule {
    pub years: u32,
    pub from: Start,
}

impl RetentionRule {
    /// The first day the data of `date` (the end of its fiscal year or the
    /// document date) may be destroyed: 1 January after it, plus the years.
    pub fn kept_until(&self, date: NaiveDate) -> Option<NaiveDate> {
        let years = i32::try_from(self.years).ok()?;
        NaiveDate::from_ymd_opt(date.year().checked_add(1)?.checked_add(years)?, 1, 1)
    }
}

/// `countries/<cc>/retention.json`.
pub fn parse(text: &str) -> Result<DatedList<RetentionRule>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let list = json.get("retention").cloned().unwrap_or_default();
    DatedList::parse(&list.to_string()).map_err(|e| e.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(d: &str) -> NaiveDate {
        d.parse().unwrap()
    }

    #[test]
    fn the_period_runs_from_the_first_of_january_after() {
        let rule = RetentionRule {
            years: 10,
            from: Start::FiscalYearEnd,
        };
        assert_eq!(rule.kept_until(on("2026-12-31")), Some(on("2037-01-01")));
        assert_eq!(rule.kept_until(on("2026-01-01")), Some(on("2037-01-01")));
        assert_eq!(rule.kept_until(on("2027-06-30")), Some(on("2038-01-01")));
        let huge = RetentionRule {
            years: u32::MAX,
            from: Start::DocumentDate,
        };
        assert_eq!(huge.kept_until(on("2026-12-31")), None);
    }

    #[test]
    fn the_files_of_the_packs_parse() {
        let be = parse(include_str!("../../../countries/be/retention.json")).unwrap();
        let books = be.value_at(BOOKS, on("2026-12-26")).unwrap();
        assert_eq!((books.years, books.from), (10, Start::FiscalYearEnd));
        let documents = be.value_at(DOCUMENTS, on("2026-12-26")).unwrap();
        assert_eq!((documents.years, documents.from), (10, Start::DocumentDate));
        let hu = parse(include_str!("../../../countries/hu/retention.json")).unwrap();
        assert_eq!(hu.value_at(BOOKS, on("2026-12-26")).unwrap().years, 8);
        assert_eq!(hu.value_at(DOCUMENTS, on("2026-12-26")).unwrap().years, 8);
        for list in [&be, &hu] {
            for e in list.entries() {
                assert!(KEYS.contains(&e.key.as_str()), "{}", e.key);
            }
        }
    }
}
