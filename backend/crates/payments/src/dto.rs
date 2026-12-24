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

//! What the client sends.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct DocumentInput {
    /// purchase_invoice or opening_item.
    pub target: String,
    pub id: Uuid,
}

/// "Betalen" on one or more documents.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterPaymentInput {
    pub documents: Vec<DocumentInput>,
    pub journal_id: Uuid,
    pub payment_date: NaiveDate,
    /// One payment per vendor instead of one per document.
    #[serde(default)]
    pub group: bool,
    /// Only for one document: a partial payment (text with a dot).
    #[serde(default)]
    pub amount: Option<String>,
    /// Only for one payment.
    #[serde(default)]
    pub communication: Option<String>,
    /// manual or sepa_ct; empty: the vendor's preferred method.
    #[serde(default)]
    pub payment_method: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdatePaymentInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub payment_date: NaiveDate,
    /// Only for a payment of one document.
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub communication: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct PayablesQuery {
    pub supplier_id: Option<Uuid>,
    pub due_until: Option<NaiveDate>,
    /// Also documents that are fully in payment.
    #[serde(default)]
    pub all: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct PaymentsQuery {
    pub status: Option<String>,
    pub batch_id: Option<Uuid>,
    /// Only payments without batch.
    #[serde(default)]
    pub unbatched: bool,
    pub payment_method: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct StatusQuery {
    pub status: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TrustInput {
    pub customer_id: Uuid,
    pub trusted: bool,
    /// The IBAN the user saw; required to trust it.
    #[serde(default)]
    pub iban: Option<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct MethodInput {
    pub customer_id: Uuid,
    /// manual or sepa_ct.
    pub payment_method: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettingsInput {
    pub batch_approval: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateBatchInput {
    pub journal_id: Uuid,
    pub execution_date: NaiveDate,
    pub payment_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateBatchInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub execution_date: NaiveDate,
    #[serde(default)]
    pub add: Vec<Uuid>,
    #[serde(default)]
    pub remove: Vec<Uuid>,
}

/// Reconcile a validated batch with a bank line; `exclude`: payments the
/// bank did not execute.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ReconcileInput {
    pub id: Uuid,
    pub line_id: Uuid,
    #[serde(default)]
    pub exclude: Vec<Uuid>,
}
