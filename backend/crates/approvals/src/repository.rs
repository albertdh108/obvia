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

//! The tables of the approvals (migration `20270103090000_approvals`):
//! the policy, the requests, their decisions and outcomes, and the audit
//! entry of every step. A request only moves forward (the trigger
//! `approval_requests_guard` refuses anything else, and any change of what
//! was asked).

use crate::model::{
    ApprovalStatus, ApprovalView, IntegrationMode, OperationPolicy, Policy, PolicyInput,
};
use crate::operations::{self, Operation};
use bigdecimal::BigDecimal;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const NOT_FOUND: &str = "A jóváhagyási kérelem nem található";
pub const NOT_PENDING: &str = "Erről a kérelemről már döntöttek";
pub const EXPIRED: &str = "A kérelem lejárt; már nem hagyható jóvá";
pub const OWN_REQUEST: &str = "Egy kérelmet nem hagyhat jóvá az, aki benyújtotta";
pub const PERSON_ONLY: &str = "Kérelmet csak személy hagyhat jóvá vagy utasíthat el";
pub const UNKNOWN_OPERATION: &str = "Ismeretlen művelet";
pub const NO_AMOUNT: &str = "Ennél a műveletnél nem adható meg összeghatár";
pub const EXPIRY_RANGE: &str = "A lejárat 1 és 30 nap között legyen";
pub const UNKNOWN_MODE: &str = "Ismeretlen mód";
pub const INTEGRATION_NOT_FOUND: &str = "Az integráció nem található";
pub const BODY_CHANGED: &str = "A kérelem tartalma megváltozott; nem hajtható végre";

/// After this long, a request whose operation started and never finished
/// (the server stopped) is `unknown`.
pub const NOTE_TOO_LONG: &str = "A megjegyzés legfeljebb 1000 karakter lehet";
/// The longest note of a decision (also a check in the table).
pub const MAX_NOTE: usize = 1000;
pub const STALE_EXECUTING_MINUTES: i32 = 15;

