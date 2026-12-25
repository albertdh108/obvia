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

//! Webhook subscriptions and their delivery log (`docs/webhooks.md`). A
//! subscription belongs to an integration: it receives only the events
//! whose module its integration may view (checked when it is saved and at
//! every dispatch). Its signing secret is shown once, when it is made or
//! renewed, and stored sealed (`common::secrets`).

use crate::delivery::{UrlProblem, check_url, forbidden_ip};
use crate::repository::{Fail, LOCK, R, audit, check_name};
use chrono::{DateTime, Utc};
use obvia::access::Permission;
use obvia::access::roles::Granted;
use obvia::integrations::outbox::permission_for;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeSet;
use std::net::IpAddr;
use utoipa::ToSchema;
use uuid::Uuid;

pub const WEBHOOK_NOT_FOUND: &str = "A webhook nem található";
pub const DELIVERY_NOT_FOUND: &str = "A kézbesítés nem található";
pub const WEBHOOK_NAME_REQUIRED: &str = "A webhook neve kötelező (legfeljebb 100 karakter)";
pub const URL_INVALID: &str = "A webhook címe egy érvényes https:// URL legyen";
pub const URL_NOT_PUBLIC: &str = "A webhook címe nem mutathat belső hálózatra";
pub const EVENT_REQUIRED: &str = "Egy webhooknak legalább egy eseménye van";
pub const EVENT_UNKNOWN: &str = "Ismeretlen esemény";
pub const EVENT_NOT_VISIBLE: &str = "Az integráció szerepkörei nem látják ezt az eseményt";
pub const STILL_PENDING: &str = "Ez a kézbesítés még folyamatban van";
const INTEGRATION_NOT_FOUND: &str = crate::repository::NOT_FOUND;

/// The secret shown once: `whsec_` and 64 hex digits.
pub fn new_secret() -> String {
    let bytes: [u8; 32] = rand::rng().random();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("whsec_{hex}")
}

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct WebhookView {
    pub id: Uuid,
    pub integration_id: Uuid,
    pub integration_name: String,
    pub name: String,
    pub url: String,
    pub events: Vec<String>,
    pub active: bool,
    pub pending: i64,
    pub dead: i64,
    pub last_delivered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq, sqlx::FromRow)]
pub struct DeliveryView {
    pub id: Uuid,
    pub event_id: Uuid,
    pub event_type: String,
    /// `pending`, `delivered` or `dead`.
    pub status: String,
    pub attempts: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub response_status: Option<i32>,
    pub last_error: Option<String>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// The body as sent.
    pub body: Value,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct WebhookInput {
    /// Absent when creating.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// The integration it belongs to; only when creating.
    #[serde(default)]
    pub integration_id: Option<Uuid>,
    pub name: String,
    /// `https://...`; `http://` only where the server allows local
    /// webhooks (development).
    pub url: String,
    pub events: Vec<String>,
    /// Absent when creating (a new webhook is active).
    #[serde(default)]
    pub active: Option<bool>,
    /// When changing: a new signing secret, shown once.
    #[serde(default)]
    pub new_secret: bool,
}

/// A webhook with its secret, in the answer that made or renewed it only.
#[derive(Debug, Serialize, ToSchema)]
pub struct SavedWebhook {
    pub webhook: WebhookView,
    /// Shown once; `null` when the secret did not change.
    pub secret: Option<String>,
}

type ViewRow = (
    Uuid,
    Uuid,
    String,
    String,
    String,
    Vec<String>,
    bool,
    i64,
    i64,
    Option<DateTime<Utc>>,
    DateTime<Utc>,
);

const VIEW: &str = "SELECT s.id, s.integration_id, i.name, s.name, s.url, s.events, s.active,
        (SELECT count(*) FROM webhook_deliveries d WHERE d.subscription_id = s.id AND d.status = 'pending'),
        (SELECT count(*) FROM webhook_deliveries d WHERE d.subscription_id = s.id AND d.status = 'dead'),
        (SELECT max(d.delivered_at) FROM webhook_deliveries d WHERE d.subscription_id = s.id),
        s.created_at
     FROM webhook_subscriptions s JOIN integrations i ON i.id = s.integration_id
     WHERE s.deleted_at IS NULL AND ($1::uuid IS NULL OR s.id = $1)
     ORDER BY lower(i.name), lower(s.name), s.id";

fn view(
    (
        id,
        integration_id,
        integration_name,
        name,
        url,
        events,
        active,
        pending,
        dead,
        last,
        created_at,
    ): ViewRow,
) -> WebhookView {
    WebhookView {
        id,
        integration_id,
        integration_name,
        name,
        url,
        events,
        active,
        pending,
        dead,
        last_delivered_at: last,
        created_at,
    }
}

pub async fn list(db: &PgPool) -> R<Vec<WebhookView>> {
    let rows: Vec<ViewRow> = sqlx::query_as(VIEW)
        .bind(None::<Uuid>)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(view).collect())
}

