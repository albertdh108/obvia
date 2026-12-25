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

use axum::http::StatusCode;
use chrono_tz::Tz;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use thiserror::Error;
use tracing::Level;
use uuid::Uuid;

use crate::common::config::AuthConfig;
use crate::common::error::v2::{AppError, AppErrorVisibility};

/// The keys that sign and verify login tokens: one secret (the tests, an
/// instance without key ids) or the configured key with its id and the
/// earlier keys still accepted (docs/security.md, "Rotating the JWT key").
pub struct Keyring<'a> {
    signing: (Option<&'a str>, &'a [u8]),
    previous: Vec<(&'a str, &'a [u8])>,
}

impl<'a> From<&'a [u8]> for Keyring<'a> {
    fn from(secret: &'a [u8]) -> Self {
        Keyring {
            signing: (None, secret),
            previous: Vec::new(),
        }
    }
}

impl<'a, const N: usize> From<&'a [u8; N]> for Keyring<'a> {
    fn from(secret: &'a [u8; N]) -> Self {
        Keyring::from(&secret[..])
    }
}

impl<'a> From<&'a AuthConfig> for Keyring<'a> {
    fn from(auth: &'a AuthConfig) -> Self {
        Keyring {
            signing: (auth.jwt_key_id(), auth.jwt_secret().as_bytes()),
            previous: auth
                .jwt_previous_keys()
                .map(|k| (k.key_id.as_str(), k.secret.as_bytes()))
                .collect(),
        }
    }
}

impl<'a> Keyring<'a> {
    /// The secrets to try for a token with this `kid`: the key with that
    /// id; a token without `kid` (from before key ids) the current key,
    /// then the earlier ones.
    fn candidates(&self, kid: Option<&str>) -> Vec<&'a [u8]> {
        match kid {
            Some(kid) => {
                let mut found: Vec<&'a [u8]> = Vec::new();
                if self.signing.0 == Some(kid) {
                    found.push(self.signing.1);
                }
                found.extend(
                    self.previous
                        .iter()
                        .filter(|(id, _)| *id == kid)
                        .map(|(_, secret)| *secret),
                );
                if found.is_empty() && self.signing.0.is_none() {
                    found.push(self.signing.1);
                }
                found
            }
            None => std::iter::once(self.signing.1)
                .chain(self.previous.iter().map(|(_, secret)| *secret))
                .collect(),
        }
    }

    fn decode(&self, s: &str, validator: &Validation) -> Result<Claims, String> {
        let header = jsonwebtoken::decode_header(s).map_err(|_| String::from("Invalid token"))?;
        for secret in self.candidates(header.kid.as_deref()) {
            if let Ok(data) = decode::<Claims>(s, &DecodingKey::from_secret(secret), validator) {
                return Ok(data.claims);
            }
        }
        Err(String::from("Invalid token"))
    }
}

#[derive(Error, Debug)]
pub enum ClaimsError {
    #[error("Invalid timezone")]
    InvalidTimezone,
}

impl From<ClaimsError> for AppError {
    fn from(value: ClaimsError) -> Self {
        Self::new(
            Level::ERROR,
            StatusCode::INTERNAL_SERVER_ERROR,
            AppErrorVisibility::Internal,
            json!({"message": value.to_string()}),
        )
    }
}

pub type ClaimsResult<T> = Result<T, ClaimsError>;

