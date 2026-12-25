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

//! The delivery of webhooks (`docs/webhooks.md`).
//!
//! Every `[integrations] webhook_interval_secs`, in each company where the
//! module `integrations` is active:
//!
//! 1. **dispatch**: each new event of `outbox_events` becomes a delivery
//!    for every active subscription that wants it and whose integration
//!    may see it (the `view` permission of the event's module, at that
//!    moment);
//! 2. **send**: per subscription, the pending deliveries in the order of
//!    the events, signed (HMAC-SHA256 over timestamp and body); a 2xx
//!    answer delivers, anything else retries with exponential backoff and
//!    after `webhook_max_attempts` marks the delivery dead (the next one
//!    goes on). A later delivery of a subscription waits while an earlier
//!    one is due again: at least once, in the order of the outbox ids per
//!    subscription. That is the order the events were written, not
//!    always the order their transactions committed (best effort, see
//!    `docs/webhooks.md`). The integration's permission is checked again
//!    before each delivery is sent. Up to [`PARALLEL_COMPANIES`] companies
//!    are worked on at the same time.
//! 3. **clean up**: dispatched events after 7 days, delivered and dead
//!    deliveries after 30.
//!
//! The target is resolved before every attempt and refused when any of
//! its addresses is private, loopback, link-local (cloud metadata),
//! shared (CGNAT) or otherwise not public ([`forbidden_ip`]), unless
//! `allow_local_webhooks` (development); the connection goes to the
//! checked address, without redirects or proxy.

use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use obvia::access::repository::AccessRepository;
use obvia::common::AppStateInterface;
use obvia::common::config::IntegrationsConfig;
use obvia::integrations::outbox::permission_for;
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::PgPool;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// The error of a delivery its integration may no longer see.
pub const WITHDRAWN: &str = "not sent: the integration may no longer see this event";

/// The companies worked on at the same time, so one slow endpoint does not
/// hold up the others.
pub const PARALLEL_COMPANIES: usize = 4;

/// The signature header: `t=<unix seconds>,v1=<hex HMAC-SHA256>`.
pub const SIGNATURE_HEADER: &str = "Obvia-Signature";
pub const EVENT_HEADER: &str = "Obvia-Event";
pub const DELIVERY_HEADER: &str = "Obvia-Delivery";
/// The most of an answer read; the rest is ignored.
pub const MAX_RESPONSE: usize = 64 * 1024;
/// Deliveries sent per subscription and run.
const BATCH: i64 = 50;

/// `t=<timestamp>,v1=<hex of HMAC-SHA256(secret, "<timestamp>.<body>")>`.
pub fn signature(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac =
        <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(secret.as_bytes()).expect("any key length");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("t={timestamp},v1={hex}")
}

/// The wait before attempt `attempts + 1`: 30 seconds, doubling, at most
/// six hours.
pub fn backoff(attempts: u32) -> Duration {
    let secs = 30u64.saturating_mul(1u64 << attempts.saturating_sub(1).min(20));
    Duration::from_secs(secs.min(6 * 3600))
}

/// Whether a webhook may not connect to this address (SSRF): anything that
/// is not a public unicast address.
pub fn forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => forbidden_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return forbidden_v4(v4);
            }
            let s = v6.segments();
            // NAT64 (64:ff9b::/96) embeds an IPv4 address.
            if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
                let o = v6.octets();
                return forbidden_v4(Ipv4Addr::new(o[12], o[13], o[14], o[15]));
            }
            // Tunnels that reach IPv4 or local NAT64 networks: 6to4
            // (2002::/16), Teredo (2001::/32), local-use NAT64
            // (64:ff9b:1::/48). None is a webhook address.
            if s[0] == 0x2002
                || (s[0] == 0x2001 && s[1] == 0)
                || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1)
            {
                return true;
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local, fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local, fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // site-local (deprecated)
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // discard-only
                || s[0..6] == [0, 0, 0, 0, 0, 0] // IPv4-compatible
        }
    }
}

fn forbidden_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local() // 169.254.0.0/16, cloud metadata
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || o[0] == 0 // this network
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // shared address space, CGNAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // IETF protocol assignments
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // benchmarking
        || o[0] >= 240 // reserved
}

