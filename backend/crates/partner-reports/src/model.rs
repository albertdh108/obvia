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

use bigdecimal::BigDecimal;
use chrono::NaiveDate;
pub use obvia::common::types::amount::serialize_money;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Customers (receivable) or suppliers (payable).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Receivable,
    Payable,
}

impl Side {
    pub fn key(self) -> &'static str {
        match self {
            Side::Receivable => "receivable",
            Side::Payable => "payable",
        }
    }
}

/// An open item on the date: what is still to receive (receivable) or to
/// pay (payable); negative for a credit (an advance, a credit note).
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AgedItem {
    /// invoice, purchase_invoice, opening_item, payment or other.
    pub kind: String,
    pub id: Option<Uuid>,
    pub number: String,
    pub date: NaiveDate,
    pub due_date: NaiveDate,
    /// Days past the due date on the report date (0 or less: not due).
    pub days: i64,
    /// 0 = not due, 1 = 1-30, ..., 5 = older than 120 days.
    pub bucket: usize,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    /// An `other` item without any manual entry of the partner behind it:
    /// the documents and the ledger differ for a reason to look into.
    pub unexplained: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AgedPartner {
    /// None for the lines without partner.
    pub customer_id: Option<Uuid>,
    pub name: String,
    /// Not due, 1-30, 31-60, 61-90, 91-120, older.
    #[schema(value_type = Vec<String>)]
    #[serde(serialize_with = "serialize_buckets")]
    pub buckets: [BigDecimal; 6],
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    pub items: Vec<AgedItem>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AgedReport {
    pub side: Side,
    pub as_of: NaiveDate,
    pub partners: Vec<AgedPartner>,
    #[schema(value_type = Vec<String>)]
    #[serde(serialize_with = "serialize_buckets")]
    pub buckets: [BigDecimal; 6],
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    /// The balance of the receivable (payable) accounts in the ledger on
    /// the date: equal to `total`.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub ledger_total: BigDecimal,
    /// The sum of the `other` items: what the ledger holds beyond the
    /// documents (manual entries), part of `total`.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub other_total: BigDecimal,
    /// The number of `other` items without a manual entry behind them.
    pub unexplained: usize,
}

fn serialize_buckets<S: serde::Serializer>(
    values: &[BigDecimal; 6],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(6))?;
    for value in values {
        seq.serialize_element(&format!("{:.2}", value.with_scale(2)))?;
    }
    seq.end()
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LedgerLine {
    pub entry_id: Uuid,
    pub display_number: String,
    pub date: NaiveDate,
    pub account_code: String,
    pub description: String,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub debit: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub credit: BigDecimal,
    /// Debit minus credit, from the opening balance on.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub balance: BigDecimal,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LedgerPartner {
    pub customer_id: Option<Uuid>,
    pub name: String,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub opening: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub debit: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub credit: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub closing: BigDecimal,
    pub lines: Vec<LedgerLine>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct PartnerLedger {
    pub side: Side,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub partners: Vec<LedgerPartner>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub opening: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub debit: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub credit: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub closing: BigDecimal,
}