/// Represents the structure of the claims contained in a JSON Web Token (JWT).
/// These claims provide metadata and security information for the token.
///
/// # Fields:
///
/// * `sub` - The subject of the token, which represents the user's unique identifier
///   (e.g., a UUID as a string).
///
/// * `exp` - The expiration timestamp of the token in UNIX time. Indicates the time
///   after which the token is no longer valid.
///
/// * `iat` - The issued-at timestamp of the token in UNIX time. Specifies when the token
///   was created.
///
/// * `nbf` - The "not valid before" timestamp in UNIX time. Indicates the time before
///   which the token is not considered valid.
///
/// * `iss` - The issuer of the token, typically representing the domain or service name
///   that issued the token
///
/// * `aud` - The audience for the token, identifying the intended recipient(s) of the
///   token (e.g., frontend client ID or domain).
///
/// * `jti` - A unique identifier for the token, typically a UUID, which ensures that
///   each token is unique. This can help prevent token reuse or replay attacks.
///
/// * `loc` - The user's locale
///
/// * `tz` - The user's timezone.
///
/// # Usage:
///
/// This struct is typically used to validate, decode, or create JWTs in the application.
/// By accessing its fields, you can ensure the token's integrity, validate its audience,
/// and enforce time-based constraints.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, utoipa::ToSchema)]
pub struct Claims {
    sub: Uuid,
    exp: usize,
    iat: usize,
    nbf: usize,
    iss: String,
    aud: String,
    jti: Uuid,
    loc: String,
    tz: String, // NOTE: String because Tz is not Serialize
    family_id: Option<Uuid>,
    active_tenant: Option<Uuid>,
    /// The user passed the second factor (a TOTP or a recovery code) at
    /// this login (R4c, decision 17). A token without the claim (from
    /// before R4c) reads as false.
    #[serde(default)]
    mfa: bool,
    /// The setup counter of the second factor (`users.mfa_epoch`) when it
    /// was passed; turning it on, off or resetting it raises the counter,
    /// and a token with an older one no longer passes.
    #[serde(default)]
    mfa_epoch: i32,
    /// Set only by the API key layer for a key's request
    /// (`integrations::keys::resolve`); never read from or written to a
    /// token.
    #[serde(skip)]
    #[schema(ignore)]
    key: Option<std::sync::Arc<crate::integrations::KeyGrant>>,
}

impl Claims {
    /// Creates a new instance of Claims.
    ///
    /// # Parameters
    ///
    /// - `sub` (`String`): The subject of the token, which represents the user's unique identifier (e.g., a UUID as a string).
    /// - `exp` (`usize`): The expiration timestamp of the token in UNIX time. Indicates the time after which the token is no longer valid.
    /// - `iat` (`usize`): The issued-at timestamp of the token in UNIX time. Specifies when the token was created.
    /// - `nbf` (`usize`): The "not valid before" timestamp in UNIX time. Indicates the time before which the token is not considered valid.
    /// - `iss` (`String`): The issuer of the token, typically representing the domain or service name that issued the token
    /// - `aud` (`String`): The audience for the token, identifying the intended recipient(s) of the token (e.g., frontend client ID or domain).
    /// - `jti` (`String`): A unique identifier for the token, typically a UUID, which ensures that each token is unique. This can help prevent token reuse or replay attacks.
    /// - `loc` (`String`): The user's locale
    /// - `tz`  (`String`): The user's timezone.
    ///
    /// # Returns
    ///
    /// Returns a new instance populated with the provided values.
    #[expect(clippy::too_many_arguments)]
    pub fn new(
        sub: Uuid,
        exp: usize,
        iat: usize,
        nbf: usize,
        iss: String,
        aud: String,
        jti: Uuid,
        loc: String,
        tz: Tz,
        family_id: Option<Uuid>,
        active_tenant: Option<Uuid>,
    ) -> Self {
        Self {
            sub,
            exp,
            iat,
            nbf,
            iss,
            aud,
            jti,
            loc,
            tz: tz.to_string(),
            family_id,
            active_tenant,
            mfa: false,
            mfa_epoch: 0,
            key: None,
        }
    }

    /// The claims of an API key's request (decision 32).
    pub fn with_key(mut self, grant: crate::integrations::KeyGrant) -> Self {
        self.key = Some(std::sync::Arc::new(grant));
        self
    }

    /// The API key of the request, if it came with one.
    pub fn key(&self) -> Option<&crate::integrations::KeyGrant> {
        self.key.as_deref()
    }

