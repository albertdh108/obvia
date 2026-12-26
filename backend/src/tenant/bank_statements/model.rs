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

use crate::common::types::amount::{serialize_money, serialize_optional_money};
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// A bank statement as lists show it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct BankStatementResolved {
    pub id: Uuid,
    pub journal_id: Uuid,
    pub journal_code: String,
    pub journal_name: String,
    /// Statement number from the CODA file.
    pub sequence: i32,
    /// Year of the new balance date.
    pub year: i32,
    /// `KBC/2027/001`: journal code, year, statement number.
    pub display_number: String,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub old_balance: BigDecimal,
    pub old_balance_date: NaiveDate,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub new_balance: BigDecimal,
    pub new_balance_date: NaiveDate,
    /// The previous statement of the journal does not end with this old
    /// balance (a statement is missing).
    pub previous_gap: bool,
    /// draft or posted.
    pub status: String,
    pub journal_entry_id: Option<Uuid>,
    pub journal_entry_display_number: Option<String>,
    pub file_name: String,
    pub line_count: i64,
    /// Lines with an amount not yet matched.
    pub open_line_count: i64,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub posted_at: Option<DateTime<Utc>>,
    /// The currency of the account; amounts of the statement are in it.
    /// Added in 0.38.
    #[sqlx(default)]
    pub currency_code: String,
    /// Units of `currency_code` per unit of company currency (1 for the
    /// company currency). Added in 0.38.
    #[sqlx(default)]
    #[serde(serialize_with = "crate::tenant::sales::model::serialize_decimal")]
    #[schema(value_type = String)]
    pub currency_rate: BigDecimal,
}

/// A line of a statement with what is matched of it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct BankLineView {
    pub id: Uuid,
    pub line_no: i32,
    pub entry_date: NaiveDate,
    pub value_date: Option<NaiveDate>,
    /// Positive: money in; negative: money out.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    pub counterparty_name: String,
    pub counterparty_iban: Option<String>,
    pub counterparty_bic: Option<String>,
    pub communication: String,
    /// 12 digits.
    pub structured_reference: Option<String>,
    pub bank_reference: String,
    pub transaction_code: String,
    pub details: String,
    /// CODA record 2.2, positions 64-98: for a SEPA credit transfer the
    /// end-to-end identification (a payment's reference).
    pub end_to_end_id: Option<String>,
    /// Sum of the allocations (same sign as the amount).
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub allocated: BigDecimal,
    /// Amount minus allocated: goes to the suspense account.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub rest: BigDecimal,
    /// The same as `rest` (signed amount not yet matched).
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub open_amount: BigDecimal,
    /// matched (rest 0), partial or open (nothing allocated).
    pub match_status: String,
}

/// What (part of) a line is matched with.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct AllocationView {
    pub id: Uuid,
    pub line_id: Uuid,
    /// invoice, purchase_invoice, opening_item or account.
    pub target: String,
    pub invoice_id: Option<Uuid>,
    pub purchase_invoice_id: Option<Uuid>,
    /// An open item of the opening balance.
    #[sqlx(default)]
    pub opening_item_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub customer_id: Option<Uuid>,
    /// Number of the invoice or purchase invoice.
    pub document_display_number: Option<String>,
    /// invoice or credit_note, for documents.
    pub document_kind: Option<String>,
    pub account_code: Option<String>,
    pub account_name: Option<String>,
    /// `604 Aankopen van handelsgoederen`, for account allocations.
    pub account_label: Option<String>,
    pub customer_name: Option<String>,
    /// Same sign as the line.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    /// Made by the import (structured reference or supplier IBAN).
    pub auto: bool,
    /// Matched after posting: the entry that moved the amount off the
    /// suspense account.
    pub journal_entry_id: Option<Uuid>,
    /// What the allocation settles in the document currency, same sign.
    /// Empty when bank and document are in company currency. Added in 0.38.
    #[sqlx(default)]
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub amount_currency: Option<BigDecimal>,
    /// `amount` in company currency, same sign. Added in 0.38.
    #[sqlx(default)]
    #[serde(serialize_with = "serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub amount_company: Option<BigDecimal>,
    /// Exchange gain (positive) or loss (negative) in company currency.
    /// Added in 0.38.
    #[sqlx(default)]
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub exchange_difference: BigDecimal,
}

