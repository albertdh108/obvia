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
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::common::config::{AppConfig, ClientIpHeader, SecurityConfig};

static SETTINGS: OnceLock<SecurityConfig> = OnceLock::new();
static NOT_INSTALLED: LazyLock<SecurityConfig> = LazyLock::new(|| SecurityConfig {
    rate_limits: crate::common::config::RateLimits {
        auth_requests_per_ip_per_minute: 0,
        login_failures_per_account_and_ip: 0,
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

/// The longest e-mail address accepted anywhere (RFC 5321: 254 octets);
/// a longer one is refused before any other work.
pub const MAX_EMAIL_BYTES: usize = 254;

pub fn email_too_long(email: &str) -> bool {
    email.len() > MAX_EMAIL_BYTES
}

/// The client's address: the connection's, or, when the connection comes
/// from a trusted proxy, the address in the configured header
/// (`client_ip_header`). A client cannot choose its address by sending
/// these headers itself.
pub fn client_ip(headers: &HeaderMap, peer: Option<IpAddr>) -> IpAddr {
    let settings = settings();
    client_ip_with(
        &settings.trusted_proxies,
        settings.client_ip_header,
        headers,
        peer,
    )
}

static WARNED_UNTRUSTED: AtomicBool = AtomicBool::new(false);

pub fn client_ip_with(
    trusted: &[ipnetwork::IpNetwork],
    which: ClientIpHeader,
    headers: &HeaderMap,
    peer: Option<IpAddr>,
) -> IpAddr {
    let is_trusted = |ip: &IpAddr| trusted.iter().any(|net| net.contains(*ip));
    let Some(peer) = peer.map(|ip| ip.to_canonical()) else {
        // No connection info: only in tests that call the router directly.
        return IpAddr::V4(Ipv4Addr::LOCALHOST);
    };
    if !is_trusted(&peer) {
        if (headers.contains_key("x-forwarded-for") || headers.contains_key("x-real-ip"))
            && !WARNED_UNTRUSTED.swap(true, Ordering::Relaxed)
        {
            tracing::warn!(
                %peer,
                "X-Forwarded-For or X-Real-IP from an address that is not in \
                 [security] trusted_proxies: ignored, the connection's address counts. \
                 Behind a reverse proxy, add the proxy's network there, or every client \
                 shares the proxy's rate limits (docs/security.md, \"Logins\"; logged once)"
            );
        }
        return peer;
    }
    match which {
        ClientIpHeader::XForwardedFor => {
            // Right to left: each trusted hop vouches for the one before it;
            // the first untrusted address is the client. An entry that does
            // not parse ends the walk at the last address that did.
            let hops: Vec<&str> = headers
                .get_all("x-forwarded-for")
                .iter()
                .map(|v| v.to_str().unwrap_or(""))
                .flat_map(|v| v.split(','))
                .collect();
            let mut client = peer;
            for hop in hops.iter().rev() {
                if !is_trusted(&client) {
                    break;
                }
                match hop.trim().parse::<IpAddr>() {
                    Ok(ip) => client = ip.to_canonical(),
                    Err(_) => break,
                }
            }
            client
        }
        ClientIpHeader::XRealIp => headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<IpAddr>().ok())
            .map(|ip| ip.to_canonical())
            .unwrap_or(peer),
    }
}

/// The key of a client address in the counters: IPv4 as is, IPv6 by its
/// /64 (one subscriber usually has a whole /64).
pub fn ip_key(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let s = v6.segments();
            format!("{}/64", Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
    }
}

/// The most keys one counter holds; when full, the oldest window is
/// dropped, so a flood of new keys cannot grow the memory without bound.
pub const MAX_KEYS: usize = 100_000;

/// Per key: the start of its window, its count, and until when it is
/// locked.
#[derive(Clone, Copy)]
struct Entry {
    start: Instant,
    count: u32,
    locked_until: Option<Instant>,
}

/// Counts events per key in a fixed window that starts at the key's first
/// event; a key can also be locked for a while. Keys whose window and lock
/// have passed are pruned at most once per window; at [`MAX_KEYS`] the
/// oldest goes.
pub struct WindowCounter {
    state: Mutex<CounterState>,
    max_keys: usize,
}

/// The entries per key; when last pruned.
type CounterState = (HashMap<String, Entry>, Instant);

impl Default for WindowCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowCounter {
    pub fn new() -> Self {
        Self::with_capacity(MAX_KEYS)
    }

    pub fn with_capacity(max_keys: usize) -> Self {
        WindowCounter {
            state: Mutex::new((HashMap::new(), Instant::now())),
            max_keys: max_keys.max(1),
        }
    }

    fn with<R>(&self, window: Duration, key: &str, f: impl FnOnce(&mut Entry, Instant) -> R) -> R {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let (seen, pruned) = &mut *state;
        let now = Instant::now();
        let live = |e: &Entry| {
            now.duration_since(e.start) < window || e.locked_until.is_some_and(|t| t > now)
        };
        if now.duration_since(*pruned) >= window {
            seen.retain(|_, e| live(e));
            *pruned = now;
        }
        if !seen.contains_key(key) && seen.len() >= self.max_keys {
            seen.retain(|_, e| live(e));
            *pruned = now;
            if seen.len() >= self.max_keys
                && let Some(oldest) = seen
                    .iter()
                    .min_by_key(|(_, e)| e.start)
                    .map(|(k, _)| k.clone())
            {
                seen.remove(&oldest);
            }
        }
        let entry = seen.entry(key.to_string()).or_insert(Entry {
            start: now,
            count: 0,
            locked_until: None,
        });
        if entry.locked_until.is_some_and(|t| t <= now) {
            // The lock has passed: a fresh window.
            *entry = Entry {
                start: now,
                count: 0,
                locked_until: None,
            };
        } else if entry.locked_until.is_none() && now.duration_since(entry.start) >= window {
            *entry = Entry {
                start: now,
                count: 0,
                locked_until: None,
            };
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
            if entry.count >= limit {
                Err(secs_until(entry.start + window, now))
            } else {
                entry.count += 1;
                Ok(())
            }
        })
    }

    /// Counts one failure; at the `limit`-th failure within `window` the
    /// key is locked for `lock` from now.
    pub fn fail(&self, limit: u32, window: Duration, lock: Duration, key: &str) {
        if limit == 0 {
            return;
        }
        self.with(window, key, |entry, now| {
            if entry.locked_until.is_some() {
                return;
            }
            entry.count = entry.count.saturating_add(1);
            if entry.count >= limit {
                entry.locked_until = Some(now + lock);
            }
        });
    }

    /// `Err(seconds until the lock ends)` while the key is locked.
    pub fn locked(&self, window: Duration, key: &str) -> Result<(), u64> {
        self.with(window, key, |entry, now| match entry.locked_until {
            Some(until) if until > now => Err(secs_until(until, now)),
            _ => Ok(()),
        })
    }

    /// Forgets the key (after a successful login).
    pub fn clear(&self, key: &str) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.0.remove(key);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.state.lock().unwrap().0.len()
    }
}