async fn one(conn: &mut PgConnection, id: Uuid) -> R<WebhookView> {
    let row: Option<ViewRow> = sqlx::query_as(VIEW)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    row.map(view).ok_or(Fail::NotFound(WEBHOOK_NOT_FOUND))
}

/// The last 100 deliveries of a webhook, newest first.
pub async fn deliveries(db: &PgPool, subscription: Uuid) -> R<Vec<DeliveryView>> {
    Ok(sqlx::query_as(
        "SELECT id, event_id, event_type, status, attempts, next_attempt_at, last_attempt_at,
                response_status, last_error, delivered_at, created_at, body
         FROM webhook_deliveries WHERE subscription_id = $1
         ORDER BY created_at DESC, id DESC LIMIT 100",
    )
    .bind(subscription)
    .fetch_all(db)
    .await?)
}

/// What the integration's roles hold.
async fn granted_of(conn: &mut PgConnection, integration: Uuid) -> R<Granted> {
    let rows: Vec<(bool, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT r.all_permissions, rp.module, rp.action FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         LEFT JOIN role_permissions rp ON rp.role_id = r.id
         WHERE ur.user_id = $1",
    )
    .bind(integration)
    .fetch_all(&mut *conn)
    .await?;
    let mut granted = Granted {
        all: false,
        pairs: BTreeSet::new(),
    };
    for (all, module, action) in rows {
        granted.all |= all;
        if let (Some(m), Some(a)) = (module, action) {
            granted.pairs.insert((m, a));
        }
    }
    Ok(granted)
}

fn check_target(url: &str, allow_local: bool) -> R<String> {
    let url = url.trim();
    let (_, host, _) = check_url(url, allow_local).map_err(|problem| match problem {
        UrlProblem::Malformed | UrlProblem::Scheme | UrlProblem::Credentials => {
            Fail::Invalid(URL_INVALID, None)
        }
    })?;
    if url.len() > 2000 {
        return Err(Fail::Invalid(URL_INVALID, None));
    }
    // The job checks every resolved address before each attempt; refuse
    // the obvious ones here already.
    let local_name = host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost");
    let local_ip = host.parse::<IpAddr>().is_ok_and(forbidden_ip);
    if !allow_local && (local_name || local_ip) {
        return Err(Fail::Invalid(URL_NOT_PUBLIC, None));
    }
    Ok(url.to_string())
}

/// The events, known, unique, and visible to the integration and to the
/// actor.
fn check_events(events: &[String], integration: &Granted, actor: &Granted) -> R<Vec<String>> {
    let wanted: BTreeSet<&str> = events.iter().map(|e| e.trim()).collect();
    if wanted.is_empty() {
        return Err(Fail::Invalid(EVENT_REQUIRED, None));
    }
    for event in &wanted {
        let Some(permission) = permission_for(event) else {
            return Err(Fail::Invalid(EVENT_UNKNOWN, Some(event.to_string())));
        };
        if integration.all || !integration.allows(permission) {
            return Err(Fail::Invalid(EVENT_NOT_VISIBLE, Some(event.to_string())));
        }
        if !actor.allows(permission) {
            let Permission::Grant(m, a) = permission else {
                unreachable!("an event's permission is a grant")
            };
            return Err(Fail::NotHeld(format!("{}:{}", m.key(), a.key())));
        }
    }
    Ok(wanted.into_iter().map(str::to_string).collect())
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

pub async fn create(
    conn: &mut PgConnection,
    actor: Uuid,
    actor_granted: &Granted,
    input: &WebhookInput,
    allow_local: bool,
) -> R<SavedWebhook> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let integration = input
        .integration_id
        .ok_or(Fail::NotFound(INTEGRATION_NOT_FOUND))?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM integrations WHERE id = $1)")
            .bind(integration)
            .fetch_one(&mut *conn)
            .await?;
    if !exists {
        return Err(Fail::NotFound(INTEGRATION_NOT_FOUND));
    }
    let name = check_name(&input.name, WEBHOOK_NAME_REQUIRED)?;
    let url = check_target(&input.url, allow_local)?;
    let granted = granted_of(conn, integration).await?;
    let events = check_events(&input.events, &granted, actor_granted)?;
    let id = Uuid::now_v7();
    let secret = new_secret();
    let sealed = obvia::common::secrets::installed().seal(id, &secret);
    sqlx::query(
        "INSERT INTO webhook_subscriptions (id, integration_id, name, url, events, secret, created_by_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(integration)
    .bind(&name)
    .bind(&url)
    .bind(&events)
    .bind(&sealed)
    .bind(actor)
    .execute(&mut *conn)
    .await?;
    audit(
        conn,
        actor,
        "webhook_created",
        integration,
        json!({ "webhook": id, "name": name, "host": host_of(&url), "events": events }),
    )
    .await?;
    Ok(SavedWebhook {
        webhook: one(conn, id).await?,
        secret: Some(secret),
    })
}