#[derive(Debug)]
pub enum Fail {
    NotFound,
    Conflict(&'static str),
    Forbidden(&'static str),
    Invalid(&'static str, Option<String>),
    Repo(sqlx::Error),
}

impl From<sqlx::Error> for Fail {
    fn from(e: sqlx::Error) -> Self {
        Fail::Repo(e)
    }
}

pub type R<T> = Result<T, Fail>;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

async fn audit(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    actor_kind: &str,
    event: &str,
    subject: Uuid,
    detail: Value,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, subject_user_id, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(actor)
    .bind(actor_kind)
    .bind(event)
    .bind(subject)
    .bind(detail)
    .execute(conn)
    .await
    .map(|_| ())
}

// ---------------------------------------------------------------------------
// Policy
// ---------------------------------------------------------------------------

/// Why a request of a key needs approval.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    /// The integration's mode is `always`.
    Integration,
    /// The operation's policy, whatever the amount.
    Policy,
    /// The operation's policy, at or above this amount.
    Above(BigDecimal),
}

impl Rule {
    pub fn reason(&self) -> &'static str {
        match self {
            Rule::Integration => "integration",
            Rule::Policy => "policy",
            Rule::Above(_) => "amount",
        }
    }
}

/// The rule for a request of `integration` to `op`; `None`: it runs.
pub async fn rule(pool: &PgPool, integration: Uuid, op: &Operation) -> sqlx::Result<Option<Rule>> {
    let mode: Option<String> =
        sqlx::query_scalar("SELECT mode FROM approval_integration_modes WHERE integration_id = $1")
            .bind(integration)
            .fetch_optional(pool)
            .await?;
    if mode.as_deref() == Some("always") {
        return Ok(Some(Rule::Integration));
    }
    let stored: Option<(bool, Option<BigDecimal>)> =
        sqlx::query_as("SELECT required, min_amount FROM approval_policies WHERE operation = $1")
            .bind(op.key())
            .fetch_optional(pool)
            .await?;
    let (required, min) = stored.unwrap_or((op.default_required, None));
    Ok(match (required, min) {
        (false, _) => None,
        (true, Some(min)) if op.has_amount() => Some(Rule::Above(min)),
        (true, _) => Some(Rule::Policy),
    })
}

pub async fn policy(pool: &PgPool) -> R<Policy> {
    let expiry_days: i32 = sqlx::query_scalar("SELECT expiry_days FROM approval_settings")
        .fetch_one(pool)
        .await?;
    let stored: Vec<(String, bool, Option<BigDecimal>)> =
        sqlx::query_as("SELECT operation, required, min_amount FROM approval_policies")
            .fetch_all(pool)
            .await?;
    let operations = operations::OPERATIONS
        .iter()
        .filter(|op| op.built())
        .map(|op| {
            let key = op.key();
            let found = stored.iter().find(|(k, _, _)| *k == key);
            OperationPolicy {
                permission: op.permission().to_string(),
                required: found.map_or(op.default_required, |(_, r, _)| *r),
                default_required: op.default_required,
                has_amount: op.has_amount(),
                min_amount: found.and_then(|(_, _, m)| m.clone()),
                operation: key,
            }
        })
        .collect();
    let integrations: Vec<(Uuid, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT i.id, i.name, i.active, m.mode FROM integrations i
         LEFT JOIN approval_integration_modes m ON m.integration_id = i.id
         ORDER BY lower(i.name), i.id",
    )
    .fetch_all(pool)
    .await?;
    Ok(Policy {
        expiry_days,
        operations,
        integrations: integrations
            .into_iter()
            .map(|(id, name, active, mode)| IntegrationMode {
                integration_id: id,
                integration_name: name,
                active,
                mode: mode.unwrap_or_else(|| "company".into()),
            })
            .collect(),
    })
}

/// Saves the policy, with an audit entry of the old and new values.
pub async fn save_policy(conn: &mut PgConnection, actor: Uuid, input: &PolicyInput) -> R<()> {
    if !(1..=30).contains(&input.expiry_days) {
        return Err(Fail::Invalid(EXPIRY_RANGE, None));
    }
    for item in &input.operations {
        let op = operations::by_key(&item.operation)
            .ok_or_else(|| Fail::Invalid(UNKNOWN_OPERATION, Some(item.operation.clone())))?;
        if item.min_amount.is_some() && !op.has_amount() {
            return Err(Fail::Invalid(NO_AMOUNT, Some(item.operation.clone())));
        }
        if item
            .min_amount
            .as_ref()
            .is_some_and(|m| m < &BigDecimal::from(0))
        {
            return Err(Fail::Invalid(NO_AMOUNT, Some(item.operation.clone())));
        }
    }
    for item in &input.integrations {
        if !matches!(item.mode.as_str(), "company" | "always") {
            return Err(Fail::Invalid(UNKNOWN_MODE, Some(item.mode.clone())));
        }
    }
    let before: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'expiry_days', (SELECT expiry_days FROM approval_settings),
            'operations', COALESCE((SELECT jsonb_object_agg(operation,
                jsonb_build_object('required', required, 'min_amount', min_amount))
                FROM approval_policies), '{}'::jsonb),
            'integrations', COALESCE((SELECT jsonb_object_agg(integration_id, mode)
                FROM approval_integration_modes), '{}'::jsonb))",
    )
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE approval_settings SET expiry_days = $1, updated_by_id = $2, updated_at = now()",
    )
    .bind(input.expiry_days)
    .bind(actor)
    .execute(&mut *conn)
    .await?;
    for item in &input.operations {
        sqlx::query(
            "INSERT INTO approval_policies (operation, required, min_amount, updated_by_id)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (operation) DO UPDATE SET required = EXCLUDED.required,
                 min_amount = EXCLUDED.min_amount, updated_by_id = EXCLUDED.updated_by_id,
                 updated_at = now()",
        )
        .bind(&item.operation)
        .bind(item.required)
        .bind(item.min_amount.as_ref())
        .bind(actor)
        .execute(&mut *conn)
        .await?;
    }
    for item in &input.integrations {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM integrations WHERE id = $1)")
                .bind(item.integration_id)
                .fetch_one(&mut *conn)
                .await?;
        if !exists {
            return Err(Fail::Invalid(
                INTEGRATION_NOT_FOUND,
                Some(item.integration_id.to_string()),
            ));
        }
        sqlx::query(
            "INSERT INTO approval_integration_modes (integration_id, mode, updated_by_id)
             VALUES ($1, $2, $3)
             ON CONFLICT (integration_id) DO UPDATE SET mode = EXCLUDED.mode,
                 updated_by_id = EXCLUDED.updated_by_id, updated_at = now()",
        )
        .bind(item.integration_id)
        .bind(&item.mode)
        .bind(actor)
        .execute(&mut *conn)
        .await?;
    }
    let after: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'expiry_days', (SELECT expiry_days FROM approval_settings),
            'operations', COALESCE((SELECT jsonb_object_agg(operation,
                jsonb_build_object('required', required, 'min_amount', min_amount))
                FROM approval_policies), '{}'::jsonb),
            'integrations', COALESCE((SELECT jsonb_object_agg(integration_id, mode)
                FROM approval_integration_modes), '{}'::jsonb))",
    )
    .fetch_one(&mut *conn)
    .await?;
    if before != after {
        audit(
            conn,
            Some(actor),
            "user",
            "approval_policy_changed",
            actor,
            json!({"before": before, "after": after}),
        )
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    integration_id: Uuid,
    integration_name: String,
    key_id: Uuid,
    channel: String,
    operation: String,
    summary: Value,
    body: Vec<u8>,
    body_sha256: Vec<u8>,
    idempotency_key: Option<String>,
    reason: String,
    status: String,
    requested_at: chrono::DateTime<chrono::Utc>,
    expires_at: chrono::DateTime<chrono::Utc>,
    decided_by_id: Option<Uuid>,
    decided_by_name: Option<String>,
    decided_at: Option<chrono::DateTime<chrono::Utc>>,
    decision_note: String,
    result_status: Option<i16>,
    result_body: Option<Value>,
    finished_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<Row> for ApprovalView {
    fn from(r: Row) -> Self {
        ApprovalView {
            id: r.id,
            integration_id: r.integration_id,
            integration_name: r.integration_name,
            key_id: r.key_id,
            channel: r.channel,
            operation: r.operation,
            summary: r.summary,
            body: String::from_utf8_lossy(&r.body).into_owned(),
            body_sha256: hex(&r.body_sha256),
            idempotency_key: r.idempotency_key,
            reason: r.reason,
            status: r.status,
            requested_at: r.requested_at,
            expires_at: r.expires_at,
            decided_by_id: r.decided_by_id,
            decided_by_name: r.decided_by_name,
            decided_at: r.decided_at,
            decision_note: r.decision_note,
            result_status: r.result_status,
            result_body: r.result_body,
            finished_at: r.finished_at,
        }
    }
}

impl From<Row> for ApprovalStatus {
    fn from(r: Row) -> Self {
        ApprovalStatus {
            id: r.id,
            operation: r.operation,
            summary: r.summary,
            idempotency_key: r.idempotency_key,
            status: r.status,
            requested_at: r.requested_at,
            expires_at: r.expires_at,
            decided_at: r.decided_at,
            decision_note: r.decision_note,
            result_status: r.result_status,
            result_body: r.result_body,
            finished_at: r.finished_at,
        }
    }
}

const SELECT: &str =
    "SELECT r.id, r.integration_id, i.name AS integration_name, r.key_id, r.channel,
        r.method || ' ' || r.path AS operation, r.summary, r.body, r.body_sha256,
        r.idempotency_key, r.reason,
        CASE WHEN r.status = 'pending' AND r.expires_at <= now() THEN 'expired' ELSE r.status END
            AS status,
        r.requested_at, r.expires_at, r.decided_by_id,
        NULLIF(btrim(concat_ws(' ', u.first_name, u.last_name)), '') AS decided_by_name,
        r.decided_at, r.decision_note, r.result_status, r.result_body, r.finished_at
    FROM approval_requests r
    JOIN integrations i ON i.id = r.integration_id
    LEFT JOIN users u ON u.id = r.decided_by_id";

/// The filter of a list.
pub fn filter(status: Option<&str>) -> Option<&'static str> {
    Some(match status.unwrap_or("pending") {
        "pending" => "r.status = 'pending' AND r.expires_at > now()",
        "approved" => "r.status IN ('executing', 'executed', 'failed', 'unknown')",
        "rejected" => "r.status = 'rejected'",
        "expired" => "(r.status = 'expired' OR (r.status = 'pending' AND r.expires_at <= now()))",
        "cancelled" => "r.status = 'cancelled'",
        "all" => "true",
        _ => return None,
    })
}