    /// The same claims, marked as passed (or not) through the second factor.
    pub fn with_mfa(mut self, mfa: bool) -> Self {
        self.mfa = mfa;
        self
    }

    /// Whether the login of this token passed the second factor.
    pub fn mfa(&self) -> bool {
        self.mfa
    }

    /// The same claims, with the setup counter the second factor was
    /// passed at.
    pub fn with_mfa_epoch(mut self, epoch: i32) -> Self {
        self.mfa_epoch = epoch;
        self
    }

    /// The setup counter the second factor was passed at.
    pub fn mfa_epoch(&self) -> i32 {
        self.mfa_epoch
    }

    /// The passed second factor, as given to a new token: its setup
    /// counter, or none.
    pub fn passed_epoch(&self) -> Option<i32> {
        self.mfa.then_some(self.mfa_epoch)
    }

    /// Attempts to create an instance of the struct by decoding and validating a JWT.
    ///
    /// This function validates the provided JWT string (`s`) using the supplied decoding key (`decoding_key`)
    /// and enforces specific claims (`"sub"`, `"exp"`, `"iat"`, `"nbf"`, `"iss"`, `"aud"`, `"jti"`).
    ///
    /// # Parameters
    ///
    /// - `s`: A reference to the JWT string token to decode and validate.
    /// - `decoding_key`: A byte slice containing the secret key used to decode the token.
    /// - `iss`: The expected issuer (claims field `"iss"`) of the token for validation.
    /// - `aud`: The expected audience (claims field `"aud"`) of the token for validation.
    ///
    /// # Returns
    ///
    /// - `Ok(Self)`: Returns an instance of the struct if the token is successfully decoded and all validations pass.
    /// - `Err(String)`: Returns an error string if the token is invalid or any validation (e.g., claim checks) fails.
    ///
    /// # Errors
    ///
    /// Returns an error with the message `"Invalid token"` if decoding fails or the token is invalid.
    pub fn from_token<'k>(
        s: &str,
        decoding_key: impl Into<Keyring<'k>>,
        iss: &str,
        aud: &str,
    ) -> Result<Self, String> {
        let mut validator = Validation::new(Algorithm::HS256);
        validator.validate_nbf = true;
        validator.set_issuer(&[iss]);
        validator.set_audience(&[aud]);
        validator.set_required_spec_claims(&["sub", "exp", "iat", "nbf", "iss", "aud", "jti"]);
        decoding_key.into().decode(s, &validator)
    }

    // WARNING: Do not use this function unless you explicitly need some data from an expired token!
    pub fn dangerous_from_token_allow_expired<'k>(
        s: &str,
        decoding_key: impl Into<Keyring<'k>>,
        iss: &str,
        aud: &str,
    ) -> Result<Self, String> {
        let mut validator = Validation::new(Algorithm::HS256);
        validator.validate_nbf = true;
        validator.validate_exp = false; // !
        validator.set_issuer(&[iss]);
        validator.set_audience(&[aud]);
        validator.set_required_spec_claims(&["sub", "exp", "iat", "nbf", "iss", "aud", "jti"]);
        decoding_key.into().decode(s, &validator)
    }

    /// Converts the current instance of the object into a valid token string using a provided encoding key.
    ///
    /// # Arguments
    ///
    /// * `encoding_key` - A byte slice representing the secret key used for encoding the token.
    ///
    /// # Returns
    ///
    /// This function returns a `Result`:
    /// * `Ok(String)` - Contains the encoded token as a `String` if the operation is successful.
    /// * `Err(String)` - Contains an error message as a `String` if the encoding process fails.
    ///
    /// # Errors
    ///
    /// Returns an `Err` with the message `"Could not encode token"` if the token encoding fails.
    pub fn to_token<'k>(&self, encoding_key: impl Into<Keyring<'k>>) -> Result<String, String> {
        let keys = encoding_key.into();
        let header = Header {
            kid: keys.signing.0.map(str::to_string),
            ..Header::default()
        };
        encode(&header, &self, &EncodingKey::from_secret(keys.signing.1))
            .map_err(|_| String::from("Could not encode token"))
    }

    /// Returns a reference to the `sub` field of the object.
    /// `sub` The subject of the token, which represents the user's unique identifier (e.g., a UUID as a string).
    pub fn sub(&self) -> Uuid {
        self.sub
    }
    /// Returns a reference to the `exp` field of the object.
    /// `exp` The expiration timestamp of the token in UNIX time. Indicates the time after which the token is no longer valid.
    pub fn exp(&self) -> usize {
        self.exp
    }
    /// Returns a reference to the `iat` field of the object.
    /// `iat` The issued-at timestamp of the token in UNIX time. Specifies when the token was created.
    pub fn iat(&self) -> usize {
        self.iat
    }
    /// Returns a reference to the `nbf` field of the object.
    /// `nbf` The "not valid before" timestamp in UNIX time. Indicates the time before which the token is not considered valid.
    pub fn nbf(&self) -> usize {
        self.nbf
    }
    /// Returns a reference to the `iss` field of the object.
    /// `iss` The issuer of the token, typically representing the domain or service name that issued the token
    pub fn iss(&self) -> &String {
        &self.iss
    }
    /// Returns a reference to the `aud` field of the object.
    /// `aud` The audience for the token, identifying the intended recipient(s) of the token (e.g., frontend client ID or domain).
    pub fn aud(&self) -> &String {
        &self.aud
    }
    /// Returns a reference to the `jti` field of the object.
    /// `jti` A unique identifier for the token, typically a UUID, which ensures that each token is unique. This can help prevent token reuse or replay attacks.
    pub fn jti(&self) -> Uuid {
        self.jti
    }

    /// Returns the user's locale
    /// `tz` The user's locale.
    pub fn loc(&self) -> &String {
        &self.loc
    }

    /// Returns the user's timezone
    /// `tz` The user's timezone.
    pub fn tz(&self) -> ClaimsResult<Tz> {
        self.tz
            .parse::<Tz>()
            .map_err(|_| ClaimsError::InvalidTimezone)
    }

    /// Retrieves the family_id associated with the current context.
    pub fn family_id(&self) -> Option<Uuid> {
        self.family_id
    }

    /// Retrieves the UUID of the active tenant associated with the current context.
    pub fn active_tenant(&self) -> Option<Uuid> {
        self.active_tenant
    }

    /// Sets the active tenant for the current instance.
    ///
    /// This method allows you to set the `active_tenant` property of the instance
    /// by providing an `Option<Uuid>`. The `active_tenant` can either be `Some(Uuid)`
    /// to specify the active tenant or `None` to indicate no active tenant.
    pub fn set_active_tenant(mut self, active_tenant: Option<Uuid>) -> Self {
        self.active_tenant = active_tenant;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use chrono::Utc;
    use std::ops::{Add, Sub};
    use std::time::Duration;
    use uuid::Uuid;

    #[test]
    fn test_valid_claims() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().add(Duration::from_secs(100)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().timestamp();

        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            None,
        );
        let token1 = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();
        let token2 = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();
        assert_eq!(token1, token2);
        assert_eq!(
            Claims::from_token(
                &token1,
                config.auth().jwt_secret().as_bytes(),
                config.auth().jwt_issuer(),
                config.auth().jwt_audience()
            )
            .unwrap(),
            claims
        );
    }
    /// A token from before R4c has no `mfa` claim: it reads as not passed.
    #[test]
    fn a_token_without_the_mfa_claim_did_not_pass_the_second_factor() {
        let config = test_app_config_builder().build().unwrap();
        let now = Utc::now().timestamp();
        let old = serde_json::json!({
            "sub": Uuid::now_v7(), "exp": now + 100, "iat": now, "nbf": now,
            "iss": config.auth().jwt_issuer(), "aud": config.auth().jwt_audience(),
            "jti": Uuid::now_v7(), "loc": "hu-HU", "tz": "Europe/Budapest",
            "family_id": null, "active_tenant": null,
        });
        let token = encode(
            &Header::default(),
            &old,
            &EncodingKey::from_secret(config.auth().jwt_secret().as_bytes()),
        )
        .unwrap();
        let claims = Claims::from_token(
            &token,
            config.auth().jwt_secret().as_bytes(),
            config.auth().jwt_issuer(),
            config.auth().jwt_audience(),
        )
        .unwrap();
        assert!(!claims.mfa());
        assert_eq!(claims.mfa_epoch(), 0);
        assert_eq!(claims.passed_epoch(), None);
        let passed = claims.clone().with_mfa(true).with_mfa_epoch(3);
        assert!(passed.mfa());
        assert_eq!(passed.passed_epoch(), Some(3));
    }

    #[test]
    fn test_expired_claims() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().sub(Duration::from_secs(61)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().timestamp();

        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            None,
        );
        let token = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();
        assert!(
            Claims::from_token(
                &token,
                config.auth().jwt_secret().as_bytes(),
                config.auth().jwt_issuer(),
                config.auth().jwt_audience()
            )
            .is_err()
        );
    }
    #[test]
    fn test_invalid_not_before_claims() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().add(Duration::from_secs(100)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().add(Duration::from_secs(61)).timestamp();

        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            None,
        );
        let token = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();
        assert!(
            Claims::from_token(
                &token,
                config.auth().jwt_secret().as_bytes(),
                config.auth().jwt_issuer(),
                config.auth().jwt_audience()
            )
            .is_err()
        );
    }
    #[test]
    fn test_invalid_issuer_claims() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().add(Duration::from_secs(100)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().timestamp();

        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            None,
        );
        let token = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();

        assert!(
            Claims::from_token(
                &token,
                config.auth().jwt_secret().as_bytes(),
                "invalid_issuer",
                config.auth().jwt_audience()
            )
            .is_err()
        );
    }
    #[test]
    fn test_invalid_audience_claims() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().add(Duration::from_secs(100)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().timestamp();

        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            None,
        );
        let token = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();

        assert!(
            Claims::from_token(
                &token,
                config.auth().jwt_secret().as_bytes(),
                config.auth().jwt_issuer(),
                "invalid_audience"
            )
            .is_err()
        );
    }
    #[test]
    fn test_empty_active_tenant() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().add(Duration::from_secs(100)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().timestamp();

        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            None,
        );
        let token = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();

        assert_eq!(
            Claims::from_token(
                &token,
                config.auth().jwt_secret().as_bytes(),
                config.auth().jwt_issuer(),
                config.auth().jwt_audience()
            )
            .unwrap()
            .active_tenant(),
            None
        );
    }
    #[test]
    fn test_valid_active_tenant() {
        let config = test_app_config_builder().build().unwrap();

        let exp = Utc::now().add(Duration::from_secs(100)).timestamp();
        let iat = Utc::now().timestamp();
        let nbf = Utc::now().timestamp();
        let active_tenant_uuid = Uuid::now_v7();
        let claims = Claims::new(
            Uuid::now_v7(),
            usize::try_from(exp).unwrap(),
            usize::try_from(iat).unwrap(),
            usize::try_from(nbf).unwrap(),
            config.auth().jwt_issuer().to_string(),
            config.auth().jwt_audience().to_string(),
            Uuid::now_v7(),
            "hu-HU".to_string(),
            "Europe/Budapest".parse().unwrap(),
            None,
            Some(active_tenant_uuid),
        );
        let token = claims
            .to_token(config.auth().jwt_secret().as_bytes())
            .unwrap();
        assert_eq!(
            Claims::from_token(
                &token,
                config.auth().jwt_secret().as_bytes(),
                config.auth().jwt_issuer(),
                config.auth().jwt_audience()
            )
            .unwrap()
            .active_tenant(),
            Some(active_tenant_uuid)
        );
    }

    fn rotation_claims() -> Claims {
        let now = Utc::now().timestamp() as usize;
        Claims::new(
            Uuid::now_v7(),
            now + 300,
            now,
            now,
            "obvia".into(),
            "obvia-api".into(),
            Uuid::now_v7(),
            "hu".into(),
            chrono_tz::Europe::Brussels,
            None,
            None,
        )
    }

    fn auth_with(
        kid: Option<&str>,
        secret: &str,
        previous: Vec<crate::common::config::auth_config::PreviousJwtKey>,
    ) -> AuthConfig {
        crate::common::config::auth_config::tests::test_auth_config_builder()
            .jwt_secret(secret.to_string())
            .jwt_key_id(kid.map(str::to_string))
            .jwt_previous_keys(previous)
            .build()
            .unwrap()
    }

    fn previous(
        kid: &str,
        secret: &str,
        hours: i64,
    ) -> crate::common::config::auth_config::PreviousJwtKey {
        crate::common::config::auth_config::PreviousJwtKey {
            key_id: kid.into(),
            secret: secret.into(),
            accept_until: Utc::now() + chrono::Duration::hours(hours),
        }
    }

    #[test]
    fn a_token_carries_the_key_id_and_survives_a_rotation_until_the_date() {
        let claims = rotation_claims();
        let old = auth_with(Some("k1"), "old-secret-0123456789", vec![]);
        let token = claims.to_token(&old).unwrap();
        assert_eq!(
            jsonwebtoken::decode_header(&token).unwrap().kid.as_deref(),
            Some("k1")
        );
        // Rotated: k2 signs, k1 is still accepted for a day.
        let rotated = auth_with(
            Some("k2"),
            "new-secret-0123456789",
            vec![previous("k1", "old-secret-0123456789", 24)],
        );
        assert_eq!(
            Claims::from_token(&token, &rotated, "obvia", "obvia-api").unwrap(),
            claims
        );
        let new_token = claims.to_token(&rotated).unwrap();
        assert_eq!(
            jsonwebtoken::decode_header(&new_token)
                .unwrap()
                .kid
                .as_deref(),
            Some("k2")
        );
        // The old key no longer verifies the new token.
        assert!(Claims::from_token(&new_token, &old, "obvia", "obvia-api").is_err());
        // After the date the old key is gone.
        let expired = auth_with(
            Some("k2"),
            "new-secret-0123456789",
            vec![previous("k1", "old-secret-0123456789", -1)],
        );
        assert!(Claims::from_token(&token, &expired, "obvia", "obvia-api").is_err());
        assert!(
            Claims::dangerous_from_token_allow_expired(&token, &expired, "obvia", "obvia-api")
                .is_err()
        );
    }

    #[test]
    fn a_token_from_before_key_ids_is_accepted_by_the_current_and_earlier_keys() {
        let claims = rotation_claims();
        let legacy = claims.to_token(b"legacy-secret-0123456789").unwrap();
        assert!(jsonwebtoken::decode_header(&legacy).unwrap().kid.is_none());
        let first_id = auth_with(Some("k1"), "legacy-secret-0123456789", vec![]);
        assert!(Claims::from_token(&legacy, &first_id, "obvia", "obvia-api").is_ok());
        let rotated = auth_with(
            Some("k2"),
            "new-secret-0123456789",
            vec![previous("k1", "legacy-secret-0123456789", 24)],
        );
        assert!(Claims::from_token(&legacy, &rotated, "obvia", "obvia-api").is_ok());
        // A kid the server does not know is refused.
        let unknown = claims
            .to_token(&auth_with(Some("k9"), "legacy-secret-0123456789", vec![]))
            .unwrap();
        assert!(Claims::from_token(&unknown, &rotated, "obvia", "obvia-api").is_err());
    }
}