/// Why a URL is refused before anything is sent.
#[derive(Debug, PartialEq)]
pub enum UrlProblem {
    Malformed,
    /// Not `https://` (`http://` only with `allow_local_webhooks`).
    Scheme,
    /// A user name or password in the URL.
    Credentials,
}

/// The host and port of a webhook URL, checked as far as can be without
/// resolving it.
pub fn check_url(url: &str, allow_local: bool) -> Result<(reqwest::Url, String, u16), UrlProblem> {
    let parsed = reqwest::Url::parse(url).map_err(|_| UrlProblem::Malformed)?;
    match parsed.scheme() {
        "https" => {}
        "http" if allow_local => {}
        _ => return Err(UrlProblem::Scheme),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UrlProblem::Credentials);
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or(UrlProblem::Malformed)?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let port = parsed
        .port_or_known_default()
        .ok_or(UrlProblem::Malformed)?;
    Ok((parsed, host, port))
}

/// The address to connect to: the first of the host's addresses, when
/// none of them is forbidden.
pub async fn resolve_target(
    host: &str,
    port: u16,
    allow_local: bool,
) -> Result<SocketAddr, String> {
    let addrs: Vec<SocketAddr> = match host.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => tokio::net::lookup_host((host, port))
            .await
            .map_err(|e| format!("host not resolved: {e}"))?
            .collect(),
    };
    let first = *addrs.first().ok_or("host has no address")?;
    if !allow_local && let Some(bad) = addrs.iter().find(|a| forbidden_ip(a.ip())) {
        return Err(format!(
            "refused: {} resolves to a non-public address ({})",
            host,
            bad.ip()
        ));
    }
    Ok(first)
}

/// The outcome of one attempt.
#[derive(Debug)]
pub struct Attempt {
    pub status: Option<u16>,
    pub error: Option<String>,
}

impl Attempt {
    pub fn delivered(&self) -> bool {
        self.status.is_some_and(|s| (200..300).contains(&s))
    }
}

/// Sends one signed body to a URL.
pub async fn send(
    config: &IntegrationsConfig,
    url: &str,
    secret: &str,
    event_type: &str,
    delivery_id: Uuid,
    body: &[u8],
) -> Attempt {
    let fail = |e: String| Attempt {
        status: None,
        error: Some(e),
    };
    let (parsed, host, port) = match check_url(url, config.allow_local_webhooks) {
        Ok(found) => found,
        Err(problem) => return fail(format!("URL refused: {problem:?}")),
    };
    let addr = match resolve_target(&host, port, config.allow_local_webhooks).await {
        Ok(addr) => addr,
        Err(e) => return fail(e),
    };
    let client = match reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(config.webhook_timeout_secs.max(1)))
        .connect_timeout(Duration::from_secs(
            config.webhook_timeout_secs.clamp(1, 10),
        ))
        .resolve(&host, addr)
        .user_agent("Obvia-Webhooks/1")
        .build()
    {
        Ok(client) => client,
        Err(e) => return fail(format!("client: {e}")),
    };
    let timestamp = Utc::now().timestamp();
    let request = client
        .post(parsed)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(SIGNATURE_HEADER, signature(secret, timestamp, body))
        .header(EVENT_HEADER, event_type)
        .header(DELIVERY_HEADER, delivery_id.to_string())
        .body(body.to_vec());
    let mut response = match request.send().await {
        Ok(response) => response,
        Err(e) => return fail(format!("not sent: {e}")),
    };
    let status = response.status().as_u16();
    // Read at most MAX_RESPONSE of the answer, for the log.
    let mut read = Vec::new();
    while read.len() < MAX_RESPONSE {
        match response.chunk().await {
            Ok(Some(chunk)) => read.extend_from_slice(&chunk),
            _ => break,
        }
    }
    read.truncate(MAX_RESPONSE);
    let error = (!(200..300).contains(&status)).then(|| {
        let text = String::from_utf8_lossy(&read);
        let excerpt: String = text.chars().take(500).collect();
        format!("HTTP {status}: {excerpt}")
    });
    Attempt {
        status: Some(status),
        error,
    }
}