pub async fn update(
    conn: &mut PgConnection,
    actor: Uuid,
    actor_granted: &Granted,
    input: &WebhookInput,
    allow_local: bool,
) -> R<SavedWebhook> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let id = input.id.ok_or(Fail::NotFound(WEBHOOK_NOT_FOUND))?;
    let integration: Uuid = sqlx::query_scalar(
        "SELECT integration_id FROM webhook_subscriptions WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(Fail::NotFound(WEBHOOK_NOT_FOUND))?;
    let name = check_name(&input.name, WEBHOOK_NAME_REQUIRED)?;
    let url = check_target(&input.url, allow_local)?;
    let granted = granted_of(conn, integration).await?;
    let events = check_events(&input.events, &granted, actor_granted)?;
    let active = input.active.unwrap_or(true);
    let secret = input.new_secret.then(new_secret);
    sqlx::query(
        "UPDATE webhook_subscriptions SET name = $2, url = $3, events = $4, active = $5,
             secret = COALESCE($6, secret), updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(&url)
    .bind(&events)
    .bind(active)
    .bind(
        secret
            .as_ref()
            .map(|s| obvia::common::secrets::installed().seal(id, s)),
    )
    .execute(&mut *conn)
    .await?;
    audit(
        conn,
        actor,
        "webhook_changed",
        integration,
        json!({
            "webhook": id, "name": name, "host": host_of(&url), "events": events,
            "active": active, "new_secret": secret.is_some(),
        }),
    )
    .await?;
    Ok(SavedWebhook {
        webhook: one(conn, id).await?,
        secret,
    })
}

/// Deletes a webhook: it receives nothing more; its log is kept until it
/// is cleaned up.
pub async fn delete(conn: &mut PgConnection, actor: Uuid, id: Uuid) -> R<()> {
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "UPDATE webhook_subscriptions SET deleted_at = now(), active = false, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL RETURNING integration_id, name",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let (integration, name) = row.ok_or(Fail::NotFound(WEBHOOK_NOT_FOUND))?;
    sqlx::query(
        "UPDATE webhook_deliveries SET status = 'dead', last_error = 'webhook deleted'
         WHERE subscription_id = $1 AND status = 'pending'",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    audit(
        conn,
        actor,
        "webhook_deleted",
        integration,
        json!({ "webhook": id, "name": name }),
    )
    .await
}

/// Sends a delivered or dead delivery again, as soon as the job runs.
pub async fn resend(conn: &mut PgConnection, actor: Uuid, delivery: Uuid) -> R<DeliveryView> {
    let row: Option<(String, Uuid, Uuid)> = sqlx::query_as(
        "SELECT d.status, d.subscription_id, s.integration_id FROM webhook_deliveries d
         JOIN webhook_subscriptions s ON s.id = d.subscription_id AND s.deleted_at IS NULL
         WHERE d.id = $1 FOR UPDATE OF d",
    )
    .bind(delivery)
    .fetch_optional(&mut *conn)
    .await?;
    let (status, subscription, integration) = row.ok_or(Fail::NotFound(DELIVERY_NOT_FOUND))?;
    if status == "pending" {
        return Err(Fail::Conflict(STILL_PENDING));
    }
    sqlx::query(
        "UPDATE webhook_deliveries SET status = 'pending', attempts = 0, next_attempt_at = now(),
             last_error = NULL
         WHERE id = $1",
    )
    .bind(delivery)
    .execute(&mut *conn)
    .await?;
    audit(
        conn,
        actor,
        "webhook_changed",
        integration,
        json!({ "webhook": subscription, "resent": delivery }),
    )
    .await?;
    Ok(sqlx::query_as(
        "SELECT id, event_id, event_type, status, attempts, next_attempt_at, last_attempt_at,
                response_status, last_error, delivered_at, created_at, body
         FROM webhook_deliveries WHERE id = $1",
    )
    .bind(delivery)
    .fetch_one(&mut *conn)
    .await?)
}