/// A proposed allocation; accept it with its `index`.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Suggestion {
    pub index: i32,
    /// invoice, purchase_invoice, opening_item, account, batch_payment or
    /// supplier_payment.
    pub target: String,
    pub target_id: Uuid,
    /// Document number, or account code and name.
    pub label: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    /// Amount the allocation would get, without sign.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    /// structured_reference, structured_reference_amount, supplier_iban, customer_iban,
    /// contact_iban (an open item of the opening balance), counterparty_account;
    /// for a batch payment or payment (target batch_payment or supplier_payment):
    /// batch_reference, batch_amount, payment_reference or payment_iban.
    pub reason: String,
    /// The documents a batch payment or payment pays (automatic matching
    /// checks that other evidence points to them).
    #[serde(skip)]
    pub covers: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct BankLineFull {
    #[serde(flatten)]
    pub line: BankLineView,
    pub allocations: Vec<AllocationView>,
    pub suggestions: Vec<Suggestion>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct BankStatementFull {
    #[serde(flatten)]
    pub statement: BankStatementResolved,
    pub lines: Vec<BankLineFull>,
}

/// A final document with an amount still open, for the match dialog.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OpenDocument {
    /// invoice, purchase_invoice or opening_item.
    pub target: String,
    pub id: Uuid,
    /// invoice or credit_note; opening_item for open items.
    pub kind: String,
    /// For open items: their document number.
    pub display_number: String,
    pub customer_id: Uuid,
    pub customer_name: String,
    /// The same as `customer_name` for purchases; none for sales.
    pub supplier_name: Option<String>,
    pub invoice_date: NaiveDate,
    pub due_date: NaiveDate,
    /// Amount to pay (purchases with reverse charge: net).
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub open_amount: BigDecimal,
    /// Sales: the structured reference; purchases: none.
    pub structured_reference: Option<String>,
    /// Purchases: the supplier's number.
    pub supplier_number: Option<String>,
    /// The document currency: `amount` and `open_amount` are in it.
    /// Added in 0.38.
    pub currency_code: String,
    /// What is open in company currency, at the booked rate. Added in 0.38.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub open_amount_company: BigDecimal,
}

/// Result of an import: the statements created, in file order.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ImportResult {
    pub statements: Vec<BankStatementResolved>,
    /// Lines matched automatically.
    pub auto_matched: i64,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;
    use std::str::FromStr;

    pub fn test_statement(status: &str) -> BankStatementResolved {
        BankStatementResolved {
            id: Uuid::now_v7(),
            journal_id: Uuid::now_v7(),
            journal_code: "BNK".into(),
            journal_name: "Bank".into(),
            sequence: 1,
            year: 2027,
            display_number: "BNK/2027/001".into(),
            old_balance: BigDecimal::from_str("1000.00").unwrap(),
            old_balance_date: NaiveDate::from_ymd_opt(2027, 1, 14).unwrap(),
            new_balance: BigDecimal::from_str("1179.00").unwrap(),
            new_balance_date: NaiveDate::from_ymd_opt(2027, 1, 15).unwrap(),
            previous_gap: false,
            status: status.into(),
            journal_entry_id: None,
            journal_entry_display_number: None,
            file_name: "kbc.cod".into(),
            line_count: 3,
            open_line_count: 3,
            created_by: "Proef Gebruiker".into(),
            created_at: *TEST_TIME,
            updated_at: *TEST_TIME,
            posted_at: None,
            currency_code: "EUR".into(),
            currency_rate: BigDecimal::from(1),
        }
    }

    pub fn test_full(status: &str) -> BankStatementFull {
        BankStatementFull {
            statement: test_statement(status),
            lines: Vec::new(),
        }
    }
}
