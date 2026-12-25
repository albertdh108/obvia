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

use serde::Deserialize;

/// The integration API (`[integrations]` in the config file; the section
/// and each key are optional): API keys, idempotency, webhooks and the
/// data export (`docs/integrations.md`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct IntegrationsConfig {
    /// Requests per minute one API key may make; then 429 with
    /// `Retry-After`. 0: no limit.
    pub key_requests_per_minute: u32,
    /// How long a stored response of an `Idempotency-Key` is replayed.
    pub idempotency_ttl_hours: u32,
    /// Seconds a webhook receiver has to answer.
    pub webhook_timeout_secs: u64,
    /// Attempts of one delivery before it is marked dead.
    pub webhook_max_attempts: u32,
    /// Seconds between two runs of the delivery job.
    pub webhook_interval_secs: u64,
    /// Development only: allow `http://` webhooks to loopback hosts and
    /// targets in private, loopback and link-local ranges. Never on a
    /// server reachable from outside: it opens the server's own network to
    /// whoever may create a webhook (SSRF).
    pub allow_local_webhooks: bool,
    /// Where the data exports are written (a folder of the server; it
    /// holds every business record of a company: keep it out of shared
    /// storage).
    pub export_dir: String,
    /// Hours an export can be downloaded; then it is deleted.
    pub export_link_hours: u32,
}

impl Default for IntegrationsConfig {
    fn default() -> Self {
        IntegrationsConfig {
            key_requests_per_minute: 600,
            idempotency_ttl_hours: 24,
            webhook_timeout_secs: 10,
            webhook_max_attempts: 8,
            webhook_interval_secs: 15,
            allow_local_webhooks: false,
            export_dir: "data/exports".into(),
            export_link_hours: 24,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_the_section_or_a_key() {
        let parsed: IntegrationsConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(parsed.key_requests_per_minute, 600);
        assert_eq!(parsed.idempotency_ttl_hours, 24);
        assert!(!parsed.allow_local_webhooks);
        let parsed: IntegrationsConfig =
            serde_json::from_str(r#"{"allow_local_webhooks": true, "webhook_max_attempts": 3}"#)
                .unwrap();
        assert!(parsed.allow_local_webhooks);
        assert_eq!(parsed.webhook_max_attempts, 3);
    }
}
