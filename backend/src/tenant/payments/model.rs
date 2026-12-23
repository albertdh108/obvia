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

//! What the payment screens read.

use crate::common::types::amount::serialize_money;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

/// A bill, credit note or open payable of the opening balance that can
/// still be paid: its open amount minus what payments in process take.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Payable {
    /// purchase_invoice or opening_item.
    pub target: String,
    pub id: Uuid,
    /// invoice, credit_note or opening_item.
    pub kind: String,
    pub display_number: String,
    pub supplier_number: String,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub invoice_date: NaiveDate,
    pub due_date: NaiveDate,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub open_amount: BigDecimal,
    /// Taken by payments in process.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub in_payment: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub available: BigDecimal,
    /// The communication the payment gets (OCA rules, `sepa`).
    pub communication: String,
    /// The vendor's preferred payment method: manual or sepa_ct.
    pub payment_method: String,
    pub iban: Option<String>,
    pub iban_trusted: bool,
}

/// A supplier payment ("Betaling").
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PaymentView {
    pub id: Uuid,
    pub reference: String,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub journal_id: Uuid,
    pub journal_code: String,
    /// manual or sepa_ct.
    pub payment_method: String,
    pub payment_date: NaiveDate,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    pub communication: String,
    pub creditor_name: String,
    pub creditor_iban: Option<String>,
    pub creditor_bic: Option<String>,
    /// The vendor's IBAN is still this one and trusted.
    pub iban_trusted: bool,
    /// in_process, paid or cancelled.
    pub status: String,
    pub batch_id: Option<Uuid>,
    pub batch_reference: Option<String>,
    pub batch_status: Option<String>,
    /// Left out when its batch was reconciled (the bank did not execute
    /// it): reconciled later on its own, or cancelled.
    pub not_executed: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// What a payment pays.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PaymentItemView {
    pub id: Uuid,
    /// purchase_invoice or opening_item.
    pub target: String,
    pub document_id: Uuid,
    pub kind: String,
    pub display_number: String,
    pub supplier_number: String,
    pub due_date: NaiveDate,
    /// Positive: paid; negative: a credit note deducted.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PaymentFull {
    #[serde(flatten)]
    pub payment: PaymentView,
    pub items: Vec<PaymentItemView>,
}

/// A batch payment ("Batchbetaling").
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct BatchView {
    pub id: Uuid,
    pub reference: String,
    pub journal_id: Uuid,
    pub journal_code: String,
    pub journal_iban: Option<String>,
    pub payment_method: String,
    pub execution_date: NaiveDate,
    /// draft, to_approve, approved, validated, reconciled or cancelled.
    pub status: String,
    pub payment_count: i64,
    pub paid_count: i64,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    pub message_id: Option<String>,
    pub created_by_id: Uuid,
    pub created_by: String,
    pub submitted_by_id: Option<Uuid>,
    pub submitted_by: Option<String>,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub validated_by: Option<String>,
    pub validated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// An entry of the history of a batch or payment.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PaymentEvent {
    pub at: DateTime<Utc>,
    pub event: String,
    pub actor: Option<String>,
    pub payment_reference: Option<String>,
    #[schema(value_type = Object)]
    pub detail: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct BatchFull {
    #[serde(flatten)]
    pub batch: BatchView,
    pub payments: Vec<PaymentView>,
    pub events: Vec<PaymentEvent>,
    /// The company asks approval by another user before validation.
    pub approval_required: bool,
}

/// An outgoing line of a draft bank statement still open, to reconcile a
/// batch with.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct OpenBankLine {
    pub id: Uuid,
    pub statement_id: Uuid,
    pub entry_date: NaiveDate,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub amount: BigDecimal,
    pub counterparty_name: String,
    pub communication: String,
    pub end_to_end_id: Option<String>,
}

/// The payment data of a vendor.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct VendorPayment {
    pub customer_id: Uuid,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub payment_method: String,
    pub iban_trusted: bool,
    /// The IBAN that was trusted (compact), also when it is no longer the
    /// vendor's.
    pub trusted_iban: Option<String>,
    pub iban_trusted_by: Option<String>,
    pub iban_trusted_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct PaymentSettings {
    pub batch_approval: bool,
}

/// The XML of a validated batch.
#[derive(Clone, Debug, PartialEq)]
pub struct SepaFile {
    pub file_name: String,
    pub xml: String,
}
