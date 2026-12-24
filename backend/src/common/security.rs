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

//! Request-level protections (docs/security.md): the client address behind
//! a trusted proxy, the in-process rate limits of the authentication
//! endpoints and the security headers of the API.
//!
//! The settings are installed once at start ([`install`]); without it (the
//! tests that call the router directly) the defaults of [`SecurityConfig`]
//! apply with the rate limits off, so tests do not throttle one another.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::common::config::{AppConfig, SecurityConfig};

static SETTINGS: OnceLock<SecurityConfig> = OnceLock::new();
static NOT_INSTALLED: LazyLock<SecurityConfig> = LazyLock::new(|| SecurityConfig {
    rate_limits: crate::common::config::RateLimits {
        auth_requests_per_ip_per_minute: 0,
        login_failures_per_account: 0,
        login_lockout_minutes: 15,
        password_resets_per_account_per_hour: 0,
    },
    ..SecurityConfig::default()
});

/// Installs the `[security]` settings; the first call wins.
pub fn install(config: &AppConfig) {
    let _ = SETTINGS.set(config.security().clone());
}

pub fn settings() -> &'static SecurityConfig {
    SETTINGS.get().unwrap_or(&NOT_INSTALLED)
}

/// The client's address: the connection's, or, when the connection comes
/// from a trusted proxy, the last address in `X-Forwarded-For` that is not
/// itself a trusted proxy (then `X-Real-IP`). A client cannot choose its
/// address by sending these headers itself.
pub fn client_ip(headers: &HeaderMap, peer: Option<IpAddr>) -> IpAddr {
    client_ip_with(&settings().trusted_proxies, headers, peer)
}

pub fn client_ip_with(
    trusted: &[ipnetwork::IpNetwork],
    headers: &HeaderMap,
    peer: Option<IpAddr>,
) -> IpAddr {
    let is_trusted = |ip: &IpAddr| trusted.iter().any(|net| net.contains(*ip));
    let Some(peer) = peer else {
        // No connection info: only in tests that call the router directly.
        return IpAddr::V4(Ipv4Addr::LOCALHOST);
    };
    if !is_trusted(&peer) {
        return peer;
    }
    let forwarded: Vec<IpAddr> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|s| s.trim().parse::<IpAddr>().ok())
        .collect();
    if let Some(ip) = forwarded.iter().rev().find(|ip| !is_trusted(ip)) {
        return *ip;
    }
    if let Some(ip) = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<IpAddr>().ok())
    {
        return ip;
    }
    forwarded.first().copied().unwrap_or(peer)
}

/// Counts events per key in a fixed window that starts at the key's first
/// event. Keys whose window has passed are pruned at most once per window.
pub struct WindowCounter {
    state: Mutex<CounterState>,
}

/// Per key the start of its window and its count; when last pruned.
type CounterState = (HashMap<String, (Instant, u32)>, Instant);

impl Default for WindowCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowCounter {
    pub fn new() -> Self {
        WindowCounter {
            state: Mutex::new((HashMap::new(), Instant::now())),
        }
    }

    fn with<R>(
        &self,
        window: Duration,
        key: &str,
        f: impl FnOnce(&mut (Instant, u32), Instant) -> R,
    ) -> R {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let (seen, pruned) = &mut *state;
        let now = Instant::now();
        if now.duration_since(*pruned) >= window {
            seen.retain(|_, (at, _)| now.duration_since(*at) < window);
            *pruned = now;
        }
        let entry = seen.entry(key.to_string()).or_insert((now, 0));
        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }
        f(entry, now)
    }

    /// Counts one event; `Err(seconds until the window ends)` when the key
    /// already had `limit` events in the window (the event is not counted).
    pub fn hit(&self, limit: u32, window: Duration, key: &str) -> Result<(), u64> {
        if limit == 0 {
            return Ok(());
        }
        self.with(window, key, |entry, now| {
            if entry.1 >= limit {
                Err(retry_after(entry.0, window, now))
            } else {
                entry.1 += 1;
                Ok(())
            }
        })
    }

    /// `Err(seconds)` when the key reached `limit` in its window, without
    /// counting.
    pub fn check(&self, limit: u32, window: Duration, key: &str) -> Result<(), u64> {
        if limit == 0 {
            return Ok(());
        }
        self.with(window, key, |entry, now| {
            if entry.1 >= limit {
                Err(retry_after(entry.0, window, now))
            } else {
                Ok(())
            }
        })
    }

    /// Counts one event without refusing.
    pub fn record(&self, window: Duration, key: &str) {
        self.with(window, key, |entry, _| entry.1 = entry.1.saturating_add(1));
    }

    /// Forgets the key (after a successful login).
    pub fn clear(&self, key: &str) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.0.remove(key);
    }
}

fn retry_after(start: Instant, window: Duration, now: Instant) -> u64 {
    (start + window)
        .saturating_duration_since(now)
        .as_secs()
        .max(1)
}

/// Failed logins per account (lower-case e-mail address).
pub static LOGIN_FAILURES: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);
/// Password-reset e-mails per account.
pub static PASSWORD_RESETS: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);
/// Requests per client address to the authentication endpoints.
static AUTH_REQUESTS: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);

/// The key of an account in the counters.
pub fn account_key(email: &str) -> String {
    email.trim().to_lowercase()
}

