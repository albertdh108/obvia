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

//! The SCRAM-SHA-256 verifier of a password (RFC 5802, RFC 7677), in the
//! form PostgreSQL stores in `pg_authid.rolpassword`. Company creation and
//! restore send the verifier instead of the password, so the password never
//! reaches the server (statement log, pg_stat_statements).

use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use rand::RngExt;
use sha2::{Digest, Sha256};

/// PostgreSQL's default (`scram_iterations`).
const ITERATIONS: u32 = 4096;

fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("any key length");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

/// PBKDF2-HMAC-SHA256 with one block of output (32 bytes).
fn pbkdf2(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut block = salt.to_vec();
    block.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(password, &block);
    let mut out = u;
    for _ in 1..iterations {
        u = hmac(password, &u);
        for (o, x) in out.iter_mut().zip(u.iter()) {
            *o ^= x;
        }
    }
    out
}

fn verifier_with(password: &str, salt: &[u8], iterations: u32) -> String {
    let salted = pbkdf2(password.as_bytes(), salt, iterations);
    let stored_key = Sha256::digest(hmac(&salted, b"Client Key"));
    let server_key = hmac(&salted, b"Server Key");
    let b64 = base64::engine::general_purpose::STANDARD;
    format!(
        "SCRAM-SHA-256${iterations}:{}${}:{}",
        b64.encode(salt),
        b64.encode(stored_key),
        b64.encode(server_key)
    )
}

/// The verifier with a random salt; `None` for a password PostgreSQL would
/// normalize first (SASLprep: anything but printable ASCII). Callers refuse
/// such a password: it is never sent as plain text. Generated passwords
/// are alphanumeric.
pub fn verifier(password: &str) -> Option<String> {
    if password.is_empty() || !password.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return None;
    }
    let salt: [u8; 16] = rand::rng().random();
    Some(verifier_with(password, &salt, ITERATIONS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn pbkdf2_sha256_vectors() {
        assert_eq!(
            hex(&pbkdf2(b"password", b"salt", 1)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex(&pbkdf2(b"password", b"salt", 4096)),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn the_verifier_holds_no_quote_and_not_the_password() {
        let v = verifier("Abc123xyz").unwrap();
        assert!(!v.contains('\'') && !v.contains('\\'));
        assert!(!v.contains("Abc123xyz"));
    }

    #[test]
    fn the_verifier_has_the_postgres_form() {
        let v = verifier("Abc123xyz").unwrap();
        assert!(v.starts_with("SCRAM-SHA-256$4096:"), "{v}");
        let (_, keys) = v.split_once('$').unwrap();
        let (salt_part, keys) = keys.split_once('$').unwrap();
        assert_eq!(salt_part.split_once(':').unwrap().1.len(), 24);
        let (stored, server) = keys.split_once(':').unwrap();
        assert_eq!((stored.len(), server.len()), (44, 44));
        assert_ne!(verifier("Abc123xyz").unwrap(), v, "a new salt each time");
        assert_eq!(verifier("pässwort"), None);
        assert_eq!(verifier("with space"), None);
    }
}
