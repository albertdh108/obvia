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

//! A bank statement as read from a file (CODA, camt.053), before it is
//! stored: the same shape for every format, so the import, the matching and
//! the posting do not depend on the format.

use bigdecimal::BigDecimal;
use chrono::NaiveDate;

#[derive(Debug, Clone, PartialEq)]
pub struct FileStatement {
    /// The bank's own id of the statement (camt.053 `Stmt/Id`); none in
    /// CODA. Kept so the same statement is never read twice.
    pub bank_id: Option<String>,
    /// IBAN (or old account number) of the own account, without spaces.
    pub account: String,
    pub currency: String,
    /// Number of the statement within its year, starting at 1. CODA: the
    /// coded statement number (record 1, positions 126-128; the paper number
    /// at positions 3-5 when a bank leaves it at zero). camt.053: the
    /// electronic sequence number, see `camt053`; 0 when the file has none:
    /// the import gives the next number of the journal (CODA never has 0).
    pub sequence: i32,
    /// Year the sequence belongs to. CODA: of the creation date of the file
    /// (record 0, positions 6-11); camt.053: of the closing balance date.
    pub year: i32,
    pub old_balance: BigDecimal,
    pub old_balance_date: NaiveDate,
    pub new_balance: BigDecimal,
    pub new_balance_date: NaiveDate,
    pub holder_name: String,
    pub lines: Vec<FileLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileLine {
    pub entry_date: NaiveDate,
    pub value_date: Option<NaiveDate>,
    /// Positive: money in; negative: money out.
    pub amount: BigDecimal,
    pub counterparty_name: String,
    pub counterparty_iban: Option<String>,
    pub counterparty_bic: Option<String>,
    pub communication: String,
    /// A Belgian structured reference (OGM) as 12 digits, without `+++` or
    /// `/`; or an RF creditor reference (ISO 11649) without spaces, e.g.
    /// `RF18539007547034`.
    pub structured_reference: Option<String>,
    pub bank_reference: String,
    pub transaction_code: String,
    /// Globalisation details and information records, one per line.
    pub details: String,
}
