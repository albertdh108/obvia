/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use derive_builder::Builder;
use serde::Deserialize;
use std::fmt::Debug;

use crate::common::types::Password;

/// A signing key of the login tokens that was replaced: tokens signed with
/// it are still accepted until `accept_until` (docs/security.md, "Rotating
/// the JWT key").
#[derive(Clone, Deserialize)]
pub struct PreviousJwtKey {
    pub key_id: String,
    pub secret: String,
    pub accept_until: chrono::DateTime<chrono::Utc>,
}

impl Debug for PreviousJwtKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviousJwtKey")
            .field("key_id", &self.key_id)
            .field("secret", &Password::HIDDEN_PASSWORD)
            .field("accept_until", &self.accept_until)
            .finish()
    }
}

#[derive(Clone, Deserialize, Builder)]
pub struct AuthConfig {
    jwt_secret: String,
    /// The id of `jwt_secret`, written in the `kid` header of every token;
    /// needed to rotate the key. Without it tokens carry no `kid`.
    #[serde(default)]
    #[builder(default)]
    jwt_key_id: Option<String>,
    /// Earlier signing keys, accepted until their date.
    #[serde(default)]
    #[builder(default)]
    jwt_previous_keys: Vec<PreviousJwtKey>,
    jwt_issuer: String,
    jwt_audience: String,
    access_token_expiration_mins: u64,
    refresh_token_expiration_mins: u64,
    /// The key that encrypts the two-factor secrets and keys the hashes of
    /// the recovery codes: 32 bytes, base64. Without it the key is derived
    /// from `jwt_secret` (then a new `jwt_secret` makes every second factor
    /// unreadable: reset them with `obvia_cli access reset-2fa`).
    #[serde(default)]
    #[builder(default)]
    two_factor_key: Option<String>,
    /// Hours a user whose role newly requires the second factor may still
    /// work without it (decision 17); 0: none.
    #[serde(default)]
    #[builder(default)]
    two_factor_grace_hours: u64,
}

impl AuthConfig {
    pub fn jwt_secret(&self) -> &str {
        &self.jwt_secret
    }
    pub fn jwt_key_id(&self) -> Option<&str> {
        self.jwt_key_id.as_deref()
    }
    /// The earlier keys still accepted now.
    pub fn jwt_previous_keys(&self) -> impl Iterator<Item = &PreviousJwtKey> {
        let now = chrono::Utc::now();
        self.jwt_previous_keys
            .iter()
            .filter(move |k| k.accept_until > now)
    }
    pub fn jwt_issuer(&self) -> &str {
        &self.jwt_issuer
    }
    pub fn jwt_audience(&self) -> &str {
        &self.jwt_audience
    }
    pub fn access_token_expiration_mins(&self) -> u64 {
        self.access_token_expiration_mins
    }
    pub fn refresh_token_expiration_mins(&self) -> u64 {
        self.refresh_token_expiration_mins
    }
    pub fn two_factor_key(&self) -> Option<&str> {
        self.two_factor_key.as_deref()
    }
    pub fn two_factor_grace_hours(&self) -> u64 {
        self.two_factor_grace_hours
    }
}

impl Debug for AuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthConfig")
            .field("jwt_secret", &Password::HIDDEN_PASSWORD)
            .field("jwt_key_id", &self.jwt_key_id)
            .field("jwt_previous_keys", &self.jwt_previous_keys)
            .field("jwt_issuer", &self.jwt_issuer)
            .field("jwt_audience", &self.jwt_audience)
            .field(
                "access_token_expiration_mins",
                &self.access_token_expiration_mins,
            )
            .field(
                "refresh_token_expiration_mins",
                &self.refresh_token_expiration_mins,
            )
            .field(
                "two_factor_key",
                &self
                    .two_factor_key
                    .as_ref()
                    .map(|_| Password::HIDDEN_PASSWORD),
            )
            .field("two_factor_grace_hours", &self.two_factor_grace_hours)
            .finish()
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::*;

    pub fn test_auth_config_builder() -> AuthConfigBuilder {
        let mut builder = AuthConfigBuilder::default();
        builder
            .jwt_secret("test_jwt_secret".to_string())
            .jwt_issuer("obvia".to_string())
            .jwt_audience("obvia".to_string())
            .access_token_expiration_mins(5)
            .refresh_token_expiration_mins(60);

        builder
    }
}