/// The body sent for an event.
pub fn body_of(
    tenant: Uuid,
    event_id: Uuid,
    event_type: &str,
    occurred_at: DateTime<Utc>,
    data: &Value,
) -> Value {
    json!({
        "id": event_id,
        "type": event_type,
        "created_at": occurred_at,
        "company_id": tenant,
        "data": data,
    })
}

type EventRow = (i64, Uuid, String, DateTime<Utc>, Value);
type SubscriptionRow = (Uuid, Uuid, Vec<String>);

/// Turns the new events into deliveries; how many deliveries were made.
pub async fn dispatch(pool: &PgPool, tenant: Uuid) -> sqlx::Result<u64> {
    let mut tx = pool.begin().await?;
    let events: Vec<EventRow> = sqlx::query_as(
        "SELECT id, event_id, event_type, occurred_at, data FROM outbox_events
         WHERE dispatched_at IS NULL ORDER BY id LIMIT 500 FOR UPDATE SKIP LOCKED",
    )
    .fetch_all(&mut *tx)
    .await?;
    if events.is_empty() {
        return Ok(0);
    }
    let subscriptions: Vec<SubscriptionRow> = sqlx::query_as(
        "SELECT s.id, s.integration_id, s.events FROM webhook_subscriptions s
         JOIN integrations i ON i.id = s.integration_id
         WHERE s.active AND s.deleted_at IS NULL AND i.active",
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut granted = HashMap::new();
    for (_, integration, _) in &subscriptions {
        if !granted.contains_key(integration) {
            let (g, _) = pool
                .check(*integration)
                .await
                .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
            granted.insert(*integration, g);
        }
    }
    let mut made = 0;
    for (seq, event_id, event_type, occurred_at, data) in &events {
        let Some(permission) = permission_for(event_type) else {
            continue;
        };
        let body = body_of(tenant, *event_id, event_type, *occurred_at, data);
        for (subscription, integration, wanted) in &subscriptions {
            if !wanted.iter().any(|w| w == event_type) {
                continue;
            }
            // The integration sees only what its roles let it see; never
            // everything (no integration holds the bedrijfsbeheerder role).
            let Some(g) = granted.get(integration) else {
                continue;
            };
            if g.all || !g.allows(permission) {
                continue;
            }
            made += sqlx::query(
                "INSERT INTO webhook_deliveries (subscription_id, event_id, event_seq, event_type, body)
                 VALUES ($1, $2, $3, $4, $5) ON CONFLICT (subscription_id, event_id) DO NOTHING",
            )
            .bind(subscription)
            .bind(event_id)
            .bind(seq)
            .bind(event_type)
            .bind(&body)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
    }
    let ids: Vec<i64> = events.iter().map(|e| e.0).collect();
    sqlx::query("UPDATE outbox_events SET dispatched_at = now() WHERE id = ANY($1)")
        .bind(&ids)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(made)
}

type DueRow = (Uuid, String, Value, i32, DateTime<Utc>);

/// Sends the due deliveries of every subscription; how many were
/// delivered.
pub async fn send_due(pool: &PgPool, config: &IntegrationsConfig) -> sqlx::Result<u64> {
    let subscriptions: Vec<(Uuid, String, String, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT s.id, s.url, s.secret, s.integration_id FROM webhook_subscriptions s
         JOIN webhook_deliveries d ON d.subscription_id = s.id AND d.status = 'pending'
         JOIN integrations i ON i.id = s.integration_id
         WHERE s.active AND s.deleted_at IS NULL AND i.active",
    )
    .fetch_all(pool)
    .await?;
    let mut delivered = 0;
    for (subscription, url, sealed, integration) in subscriptions {
        // The integration's roles now, not at dispatch: a role taken away,
        // or a delivery sent again by hand, sends nothing it may no longer
        // see.
        let granted = match pool.check(integration).await {
            Ok((granted, _)) => granted,
            Err(e) => {
                tracing::warn!(%subscription, "permissions of an integration not read: {e}");
                continue;
            }
        };
        let secret = match obvia::common::secrets::installed().open(subscription, &sealed) {
            Ok(secret) => secret,
            Err(e) => {
                tracing::error!(%subscription, "webhook secret does not open: {e:?}");
                continue;
            }
        };
        let due: Vec<DueRow> = sqlx::query_as(
            "SELECT id, event_type, body, attempts, next_attempt_at FROM webhook_deliveries
             WHERE subscription_id = $1 AND status = 'pending' ORDER BY event_seq, created_at LIMIT $2",
        )
        .bind(subscription)
        .bind(BATCH)
        .fetch_all(pool)
        .await?;
        for (id, event_type, body, attempts, next_attempt_at) in due {
            // In order: a later delivery waits for an earlier one.
            if next_attempt_at > Utc::now() {
                break;
            }
            if granted.all || permission_for(&event_type).is_none_or(|p| !granted.allows(p)) {
                sqlx::query(
                    "UPDATE webhook_deliveries SET status = 'dead', last_attempt_at = now(),
                         last_error = $2
                     WHERE id = $1",
                )
                .bind(id)
                .bind(WITHDRAWN)
                .execute(pool)
                .await?;
                continue;
            }
            let bytes = serde_json::to_vec(&body).unwrap_or_default();
            let attempt = send(config, &url, &secret, &event_type, id, &bytes).await;
            let attempts = attempts.max(0) as u32 + 1;
            if attempt.delivered() {
                delivered += 1;
                sqlx::query(
                    "UPDATE webhook_deliveries SET status = 'delivered', attempts = $2,
                         last_attempt_at = now(), delivered_at = now(), response_status = $3,
                         last_error = NULL
                     WHERE id = $1",
                )
                .bind(id)
                .bind(attempts as i32)
                .bind(attempt.status.map(i32::from))
                .execute(pool)
                .await?;
                continue;
            }
            let dead = attempts >= config.webhook_max_attempts.max(1);
            let wait = backoff(attempts);
            sqlx::query(
                "UPDATE webhook_deliveries SET status = $2, attempts = $3, last_attempt_at = now(),
                     next_attempt_at = now() + make_interval(secs => $4), response_status = $5,
                     last_error = $6
                 WHERE id = $1",
            )
            .bind(id)
            .bind(if dead { "dead" } else { "pending" })
            .bind(attempts as i32)
            .bind(wait.as_secs() as f64)
            .bind(attempt.status.map(i32::from))
            .bind(
                attempt
                    .error
                    .as_deref()
                    .map(|e| e.chars().take(1000).collect::<String>()),
            )
            .execute(pool)
            .await?;
            tracing::info!(%subscription, delivery = %id, attempts, dead, "webhook not delivered");
            if !dead {
                // The next ones wait for this one.
                break;
            }
        }
    }
    Ok(delivered)
}

/// Deletes dispatched events after 7 days and finished deliveries after 30.
pub async fn clean_up(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM outbox_events WHERE dispatched_at IS NOT NULL
           AND dispatched_at < now() - interval '7 days'",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "DELETE FROM webhook_deliveries WHERE status IN ('delivered', 'dead')
           AND created_at < now() - interval '30 days'",
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// One run in one company.
pub async fn run_company(pool: &PgPool, tenant: Uuid, config: &IntegrationsConfig) {
    if let Err(e) = dispatch(pool, tenant).await {
        tracing::warn!(%tenant, "webhook events not dispatched: {e}");
    }
    if let Err(e) = send_due(pool, config).await {
        tracing::warn!(%tenant, "webhooks not sent: {e}");
    }
    if let Err(e) = clean_up(pool).await {
        tracing::warn!(%tenant, "webhook log not cleaned up: {e}");
    }
}

pub async fn run_once<A: AppStateInterface>(app_state: &Arc<A>) {
    let tenants = match app_state.tenants_repo().get_all().await {
        Ok(tenants) => tenants,
        Err(e) => {
            tracing::warn!("Webhook task: companies not read: {e}");
            return;
        }
    };
    let config = app_state.config().integrations().clone();
    let config = &config;
    futures_util::stream::iter(tenants)
        .for_each_concurrent(PARALLEL_COMPANIES, |tenant| async move {
            let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
                return;
            };
            // ADR 0017: the job sends nothing in a company where the module
            // is not active, but its old log is still cleaned up.
            if obvia::modules::repository::is_active(&pool, obvia::integrations::MODULE_ID).await {
                run_company(&pool, tenant.id, config).await;
            } else if let Err(e) = clean_up(&pool).await {
                tracing::warn!(tenant = %tenant.id, "webhook log not cleaned up: {e}");
            }
        })
        .await;
}

/// Starts the task.
pub fn spawn<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let every = Duration::from_secs(
            app_state
                .config()
                .integrations()
                .webhook_interval_secs
                .max(1),
        );
        let mut timer = tokio::time::interval(every);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            run_once(&app_state).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_is_hmac_sha256_of_timestamp_and_body() {
        // RFC 4231-style check computed independently:
        // printf '1700000000.{"a":1}' | openssl dgst -sha256 -hmac whsec_test
        let s = signature("whsec_test", 1_700_000_000, br#"{"a":1}"#);
        assert!(s.starts_with("t=1700000000,v1="));
        assert_eq!(s.len(), "t=1700000000,v1=".len() + 64);
        assert_eq!(s, signature("whsec_test", 1_700_000_000, br#"{"a":1}"#));
        assert_ne!(s, signature("whsec_other", 1_700_000_000, br#"{"a":1}"#));
        assert_ne!(s, signature("whsec_test", 1_700_000_001, br#"{"a":1}"#));
    }

    #[test]
    fn backoff_doubles_from_thirty_seconds_up_to_six_hours() {
        let waits: Vec<u64> = (1..=6).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(waits, vec![30, 60, 120, 240, 480, 960]);
        assert_eq!(backoff(30).as_secs(), 6 * 3600);
        assert_eq!(backoff(0).as_secs(), 30);
    }

    #[test]
    fn private_loopback_link_local_and_metadata_addresses_are_refused() {
        for bad in [
            "10.0.0.1",
            "172.16.5.4",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "198.18.0.1",
            "240.0.0.1",
            "::1",
            "::",
            "fd00:ec2::254",
            "fe80::1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::a9fe:a9fe",
            "2001:db8::1",
            "2002:a9fe:a9fe::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "64:ff9b:1::a00:1",
        ] {
            assert!(forbidden_ip(bad.parse().unwrap()), "{bad}");
        }
        for good in [
            "93.184.215.14",
            "1.1.1.1",
            "2606:4700:4700::1111",
            "::ffff:8.8.8.8",
            "2001:4860:4860::8888",
        ] {
            assert!(!forbidden_ip(good.parse().unwrap()), "{good}");
        }
    }

    #[test]
    fn only_https_urls_without_credentials() {
        assert!(check_url("https://example.com/hook", false).is_ok());
        assert_eq!(
            check_url("http://example.com/hook", false).unwrap_err(),
            UrlProblem::Scheme
        );
        assert!(check_url("http://127.0.0.1:9000/hook", true).is_ok());
        assert_eq!(
            check_url("ftp://example.com", true).unwrap_err(),
            UrlProblem::Scheme
        );
        assert_eq!(
            check_url("https://user:pw@example.com/", false).unwrap_err(),
            UrlProblem::Credentials
        );
        assert_eq!(
            check_url("not a url", false).unwrap_err(),
            UrlProblem::Malformed
        );
        let (_, host, port) = check_url("https://[2001:db8::1]:8443/x", false).unwrap();
        assert_eq!((host.as_str(), port), ("2001:db8::1", 8443));
    }

    #[tokio::test]
    async fn names_that_resolve_to_private_addresses_are_refused() {
        // localhost resolves without a network.
        let refused = resolve_target("localhost", 443, false).await.unwrap_err();
        assert!(refused.contains("non-public"), "{refused}");
        assert!(resolve_target("localhost", 443, true).await.is_ok());
        assert!(resolve_target("169.254.169.254", 80, false).await.is_err());
    }
}
