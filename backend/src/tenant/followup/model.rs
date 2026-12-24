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

//! What the follow-up routes answer, and the content of a letter as it is
//! stored with the communication.

use crate::common::types::amount::serialize_money;
use crate::tenant::followup::interest::Charges;
use crate::tenant::followup::levels::{Level, Status};
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// The follow-up settings of the company.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct FollowupSettings {
    pub automatic: bool,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub tolerance: BigDecimal,
    pub consumer_damages_clause: bool,
    /// The country pack has late-payment rules (else no interest lines).
    pub late_payment_rules: bool,
}

/// A customer in the follow-up list (Odoo: follow-up report per customer).
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CustomerFollowup {
    pub customer_id: Uuid,
    pub customer_name: String,
    pub email: Option<String>,
    pub language: String,
    pub status: Status,
    /// The highest level sent (0: none) and its name.
    pub level: i32,
    pub level_name: Option<String>,
    /// The level of the next reminder, when one is due.
    pub level_due: Option<i32>,
    pub level_due_name: Option<String>,
    /// Odoo "Next reminder".
    pub next_reminder: Option<NaiveDate>,
    pub overdue_count: i64,
    pub oldest_due_date: Option<NaiveDate>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_overdue: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_open: BigDecimal,
    /// Credits not set off against an invoice (payments on account,
    /// credit notes, credit balances): on the letter, and the automatic
    /// follow-up skips the customer.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub credit: BigDecimal,
    pub excluded: bool,
    pub postponed_until: Option<NaiveDate>,
    pub note: String,
}

/// An open item of a customer with its follow-up state.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct FollowupItem {
    /// `invoice` or `opening_item`.
    pub target: String,
    pub id: Uuid,
    pub number: String,
    pub date: NaiveDate,
    pub due_date: NaiveDate,
    pub days_overdue: i64,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub open_amount: BigDecimal,
    /// The structured communication to pay with.
    pub reference: Option<String>,
    pub blocked: bool,
    pub block_note: String,
    pub level: i32,
    pub level_due: Option<i32>,
    /// The level due is the last level again.
    pub repeat: bool,
    pub next_date: Option<NaiveDate>,
    /// Interest and indemnity as they stand today (whether or not the
    /// next level shows them).
    pub charges: Option<Charges>,
}

/// One line of the history of a customer: a communication or an event.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct HistoryEntry {
    pub at: DateTime<Utc>,
    /// `communication` or `event`.
    pub kind: String,
    /// The channel (`email`, `letter`) or the event.
    pub what: String,
    pub level_sequence: Option<i32>,
    pub level_name: Option<String>,
    /// The user; none: the automatic follow-up.
    pub by: Option<String>,
    pub communication_id: Option<Uuid>,
    pub email_to: Option<String>,
    pub total_open: Option<String>,
    /// A communication: `sending` (the e-mail went to the mail server, its
    /// outcome is unknown: never sent again by itself), `sent`, `failed`.
    pub status: Option<String>,
    #[schema(value_type = Object)]
    pub detail: Value,
}

/// The follow-up of one customer.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CustomerDetail {
    #[serde(flatten)]
    pub summary: CustomerFollowup,
    /// `enterprise` or `consumer` (the rules on charges differ).
    pub debtor: String,
    pub items: Vec<FollowupItem>,
    /// Credits not set off against an invoice.
    pub credits: Vec<Credit>,
    /// The level the next letter is sent with, and whether it shows
    /// interest and indemnity.
    pub letter_level: Option<i32>,
    pub letter_with_charges: bool,
    pub levels: Vec<Level>,
    pub history: Vec<HistoryEntry>,
}

/// A credit of a customer not set off against an invoice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Credit {
    /// `invoice` (a credit note or an invoice credited beyond its
    /// amount), `opening_item`, `payment` (on account) or `other`.
    pub kind: String,
    pub number: String,
    pub date: NaiveDate,
    /// What the customer has to his credit (positive).
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
}

/// One item of a letter, as stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LetterItem {
    pub number: String,
    pub date: NaiveDate,
    pub due_date: NaiveDate,
    pub days: i64,
    pub amount: BigDecimal,
    pub open_amount: BigDecimal,
    pub reference: Option<String>,
    pub interest: BigDecimal,
    pub indemnity: BigDecimal,
    pub interest_from: Option<NaiveDate>,
    pub rates: Vec<String>,
}

/// What a consumer is told he may be charged after the waiting period.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsumerNotice {
    pub lump_sum: BigDecimal,
    pub rate: String,
    pub days: u32,
}

/// The content of a follow-up letter, stored with the communication: the
/// PDF and the e-mail are made from it, in its language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Letter {
    pub level_sequence: i32,
    pub level_name: String,
    pub text: String,
    pub language: String,
    pub date: NaiveDate,
    pub seller: Value,
    pub customer: Value,
    pub items: Vec<LetterItem>,
    pub with_charges: bool,
    pub total_open: BigDecimal,
    pub total_interest: BigDecimal,
    pub total_indemnity: BigDecimal,
    pub consumer_notice: Option<ConsumerNotice>,
    pub rate_missing_from: Option<NaiveDate>,
    /// The customer's credits, deducted from the total (as Odoo does).
    #[serde(default)]
    pub credits: Vec<Credit>,
    #[serde(default)]
    pub total_credits: BigDecimal,
}

impl Letter {
    /// What the customer is asked to pay: the open items and charges less
    /// his credits.
    pub fn total(&self) -> BigDecimal {
        &self.total_open + &self.total_interest + &self.total_indemnity - &self.total_credits
    }
}
