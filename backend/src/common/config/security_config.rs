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

//! `[security]` in the config file (docs/security.md): the proxies whose
//! client address is trusted, the security headers and the rate limits.
//! The section and each key are optional.

use ipnetwork::IpNetwork;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SecurityConfig {
    /// The reverse proxies in front of the server (addresses or networks,
    /// e.g. `["127.0.0.1/32", "172.16.0.0/12"]`). Only when the connection
    /// comes from one of them are `X-Forwarded-For` and `X-Real-IP` read;
    /// otherwise the address of the connection is the client's. Empty: the
    /// headers are never read.
    pub trusted_proxies: Vec<IpNetwork>,
    /// `Strict-Transport-Security` max-age in seconds on every API
    /// response; 0 leaves the header out. Browsers ignore it over plain
    /// HTTP.
    pub hsts_max_age_secs: u64,
    pub rate_limits: RateLimits,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        SecurityConfig {
            trusted_proxies: Vec::new(),
            hsts_max_age_secs: 31_536_000,
            rate_limits: RateLimits::default(),
        }
    }
}

/// The in-process limits of the authentication endpoints. They come on top
/// of the limits in the account event log (per address, in the database)
/// and the lock of the second factor (5 wrong codes, 15 minutes).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RateLimits {
    /// Requests per client address per minute to the public and
    /// authentication endpoints (login, register, password reset, e-mail
    /// verification, refresh, invitations, second-factor setup); 0: off.
    pub auth_requests_per_ip_per_minute: u32,
    /// Failed logins (unknown address, wrong password or code) per account
    /// before further attempts are refused for `login_lockout_minutes`;
    /// 0: off.
    pub login_failures_per_account: u32,
    pub login_lockout_minutes: u32,
    /// Password-reset e-mails per account per hour; more requests are
    /// answered as usual but send nothing; 0: off.
    pub password_resets_per_account_per_hour: u32,
}

impl Default for RateLimits {
    fn default() -> Self {
        RateLimits {
            auth_requests_per_ip_per_minute: 30,
            login_failures_per_account: 10,
            login_lockout_minutes: 15,
            password_resets_per_account_per_hour: 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_the_section_and_overrides() {
        let parsed: SecurityConfig = serde_json::from_str("{}").unwrap();
        assert!(parsed.trusted_proxies.is_empty());
        assert_eq!(parsed.hsts_max_age_secs, 31_536_000);
        assert_eq!(parsed.rate_limits.login_failures_per_account, 10);
        let parsed: SecurityConfig = serde_json::from_str(
            r#"{"trusted_proxies": ["127.0.0.1/32", "10.0.0.0/8"],
                "rate_limits": {"login_failures_per_account": 3}}"#,
        )
        .unwrap();
        assert_eq!(parsed.trusted_proxies.len(), 2);
        assert_eq!(parsed.rate_limits.login_failures_per_account, 3);
        assert_eq!(parsed.rate_limits.login_lockout_minutes, 15);
    }
}