pub async fn list(pool: &PgPool, status: Option<&str>) -> R<Vec<ApprovalView>> {
    let Some(filter) = filter(status) else {
        return Err(Fail::Invalid(UNKNOWN_MODE, status.map(str::to_string)));
    };
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE {filter} ORDER BY r.requested_at DESC, r.id DESC LIMIT 500"
    )))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

async fn row(conn: &mut PgConnection, id: Uuid) -> R<Row> {
    sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!("{SELECT} WHERE r.id = $1")))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Fail::NotFound)
}

pub async fn get(pool: &PgPool, id: Uuid) -> R<ApprovalView> {
    let mut conn = pool.acquire().await?;
    Ok(row(&mut conn, id).await?.into())
}

/// The status of a request of `integration`; another integration's request
/// is not found.
pub async fn status_of(pool: &PgPool, id: Uuid, integration: Uuid) -> R<ApprovalStatus> {
    let mut conn = pool.acquire().await?;
    let found = row(&mut conn, id).await?;
    if found.integration_id != integration {
        return Err(Fail::NotFound);
    }
    Ok(found.into())
}

pub async fn pending_count(pool: &PgPool) -> R<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM approval_requests WHERE status = 'pending' AND expires_at > now()",
    )
    .fetch_one(pool)
    .await?)
}

