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

//! What the annual-account API returns, and what the repository reads.

use crate::tenant::annual_accounts::figures::{Books, UnmappedAccount};
use crate::tenant::annual_accounts::xbrl::{CompanyData, ListItem, Officer, PreviousFiling};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use sqlx::types::Json;
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct FiscalYearRef {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
}

impl FiscalYearRef {
    pub fn closed(&self) -> bool {
        self.status == "closed"
    }
}

/// The saved part of an annual account.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct StoredAccount {
    pub id: Uuid,
    pub model: String,
    pub meeting_date: Option<NaiveDate>,
    pub no_employees: bool,
    pub manual_current: Json<BTreeMap<String, String>>,
    pub manual_previous: Json<BTreeMap<String, String>>,
    pub previous_filing: Option<Json<PreviousFiling>>,
    pub previous_filing_name: Option<String>,
    pub previous_start: Option<NaiveDate>,
    pub previous_end: Option<NaiveDate>,
    pub previous_identical: Option<bool>,
    pub company: Json<CompanyData>,
    pub officers: Json<Vec<Officer>>,
    pub updated_at: DateTime<Utc>,
}

/// Last year in Obvia: the fiscal year that ends the day before, with
/// postings.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviousYear {
    pub year: FiscalYearRef,
    pub books: Books,
    /// Rubrics typed in on last year's annual account.
    pub manual: BTreeMap<String, String>,
}

/// Everything the annual account of a year is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct YearData {
    pub year: FiscalYearRef,
    pub books: Books,
    pub previous: Option<PreviousYear>,
    pub stored: Option<StoredAccount>,
    /// The company and officers as they are now.
    pub company: CompanyData,
    pub officers: Vec<Officer>,
}

/// `GET /company`
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CompanySettings {
    pub company: CompanyData,
    pub officers: Vec<Officer>,
    pub legal_forms: Vec<ListItem>,
    pub courts: Vec<ListItem>,
    pub functions: Vec<ListItem>,
}

/// One cell on the screen.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CellView {
    pub column: String,
    pub code: String,
    /// `current` or `previous`.
    pub period: String,
    /// `amount`, `number`, `decimal`, `text`.
    pub kind: String,
    pub value: Option<String>,
    /// `books`, `manual`, `filing`, `last_year` or `none`.
    pub source: String,
    pub editable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct RowView {
    pub id: String,
    pub depth: u32,
    pub code: Option<String>,
    pub label: String,
    pub is_abstract: bool,
    pub cells: Vec<CellView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ColumnView {
    pub id: String,
    pub label: String,
    pub period: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct TableView {
    pub section: String,
    pub id: String,
    /// Readable title: the first row of the table when it has no code and
    /// no cells (e.g. "ACTIVA"); that row is then not in `rows`.
    pub title: Option<String>,
    /// `balance_sheet`, `income_statement`, `allocation`, `notes`,
    /// `social`: the part of the model.
    pub part: String,
    pub columns: Vec<ColumnView>,
    pub rows: Vec<RowView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Check {
    pub code: String,
    /// `error` or `warning`.
    pub level: String,
    pub message: String,
}

/// `GET /get`
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct AnnualAccountView {
    pub fiscal_year: FiscalYearRef,
    pub saved: bool,
    /// The year is not closed: the result is shown as carried forward.
    pub provisional: bool,
    pub model: String,
    pub meeting_date: Option<NaiveDate>,
    pub no_employees: bool,
    /// `books`, `filing` or `none`.
    pub previous_source: String,
    pub previous_year: Option<FiscalYearRef>,
    /// Dates of last year (from Obvia, the filing or as typed); none
    /// without figures of last year.
    pub previous_start: Option<NaiveDate>,
    pub previous_end: Option<NaiveDate>,
    /// Whether the dates of last year are typed in (neither in Obvia nor
    /// in the filing).
    pub previous_dates_editable: bool,
    /// Last year's amounts are identical to the published ones.
    pub previous_identical: bool,
    /// As saved; `None`: the default applies (yes for a filing).
    pub previous_identical_chosen: Option<bool>,
    pub previous_filing_name: Option<String>,
    pub company: CompanyData,
    pub officers: Vec<Officer>,
    pub tables: Vec<TableView>,
    pub checks: Vec<Check>,
    pub unmapped: Vec<UnmappedAccount>,
    pub taxonomy: String,
    pub updated_at: Option<DateTime<Utc>>,
}

/// A file to download.
#[derive(Clone, Debug, PartialEq)]
pub struct Download {
    pub file_name: String,
    pub content_type: &'static str,
    pub content: Vec<u8>,
}