fn secs_until(end: Instant, now: Instant) -> u64 {
    end.saturating_duration_since(now).as_secs().max(1)
}

/// Failed logins per account and client address.
pub static LOGIN_FAILURES_AT: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);
/// Failed logins per account, from all addresses.
pub static LOGIN_FAILURES: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);
/// Password-reset e-mails per account.
pub static PASSWORD_RESETS: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);
/// Requests per client address to the authentication endpoints.
static AUTH_REQUESTS: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);

/// The key of an account in the counters: a hash of the lower-case
/// address, so a key has a fixed size and the map holds no addresses.
pub fn account_key(email: &str) -> String {
    let digest = Sha256::digest(email.trim().to_lowercase().as_bytes());
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

fn lockout() -> Duration {
    Duration::from_secs(u64::from(settings().rate_limits.login_lockout_minutes) * 60)
}

/// `Err(minutes)` while the account is locked by failed logins, from this
/// address or from all addresses together.
pub fn login_locked(email: &str, ip: IpAddr) -> Result<(), i64> {
    let account = account_key(email);
    let window = lockout();
    LOGIN_FAILURES_AT
        .locked(window, &format!("{account}|{}", ip_key(ip)))
        .and_then(|()| LOGIN_FAILURES.locked(window, &account))
        .map_err(|secs| secs.div_ceil(60) as i64)
}

pub fn login_failed(email: &str, ip: IpAddr) {
    let limits = &settings().rate_limits;
    let account = account_key(email);
    let window = lockout();
    LOGIN_FAILURES_AT.fail(
        limits.login_failures_per_account_and_ip,
        window,
        window,
        &format!("{account}|{}", ip_key(ip)),
    );
    LOGIN_FAILURES.fail(limits.login_failures_per_account, window, window, &account);
}

/// After a correct login: the failures from this address are forgotten;
/// the account-wide count stays (a guesser elsewhere keeps their count).
pub fn login_succeeded(email: &str, ip: IpAddr) {
    LOGIN_FAILURES_AT.clear(&format!("{}|{}", account_key(email), ip_key(ip)));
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
        if let Err(secs) = AUTH_REQUESTS.hit(limit, Duration::from_secs(60), &ip_key(ip)) {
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

    const XFF: ClientIpHeader = ClientIpHeader::XForwardedFor;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn a_direct_client_cannot_choose_its_address() {
        let peer = ip("203.0.113.7");
        let spoofed = with_headers(&[("x-forwarded-for", "1.2.3.4"), ("x-real-ip", "5.6.7.8")]);
        assert_eq!(client_ip_with(&[], XFF, &spoofed, Some(peer)), peer);
        let trusted = nets(&["127.0.0.1/32"]);
        assert_eq!(client_ip_with(&trusted, XFF, &spoofed, Some(peer)), peer);
        assert_eq!(
            client_ip_with(&trusted, ClientIpHeader::XRealIp, &spoofed, Some(peer)),
            peer
        );
    }

    #[test]
    fn behind_a_trusted_proxy_the_last_untrusted_hop_counts() {
        let proxy = ip("127.0.0.1");
        let trusted = nets(&["127.0.0.1/32", "10.0.0.0/8"]);
        // The client put a fake address first; the proxies appended the
        // real one.
        let h = with_headers(&[("x-forwarded-for", "1.2.3.4, 198.51.100.9, 10.1.2.3")]);
        assert_eq!(
            client_ip_with(&trusted, XFF, &h, Some(proxy)),
            ip("198.51.100.9")
        );
        // Two header lines count as one list.
        let h = with_headers(&[
            ("x-forwarded-for", "1.2.3.4"),
            ("x-forwarded-for", "198.51.100.9"),
        ]);
        assert_eq!(
            client_ip_with(&trusted, XFF, &h, Some(proxy)),
            ip("198.51.100.9")
        );
        assert_eq!(
            client_ip_with(&trusted, XFF, &HeaderMap::new(), Some(proxy)),
            proxy
        );
    }

    #[test]
    fn only_the_configured_header_is_read() {
        let proxy = ip("10.0.0.2");
        let trusted = nets(&["10.0.0.0/8"]);
        let h = with_headers(&[("x-real-ip", "198.51.100.10")]);
        // No fallback from X-Forwarded-For to X-Real-IP.
        assert_eq!(client_ip_with(&trusted, XFF, &h, Some(proxy)), proxy);
        assert_eq!(
            client_ip_with(&trusted, ClientIpHeader::XRealIp, &h, Some(proxy)),
            ip("198.51.100.10")
        );
        let h = with_headers(&[("x-forwarded-for", "198.51.100.11")]);
        assert_eq!(
            client_ip_with(&trusted, ClientIpHeader::XRealIp, &h, Some(proxy)),
            proxy
        );
    }

    #[test]
    fn the_walk_stops_at_an_entry_that_does_not_parse() {
        let proxy = ip("10.0.0.2");
        let trusted = nets(&["10.0.0.0/8"]);
        // "garbage" sits between: the address left of it is not reached.
        let h = with_headers(&[("x-forwarded-for", "198.51.100.9, garbage, 10.0.0.5")]);
        assert_eq!(
            client_ip_with(&trusted, XFF, &h, Some(proxy)),
            ip("10.0.0.5")
        );
        let h = with_headers(&[("x-forwarded-for", "198.51.100.9, unknown")]);
        assert_eq!(client_ip_with(&trusted, XFF, &h, Some(proxy)), proxy);
    }

    #[test]
    fn mapped_ipv4_addresses_are_canonical() {
        let trusted = nets(&["10.0.0.0/8"]);
        let peer = ip("::ffff:10.0.0.2");
        let h = with_headers(&[("x-forwarded-for", "::ffff:198.51.100.9")]);
        assert_eq!(
            client_ip_with(&trusted, XFF, &h, Some(peer)),
            ip("198.51.100.9")
        );
        assert_eq!(
            client_ip_with(&[], XFF, &HeaderMap::new(), Some(ip("::ffff:203.0.113.7"))),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn ipv6_counts_by_its_64() {
        assert_eq!(ip_key(ip("2001:db8:1:2:aaaa::1")), "2001:db8:1:2::/64");
        assert_eq!(
            ip_key(ip("2001:db8:1:2:bbbb::9")),
            ip_key(ip("2001:db8:1:2:aaaa::1"))
        );
        assert_ne!(ip_key(ip("2001:db8:1:3::1")), ip_key(ip("2001:db8:1:2::1")));
        assert_eq!(ip_key(ip("203.0.113.7")), "203.0.113.7");
        assert_eq!(ip_key(ip("::ffff:203.0.113.7")), "203.0.113.7");
    }

    #[test]
    fn account_keys_have_a_fixed_size_and_ignore_case() {
        let long = "a".repeat(5000);
        assert_eq!(account_key(&long).len(), 32);
        assert_eq!(
            account_key(" Anna@Example.com "),
            account_key("anna@example.com")
        );
        assert_ne!(
            account_key("anna@example.com"),
            account_key("bert@example.com")
        );
        assert!(email_too_long(&format!("{}@example.com", "a".repeat(243))));
        assert!(!email_too_long(&format!("{}@example.com", "a".repeat(242))));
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
        assert!(c.hit(0, w, "a").is_ok());
        c.clear("a");
        assert!(c.hit(3, w, "a").is_ok());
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

    #[test]
    fn the_lock_lasts_its_full_time_from_the_last_failure() {
        let c = WindowCounter::new();
        let window = Duration::from_millis(200);
        let lock = Duration::from_millis(300);
        c.fail(2, window, lock, "x");
        assert!(c.locked(window, "x").is_ok());
        // The threshold failure late in the window: the lock still runs
        // its whole time from here, past the end of the window.
        std::thread::sleep(Duration::from_millis(150));
        c.fail(2, window, lock, "x");
        assert!(c.locked(window, "x").is_err());
        std::thread::sleep(Duration::from_millis(150));
        assert!(c.locked(window, "x").is_err(), "unlocked with the window");
        // Failures while locked do not extend it.
        c.fail(2, window, lock, "x");
        std::thread::sleep(Duration::from_millis(200));
        assert!(c.locked(window, "x").is_ok());
        c.fail(2, window, lock, "x");
        assert!(
            c.locked(window, "x").is_ok(),
            "a fresh window after the lock"
        );
    }

    #[test]
    fn a_counter_never_holds_more_than_its_capacity() {
        let c = WindowCounter::with_capacity(3);
        let w = Duration::from_secs(60);
        for key in ["a", "b", "c", "d", "e"] {
            assert!(c.hit(5, w, key).is_ok());
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(c.len(), 3);
        // The oldest went: "a" starts over (with it kept, a limit of 1
        // would refuse it now).
        assert!(c.hit(1, w, "a").is_ok());
        assert_eq!(c.len(), 3);
    }

    #[test]
    fn a_lock_per_address_leaves_other_addresses_alone() {
        // Without install(): limits off, nothing locks.
        let at = ip("198.51.100.20");
        for _ in 0..20 {
            login_failed("off@example.com", at);
        }
        assert!(login_locked("off@example.com", at).is_ok());
        // The counters themselves, with limits.
        let account = account_key("carla@example.com");
        let window = Duration::from_secs(60);
        let here = format!("{account}|{}", ip_key(at));
        let there = format!("{account}|{}", ip_key(ip("203.0.113.30")));
        let c = WindowCounter::new();
        for _ in 0..3 {
            c.fail(3, window, window, &here);
        }
        assert!(c.locked(window, &here).is_err());
        assert!(c.locked(window, &there).is_ok());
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