/// A request that came in.
#[derive(Debug, Clone)]
pub struct NewRequest {
    pub integration_id: Uuid,
    pub key_id: Uuid,
    pub channel: &'static str,
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
    pub summary: Value,
    pub idempotency_key: Option<String>,
    pub reason: &'static str,
}

#[derive(Debug)]
pub enum Created {
    New(ApprovalStatus),
    /// The same idempotency key and request as an earlier one.
    Existing(ApprovalStatus),
    /// The same idempotency key with another request.
    Reused,
}

/// Stores a request, or finds the one with its idempotency key.
pub async fn create(pool: &PgPool, new: &NewRequest) -> R<Created> {
    let hash = sha256(&new.body);
    for _ in 0..3 {
        let mut tx = pool.begin().await?;
        if let Some(key) = &new.idempotency_key {
            let found: Option<(Uuid, Vec<u8>, String, String)> = sqlx::query_as(
                "SELECT id, body_sha256, method, path FROM approval_requests
                 WHERE integration_id = $1 AND idempotency_key = $2",
            )
            .bind(new.integration_id)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some((id, stored, method, path)) = found {
                if stored != hash || method != new.method || path != new.path {
                    return Ok(Created::Reused);
                }
                return Ok(Created::Existing(row(&mut tx, id).await?.into()));
            }
        }
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO approval_requests (integration_id, key_id, channel, method, path, body,
                 body_sha256, summary, idempotency_key, reason, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                 now() + make_interval(days => (SELECT expiry_days FROM approval_settings)))
             ON CONFLICT (integration_id, idempotency_key) WHERE idempotency_key IS NOT NULL
             DO NOTHING RETURNING id",
        )
        .bind(new.integration_id)
        .bind(new.key_id)
        .bind(new.channel)
        .bind(&new.method)
        .bind(&new.path)
        .bind(&new.body)
        .bind(&hash)
        .bind(&new.summary)
        .bind(new.idempotency_key.as_deref())
        .bind(new.reason)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(id) = id else {
            // The same key at the same moment: read it again.
            continue;
        };
        audit(
            &mut tx,
            Some(new.integration_id),
            "integration",
            "approval_requested",
            new.integration_id,
            json!({
                "approval_id": id,
                "operation": format!("{} {}", new.method, new.path),
                "key_id": new.key_id,
                "channel": new.channel,
                "reason": new.reason,
            }),
        )
        .await?;
        let created = row(&mut tx, id).await?;
        tx.commit().await?;
        return Ok(Created::New(created.into()));
    }
    Err(Fail::Conflict(NOT_PENDING))
}