/// `Err(minutes)` while the account is locked by failed logins.
pub fn login_locked(email: &str) -> Result<(), i64> {
    let limits = &settings().rate_limits;
    LOGIN_FAILURES
        .check(
            limits.login_failures_per_account,
            Duration::from_secs(u64::from(limits.login_lockout_minutes) * 60),
            &account_key(email),
        )
        .map_err(|secs| secs.div_ceil(60) as i64)
}

pub fn login_failed(email: &str) {
    let limits = &settings().rate_limits;
    if limits.login_failures_per_account == 0 {
        return;
    }
    LOGIN_FAILURES.record(
        Duration::from_secs(u64::from(limits.login_lockout_minutes) * 60),
        &account_key(email),
    );
}

pub fn login_succeeded(email: &str) {
    LOGIN_FAILURES.clear(&account_key(email));
}

/// Whether another password-reset e-mail may go to this account now.
pub fn password_reset_allowed(email: &str) -> bool {
    PASSWORD_RESETS
        .hit(
            settings().rate_limits.password_resets_per_account_per_hour,
            Duration::from_secs(3600),
            &account_key(email),
        )
        .is_ok()
}

/// Middleware of the public and authentication routes: at most
/// `auth_requests_per_ip_per_minute` requests per client address, then 429
/// with `Retry-After`.
pub async fn throttle(req: Request, next: Next) -> Response {
    let limit = settings().rate_limits.auth_requests_per_ip_per_minute;
    if limit > 0 {
        let peer = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(addr)| addr.ip());
        let ip = client_ip(req.headers(), peer);
        if let Err(secs) = AUTH_REQUESTS.hit(limit, Duration::from_secs(60), &ip.to_string()) {
            tracing::warn!(%ip, "authentication requests throttled");
            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                axum::Json(json!({
                    "error": { "message": "Túl sok kérés; próbálja újra később" }
                })),
            )
                .into_response();
            if let Ok(value) = HeaderValue::from_str(&secs.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
            return response;
        }
    }
    next.run(req).await
}

/// The Content-Security-Policy of the API: its responses are data, never a
/// page, so nothing may load and no page may frame them.
pub const API_CSP: &str =
    "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// Security headers on every API response.
pub async fn headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(API_CSP),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    let max_age = settings().hsts_max_age_secs;
    if max_age > 0
        && let Ok(value) = HeaderValue::from_str(&format!("max-age={max_age}"))
    {
        headers.insert(header::STRICT_TRANSPORT_SECURITY, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nets(list: &[&str]) -> Vec<ipnetwork::IpNetwork> {
        list.iter().map(|s| s.parse().unwrap()).collect()
    }

    fn with_headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.append(
                axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                v.parse().unwrap(),
            );
        }
        map
    }

    #[test]
    fn a_direct_client_cannot_choose_its_address() {
        let peer: IpAddr = "203.0.113.7".parse().unwrap();
        let spoofed = with_headers(&[("x-forwarded-for", "1.2.3.4"), ("x-real-ip", "5.6.7.8")]);
        assert_eq!(client_ip_with(&[], &spoofed, Some(peer)), peer);
        let trusted = nets(&["127.0.0.1/32"]);
        assert_eq!(client_ip_with(&trusted, &spoofed, Some(peer)), peer);
    }

    #[test]
    fn behind_a_trusted_proxy_the_last_untrusted_hop_counts() {
        let proxy: IpAddr = "127.0.0.1".parse().unwrap();
        let trusted = nets(&["127.0.0.1/32", "10.0.0.0/8"]);
        // The client put a fake address first; the proxies appended the
        // real one.
        let h = with_headers(&[("x-forwarded-for", "1.2.3.4, 198.51.100.9, 10.1.2.3")]);
        assert_eq!(
            client_ip_with(&trusted, &h, Some(proxy)),
            "198.51.100.9".parse::<IpAddr>().unwrap()
        );
        let h = with_headers(&[("x-real-ip", "198.51.100.10")]);
        assert_eq!(
            client_ip_with(&trusted, &h, Some(proxy)),
            "198.51.100.10".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            client_ip_with(&trusted, &HeaderMap::new(), Some(proxy)),
            proxy
        );
    }

    #[test]
    fn the_window_counter_refuses_after_the_limit_and_clears() {
        let c = WindowCounter::new();
        let w = Duration::from_secs(60);
        for _ in 0..3 {
            assert!(c.hit(3, w, "a").is_ok());
        }
        let secs = c.hit(3, w, "a").unwrap_err();
        assert!((1..=60).contains(&secs));
        assert!(c.hit(3, w, "b").is_ok());
        c.record(w, "x");
        c.record(w, "x");
        assert!(c.check(2, w, "x").is_err());
        c.clear("x");
        assert!(c.check(2, w, "x").is_ok());
        assert!(c.hit(0, w, "a").is_ok());
    }

    #[test]
    fn the_window_restarts() {
        let c = WindowCounter::new();
        let w = Duration::from_millis(30);
        assert!(c.hit(1, w, "a").is_ok());
        assert!(c.hit(1, w, "a").is_err());
        std::thread::sleep(Duration::from_millis(40));
        assert!(c.hit(1, w, "a").is_ok());
    }

    #[tokio::test]
    async fn api_responses_carry_the_security_headers() {
        let response = headers(Response::new(axum::body::Body::empty())).await;
        let h = response.headers();
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["x-frame-options"], "DENY");
        assert_eq!(h["content-security-policy"], API_CSP);
        assert_eq!(h["referrer-policy"], "no-referrer");
        assert_eq!(h["cache-control"], "no-store");
        assert_eq!(h["strict-transport-security"], "max-age=31536000");
    }
}
