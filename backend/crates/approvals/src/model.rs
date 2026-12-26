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

//! The views and inputs of the approvals (`docs/approvals.md`).

use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

/// What a person sees of a request: who asked, what will run (the summary
/// and the body exactly as received), and the decision and outcome.
#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct ApprovalView {
    pub id: Uuid,
    pub integration_id: Uuid,
    pub integration_name: String,
    pub key_id: Uuid,
    /// `api` or `mcp`.
    pub channel: String,
    /// `POST /invoices/finalize`.
    pub operation: String,
    #[schema(value_type = Object)]
    pub summary: Value,
    /// The body as received (UTF-8; JSON for every operation of version 1).
    pub body: String,
    /// The SHA-256 of the body, hex.
    pub body_sha256: String,
    pub idempotency_key: Option<String>,
    /// `policy`, `amount` or `integration`.
    pub reason: String,
    /// `pending`, `executing`, `executed`, `failed`, `rejected`, `expired`,
    /// `cancelled` or `unknown`; a pending request past its expiry is
    /// `expired`.
    pub status: String,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub decided_by_id: Option<Uuid>,
    pub decided_by_name: Option<String>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decision_note: String,
    pub result_status: Option<i16>,
    #[schema(value_type = Option<Object>)]
    pub result_body: Option<Value>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// What a key sees of its own request (`GET /api/v1/approvals/get`).
#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct ApprovalStatus {
    pub id: Uuid,
    /// `POST /invoices/finalize`.
    pub operation: String,
    #[schema(value_type = Object)]
    pub summary: Value,
    pub idempotency_key: Option<String>,
    /// `pending` (waits for a person), `executing`, `executed` (approved and
    /// done: `result_status` and `result_body` are the operation's answer),
    /// `failed` (approved, but the operation refused it, for example
    /// because the integration lost the right), `rejected`, `expired`,
    /// `cancelled` (the key was revoked or the integration switched off) or
    /// `unknown` (the server stopped while it ran). New values may come.
    pub status: String,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decision_note: String,
    pub result_status: Option<i16>,
    #[schema(value_type = Option<Object>)]
    pub result_body: Option<Value>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// The answer `202 Accepted` to a key's request that waits for approval.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApprovalRequired {
    /// Always `approval_required`.
    pub code: String,
    pub message: String,
    pub approval: ApprovalStatus,
}

/// The policy of one operation.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OperationPolicy {
    /// `POST /invoices/finalize`.
    pub operation: String,
    /// The permission of the operation (`sales_invoices:post`): an approver
    /// needs it besides `approvals:approve`.
    pub permission: String,
    pub required: bool,
    pub default_required: bool,
    /// Whether a threshold can be set.
    pub has_amount: bool,
    #[schema(value_type = Option<String>)]
    pub min_amount: Option<BigDecimal>,
}

/// The mode of one integration: `company` (the policy) or `always` (every
/// write waits for approval).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct IntegrationMode {
    pub integration_id: Uuid,
    pub integration_name: String,
    pub active: bool,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Policy {
    pub expiry_days: i32,
    pub operations: Vec<OperationPolicy>,
    pub integrations: Vec<IntegrationMode>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct OperationInput {
    pub operation: String,
    pub required: bool,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub min_amount: Option<BigDecimal>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ModeInput {
    pub integration_id: Uuid,
    /// `company` or `always`.
    pub mode: String,
}

/// The whole policy; operations and integrations left out keep theirs.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct PolicyInput {
    pub expiry_days: i32,
    #[serde(default)]
    pub operations: Vec<OperationInput>,
    #[serde(default)]
    pub integrations: Vec<ModeInput>,
}

/// `{ "id": "...", "note": "..." }`
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct DecisionInput {
    pub id: Uuid,
    #[serde(default)]
    pub note: String,
}

/// `?uuid=...`
#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
pub struct IdQuery {
    pub uuid: Uuid,
}

/// `?status=pending` (default), `approved`, `rejected`, `expired`, `all`.
#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PendingCount {
    pub pending: i64,
}