/// What runs once a person approved.
#[derive(Debug, Clone)]
pub struct Approved {
    pub id: Uuid,
    pub integration_id: Uuid,
    pub key_id: Uuid,
    pub channel: String,
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

type Locked = (
    Uuid,
    Uuid,
    String,
    String,
    String,
    Vec<u8>,
    Vec<u8>,
    String,
    bool,
);

/// The request locked for a decision: still pending and not expired (an
/// expired one is marked so, committed, and refused), and not decided by
/// its own integration or by anything but a person.
async fn lock_pending(
    pool: &PgPool,
    id: Uuid,
    actor: Uuid,
) -> R<(sqlx::Transaction<'static, sqlx::Postgres>, Locked)> {
    let mut tx = pool.begin().await?;
    let found: Option<Locked> = sqlx::query_as(
        "SELECT integration_id, key_id, channel, method, path, body, body_sha256, status,
                expires_at <= now()
         FROM approval_requests WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let locked = found.ok_or(Fail::NotFound)?;
    if locked.7 != "pending" {
        return Err(Fail::Conflict(NOT_PENDING));
    }
    if locked.8 {
        sqlx::query(
            "UPDATE approval_requests SET status = 'expired', decided_at = now() WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        audit(
            &mut tx,
            None,
            "system",
            "approval_expired",
            locked.0,
            json!({"approval_id": id, "operation": format!("{} {}", locked.3, locked.4)}),
        )
        .await?;
        tx.commit().await?;
        return Err(Fail::Conflict(EXPIRED));
    }
    // Four eyes: never the integration itself, only a person.
    if actor == locked.0 {
        return Err(Fail::Forbidden(OWN_REQUEST));
    }
    let person: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND kind = 'person')")
            .bind(actor)
            .fetch_one(&mut *tx)
            .await?;
    if !person {
        return Err(Fail::Forbidden(PERSON_ONLY));
    }
    if sha256(&locked.5) != locked.6 {
        return Err(Fail::Conflict(BODY_CHANGED));
    }
    Ok((tx, locked))
}

fn check_note(note: &str) -> R<()> {
    if note.chars().count() > MAX_NOTE {
        return Err(Fail::Invalid(NOTE_TOO_LONG, None));
    }
    Ok(())
}

/// Approves a pending request: it becomes `executing`, with the approver,
/// in one transaction; a second approver at the same moment waits for the
/// lock and finds it decided.
pub async fn approve(pool: &PgPool, id: Uuid, actor: Uuid, note: &str) -> R<Approved> {
    check_note(note)?;
    let (mut tx, locked) = lock_pending(pool, id, actor).await?;
    let (integration_id, key_id, channel, method, path, body, ..) = locked;
    sqlx::query(
        "UPDATE approval_requests
         SET status = 'executing', decided_by_id = $2, decided_at = now(), decision_note = $3
         WHERE id = $1",
    )
    .bind(id)
    .bind(actor)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        Some(actor),
        "user",
        "approval_approved",
        integration_id,
        json!({"approval_id": id, "operation": format!("{method} {path}"), "note": note}),
    )
    .await?;
    tx.commit().await?;
    Ok(Approved {
        id,
        integration_id,
        key_id,
        channel,
        method,
        path,
        body,
    })
}

