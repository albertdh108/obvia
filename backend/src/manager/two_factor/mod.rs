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

//! Two-factor login (step R4c, decision 17 of `docs/access-control.md`):
//! TOTP (RFC 6238, SHA-1, 6 digits, 30 seconds) and recovery codes.
//!
//! - The secret is stored encrypted (AES-256-GCM, the user id as associated
//!   data), with a key from the configuration ([`TwoFactorKey`]).
//! - A code is accepted in the step before, the current and the next one
//!   (clock skew), and only in a step later than the last one accepted, so
//!   a code is used once (no replay).
//! - Five wrong codes in a row lock the second factor for 15 minutes.
//! - Ten recovery codes, shown once, stored as keyed hashes, each used once.
//!
//! Who must use it and what a user without it may reach is decided in
//! `access::check` (the gate); the routes are in [`handler`].

pub mod handler;
pub mod repository;
pub mod service;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand::RngExt;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use totp_rs::{Builder, Secret};
use uuid::Uuid;

use crate::common::config::auth_config::AuthConfig;

/// Seconds per time step.
pub const STEP_SECONDS: u64 = 30;
/// Steps accepted before and after the current one.
pub const SKEW_STEPS: u64 = 1;
/// Wrong codes in a row before the second factor is locked.
pub const MAX_FAILURES: i32 = 5;
/// Minutes the second factor stays locked.
pub const LOCK_MINUTES: i32 = 15;
/// Recovery codes per user.
pub const RECOVERY_CODES: usize = 10;
/// The issuer shown in the authenticator app.
pub const ISSUER: &str = "Obvia";

const NONCE_LEN: usize = 12;
/// Letters and digits that are not easily mistaken for one another.
const CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
/// Characters of a recovery code: 12 of 32, 60 bits.
const CODE_CHARS: usize = 12;

/// The keys of the second factor, from `auth.two_factor_key` (32 bytes,
/// base64) or, without it, derived from `auth.jwt_secret`.
#[derive(Clone)]
pub struct TwoFactorKey {
    secret: [u8; 32],
    codes: [u8; 32],
}

impl std::fmt::Debug for TwoFactorKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TwoFactorKey(..)")
    }
}

impl TwoFactorKey {
    pub fn from_config(auth: &AuthConfig) -> Result<Self, String> {
        let master: Vec<u8> = match auth.two_factor_key() {
            Some(encoded) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded.trim())
                    .map_err(|_| "auth.two_factor_key is not base64".to_string())?;
                if bytes.len() != 32 {
                    return Err("auth.two_factor_key must be 32 bytes".to_string());
                }
                bytes
            }
            None => {
                static WARNED: std::sync::Once = std::sync::Once::new();
                WARNED.call_once(|| {
                    tracing::warn!(
                        "auth.two_factor_key is not set: the two-factor key is derived from \
                         auth.jwt_secret"
                    );
                });
                auth.jwt_secret().as_bytes().to_vec()
            }
        };
        Ok(Self::from_master(&master))
    }

    fn from_master(master: &[u8]) -> Self {
        let hkdf = Hkdf::<Sha256>::new(Some(b"obvia two-factor"), master);
        let mut secret = [0u8; 32];
        let mut codes = [0u8; 32];
        // Both lengths are far below the HKDF limit.
        hkdf.expand(b"totp secret", &mut secret)
            .expect("32 bytes from HKDF");
        hkdf.expand(b"recovery code", &mut codes)
            .expect("32 bytes from HKDF");
        TwoFactorKey { secret, codes }
    }

    /// Encrypts a user's TOTP secret: nonce followed by the ciphertext.
    pub fn seal(&self, user: Uuid, secret: &[u8]) -> Vec<u8> {
        let cipher = Aes256Gcm::new_from_slice(&self.secret).expect("a 32-byte key");
        let nonce: [u8; NONCE_LEN] = rand::rng().random();
        let sealed = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: secret,
                    aad: user.as_bytes(),
                },
            )
            .expect("AES-GCM encryption of a short secret");
        let mut out = nonce.to_vec();
        out.extend(sealed);
        out
    }

    /// The secret sealed for this user; `None` when it does not decrypt
    /// (another key, another user, changed bytes).
    pub fn open(&self, user: Uuid, sealed: &[u8]) -> Option<Vec<u8>> {
        if sealed.len() <= NONCE_LEN {
            return None;
        }
        let cipher = Aes256Gcm::new_from_slice(&self.secret).ok()?;
        let (nonce, body) = sealed.split_at(NONCE_LEN);
        cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: body,
                    aad: user.as_bytes(),
                },
            )
            .ok()
    }

    /// The stored form of a recovery code: HMAC-SHA256 over the user and
    /// the normalized code (a copy of the table alone does not give the
    /// codes away).
    pub fn code_hash(&self, user: Uuid, code: &str) -> Vec<u8> {
        let mut mac =
            <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(&self.codes).expect("any key length");
        mac.update(user.as_bytes());
        mac.update(normalize_code(code).as_bytes());
        mac.finalize().into_bytes().to_vec()
    }
}

/// A new TOTP secret: 20 random bytes (160 bits, as RFC 4226 recommends).
pub fn new_secret() -> Vec<u8> {
    let bytes: [u8; 20] = rand::rng().random();
    bytes.to_vec()
}

/// The secret as the authenticator app takes it by hand.
pub fn base32(secret: &[u8]) -> String {
    Secret::from(secret.to_vec()).to_base32()
}

/// The `otpauth://` address of the QR code.
pub fn otpauth_uri(secret: &[u8], account: &str) -> Result<String, String> {
    Builder::new()
        .with_secret(secret.to_vec())
        .with_skew(0)
        .with_account_name(account.replace(':', ""))
        .with_issuer(Some(ISSUER))
        .build()
        .and_then(|totp| totp.to_url())
        .map_err(|e| e.to_string())
}

/// The code of a time step.
pub fn code_at_step(secret: &[u8], step: u64) -> Result<String, String> {
    let totp = Builder::new()
        .with_secret(secret.to_vec())
        .with_skew(0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(totp.generate(step * STEP_SECONDS).to_string())
}

/// The time step of a code entered at `now` (UNIX seconds): the latest of
/// the previous, the current and the next step whose code it is. Compared
/// in constant time.
pub fn matching_step(secret: &[u8], code: &str, now: u64) -> Option<u64> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let current = now / STEP_SECONDS;
    let mut found = None;
    for step in current.saturating_sub(SKEW_STEPS)..=current + SKEW_STEPS {
        let expected = code_at_step(secret, step).ok()?;
        if bool::from(expected.as_bytes().ct_eq(code.as_bytes())) {
            found = Some(step);
        }
    }
    found
}

/// A recovery code as stored and compared: upper case, without the dashes
/// and spaces of its display.
pub fn normalize_code(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// New recovery codes, shown as `XXXX-XXXX-XXXX`.
pub fn new_recovery_codes() -> Vec<String> {
    let mut rng = rand::rng();
    (0..RECOVERY_CODES)
        .map(|_| {
            let chars: Vec<char> = (0..CODE_CHARS)
                .map(|_| CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())] as char)
                .collect();
            chars
                .chunks(4)
                .map(|chunk| chunk.iter().collect::<String>())
                .collect::<Vec<_>>()
                .join("-")
        })
        .collect()
}

/// Whether the entry looks like a recovery code rather than a TOTP code.
pub fn looks_like_recovery_code(entry: &str) -> bool {
    normalize_code(entry).len() == CODE_CHARS
}

#[cfg(test)]
pub(crate) mod tests;