/// Rejects a pending request; nothing runs.
pub async fn reject(pool: &PgPool, id: Uuid, actor: Uuid, note: &str) -> R<()> {
    check_note(note)?;
    let (mut tx, locked) = lock_pending(pool, id, actor).await?;
    sqlx::query(
        "UPDATE approval_requests
         SET status = 'rejected', decided_by_id = $2, decided_at = now(), decision_note = $3
         WHERE id = $1",
    )
    .bind(id)
    .bind(actor)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        Some(actor),
        "user",
        "approval_rejected",
        locked.0,
        json!({"approval_id": id, "operation": format!("{} {}", locked.3, locked.4), "note": note}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Stores the answer of the operation that ran: `executed` for a 2xx,
/// else `failed`; the audit entry is the integration's, which it ran as.
pub async fn finish(pool: &PgPool, approved: &Approved, status: u16, body: &Value) -> R<()> {
    let mut tx = pool.begin().await?;
    let outcome = if (200..300).contains(&status) {
        "executed"
    } else {
        "failed"
    };
    sqlx::query(
        "UPDATE approval_requests
         SET status = $2, result_status = $3, result_body = $4, finished_at = now()
         WHERE id = $1 AND status = 'executing'",
    )
    .bind(approved.id)
    .bind(outcome)
    .bind(status as i16)
    .bind(body)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        Some(approved.integration_id),
        "integration",
        "approval_executed",
        approved.integration_id,
        json!({
            "approval_id": approved.id,
            "operation": format!("{} {}", approved.method, approved.path),
            "key_id": approved.key_id,
            "status": status,
            "outcome": outcome,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The job: pending requests past their expiry become `expired`, and
/// requests left `executing` by a stopped server `unknown`; each with an
/// audit entry. How many changed.
pub async fn expire_due(pool: &PgPool) -> sqlx::Result<u64> {
    let mut tx = pool.begin().await?;
    let expired: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "UPDATE approval_requests SET status = 'expired', decided_at = now()
         WHERE status = 'pending' AND expires_at <= now()
         RETURNING id, integration_id, method || ' ' || path",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (id, integration, operation) in &expired {
        audit(
            &mut tx,
            None,
            "system",
            "approval_expired",
            *integration,
            json!({"approval_id": id, "operation": operation}),
        )
        .await?;
    }
    let stale: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "UPDATE approval_requests SET status = 'unknown'
         WHERE status = 'executing' AND decided_at <= now() - make_interval(mins => $1)
         RETURNING id, integration_id, method || ' ' || path",
    )
    .bind(STALE_EXECUTING_MINUTES)
    .fetch_all(&mut *tx)
    .await?;
    for (id, integration, operation) in &stale {
        audit(
            &mut tx,
            None,
            "system",
            "approval_executed",
            *integration,
            json!({"approval_id": id, "operation": operation, "outcome": "unknown"}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok((expired.len() + stale.len()) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_filters_are_fixed() {
        for status in [
            "pending",
            "approved",
            "rejected",
            "expired",
            "cancelled",
            "all",
        ] {
            assert!(filter(Some(status)).is_some(), "{status}");
        }
        assert_eq!(filter(None), filter(Some("pending")));
        assert!(filter(Some("1; DROP TABLE x")).is_none());
    }

    #[test]
    fn the_reasons_are_those_of_the_table() {
        assert_eq!(Rule::Integration.reason(), "integration");
        assert_eq!(Rule::Policy.reason(), "policy");
        assert_eq!(Rule::Above(BigDecimal::from(1)).reason(), "amount");
        assert_eq!(hex(&[0, 255]), "00ff");
        assert_eq!(sha256(b"").len(), 32);
    }
}
