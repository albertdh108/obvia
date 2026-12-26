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

//! Secrets the server must read back, stored encrypted in the main database
//! (docs/security.md, "Secrets"): today the passwords of the company
//! databases (`tenants.db_password`).
//!
//! The key is `[secrets] key` (32 random bytes, base64) with its id
//! `key_id`; earlier keys stay readable under `[[secrets.previous]]` until
//! `obvia_cli secrets rotate` has sealed every value again with the current
//! key. A stored value looks like `enc:v1:<key id>:<base64 of nonce and
//! ciphertext>`, sealed with AES-256-GCM and bound to its row (the company
//! id is the associated data), so a value copied to another row does not
//! open. A value without the prefix is a plain text from before; it is
//! still read, and `obvia_cli secrets rotate` seals it.
//!
//! Without a key the server keeps working and stores plain text, with a
//! warning at start.

use std::sync::OnceLock;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use rand::RngExt;
use serde::Deserialize;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::common::types::Password;

const PREFIX: &str = "enc:v1:";
const NONCE_LEN: usize = 12;

/// `[secrets]` in the config file.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct SecretsConfig {
    /// 32 bytes, base64 (`obvia_cli secrets new-key`).
    pub key: Option<String>,
    /// The id written with every value sealed by `key`.
    pub key_id: Option<String>,
    /// Earlier keys, still read.
    pub previous: Vec<PreviousSecretsKey>,
}

#[derive(Clone, Deserialize)]
pub struct PreviousSecretsKey {
    pub key_id: String,
    pub key: String,
}

impl std::fmt::Debug for SecretsConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretsConfig")
            .field("key", &self.key.as_ref().map(|_| Password::HIDDEN_PASSWORD))
            .field("key_id", &self.key_id)
            .field(
                "previous",
                &self.previous.iter().map(|k| &k.key_id).collect::<Vec<_>>(),
            )
            .finish()
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SecretsError {
    #[error("secrets.{0} is not 32 bytes of base64")]
    BadKey(String),
    #[error("secrets.key is set without secrets.key_id")]
    NoKeyId,
    #[error("secrets key id `{0}` may only hold letters, digits, `_` and `-`")]
    BadKeyId(String),
    #[error("a stored secret is sealed with key `{0}`, which is not configured")]
    UnknownKey(String),
    #[error("a stored secret does not open (wrong key or changed value)")]
    DoesNotOpen,
}

/// The configured keys.
/// A key, wiped from memory when dropped.
type Key = Zeroizing<[u8; 32]>;

#[derive(Clone, Default)]
pub struct SecretBox {
    current: Option<(String, Key)>,
    previous: Vec<(String, Key)>,
}

impl std::fmt::Debug for SecretBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretBox(..)")
    }
}

fn decode_key(name: &str, encoded: &str) -> Result<Key, SecretsError> {
    let bytes = Zeroizing::new(
        base64::engine::general_purpose::STANDARD
            .decode(encoded.trim())
            .map_err(|_| SecretsError::BadKey(name.to_string()))?,
    );
    let key: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| SecretsError::BadKey(name.to_string()))?;
    Ok(Zeroizing::new(key))
}

/// A key id goes into every stored value (`enc:v1:<id>:...`), so it may
/// not hold the separator or anything else that would need escaping.
fn check_key_id(id: &str) -> Result<String, SecretsError> {
    if !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Ok(id.to_string())
    } else {
        Err(SecretsError::BadKeyId(id.to_string()))
    }
}

impl SecretBox {
    pub fn from_config(config: &SecretsConfig) -> Result<Self, SecretsError> {
        let current = match &config.key {
            Some(key) => {
                let id = config.key_id.as_deref().ok_or(SecretsError::NoKeyId)?;
                Some((check_key_id(id)?, decode_key("key", key)?))
            }
            None => None,
        };
        let previous = config
            .previous
            .iter()
            .map(|k| {
                Ok((
                    check_key_id(&k.key_id)?,
                    decode_key("previous.key", &k.key)?,
                ))
            })
            .collect::<Result<_, SecretsError>>()?;
        Ok(SecretBox { current, previous })
    }

    pub fn has_key(&self) -> bool {
        self.current.is_some()
    }

    pub fn current_key_id(&self) -> Option<&str> {
        self.current.as_ref().map(|(id, _)| id.as_str())
    }

    /// The stored form of `plain` for the row `owner`; plain text when no
    /// key is configured.
    pub fn seal(&self, owner: Uuid, plain: &str) -> String {
        let Some((id, key)) = &self.current else {
            return plain.to_string();
        };
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).expect("a 32-byte key");
        let nonce: [u8; NONCE_LEN] = rand::rng().random();
        let sealed = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plain.as_bytes(),
                    aad: owner.as_bytes(),
                },
            )
            .expect("AES-GCM encryption of a short secret");
        let mut bytes = nonce.to_vec();
        bytes.extend(sealed);
        format!(
            "{PREFIX}{id}:{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    }

    /// The plain text of a stored value of the row `owner`.
    pub fn open(&self, owner: Uuid, stored: &str) -> Result<String, SecretsError> {
        let Some(rest) = stored.strip_prefix(PREFIX) else {
            return Ok(stored.to_string());
        };
        let (id, body) = rest.split_once(':').ok_or(SecretsError::DoesNotOpen)?;
        let key = self
            .current
            .iter()
            .chain(self.previous.iter())
            .find(|(kid, _)| kid == id)
            .map(|(_, key)| key)
            .ok_or_else(|| SecretsError::UnknownKey(id.to_string()))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(body)
            .map_err(|_| SecretsError::DoesNotOpen)?;
        if bytes.len() <= NONCE_LEN {
            return Err(SecretsError::DoesNotOpen);
        }
        let (nonce, body) = bytes.split_at(NONCE_LEN);
        let cipher =
            Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| SecretsError::DoesNotOpen)?;
        let plain = cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: body,
                    aad: owner.as_bytes(),
                },
            )
            .map_err(|_| SecretsError::DoesNotOpen)?;
        String::from_utf8(plain).map_err(|_| SecretsError::DoesNotOpen)
    }

    /// The key id a stored value is sealed with; `None` for plain text.
    pub fn key_id_of(stored: &str) -> Option<&str> {
        stored
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.split_once(':'))
            .map(|(id, _)| id)
    }

    /// Whether a value sealed with this key id can be opened.
    pub fn knows(&self, key_id: &str) -> bool {
        self.current
            .iter()
            .chain(self.previous.iter())
            .any(|(id, _)| id == key_id)
    }

    /// Whether a stored value is sealed with the current key (else
    /// `secrets rotate` seals it again).
    pub fn is_current(&self, stored: &str) -> bool {
        match (&self.current, stored.strip_prefix(PREFIX)) {
            (Some((id, _)), Some(rest)) => rest.split_once(':').is_some_and(|(kid, _)| kid == id),
            (None, None) => true,
            _ => false,
        }
    }
}

static BOX: OnceLock<SecretBox> = OnceLock::new();

/// Installs the keys of the configuration; the first call wins. Fails on a
/// malformed key, so the server does not start with it.
pub fn install(config: &SecretsConfig) -> Result<(), SecretsError> {
    let secret_box = SecretBox::from_config(config)?;
    if !secret_box.has_key() {
        tracing::warn!(
            "secrets.key is not set: company database passwords are stored in plain text \
             (docs/security.md, \"Secrets\")"
        );
    }
    let _ = BOX.set(secret_box);
    Ok(())
}

/// The installed keys (none in tests that do not install them).
pub fn installed() -> &'static SecretBox {
    static NONE: OnceLock<SecretBox> = OnceLock::new();
    BOX.get()
        .unwrap_or_else(|| NONE.get_or_init(SecretBox::default))
}

/// A new random key, base64, for `[secrets] key` or `auth.two_factor_key`.
pub fn new_key() -> String {
    let key: [u8; 32] = rand::rng().random();
    base64::engine::general_purpose::STANDARD.encode(key)
}

/// A new random secret for `auth.jwt_secret` (48 bytes, base64).
pub fn new_jwt_secret() -> String {
    let mut key = [0u8; 48];
    rand::rng().fill(&mut key[..]);
    base64::engine::general_purpose::STANDARD.encode(key)
}

/// The key ids of the stored company passwords that no configured key
/// opens. The server refuses to start while there is one: it could not
/// reach those companies (a key removed from `[[secrets.previous]]` too
/// early, or a configuration of another instance).
pub async fn unknown_key_ids(
    main: &sqlx::PgPool,
    secret_box: &SecretBox,
) -> Result<Vec<String>, sqlx::Error> {
    let stored: Vec<String> =
        sqlx::query_scalar("SELECT db_password FROM tenants WHERE db_password LIKE 'enc:v1:%'")
            .fetch_all(main)
            .await?;
    let mut unknown: Vec<String> = stored
        .iter()
        .filter_map(|value| SecretBox::key_id_of(value))
        .filter(|id| !secret_box.knows(id))
        .map(str::to_string)
        .collect();
    unknown.sort();
    unknown.dedup();
    Ok(unknown)
}

/// What `obvia_cli secrets status` reports: how many company passwords are
/// stored in plain text, sealed with the current key, or with an earlier
/// one.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SealedCounts {
    pub plain: usize,
    pub current: usize,
    pub earlier: usize,
}

/// Counts the stored company database passwords by how they are sealed.
pub async fn tenant_password_counts(
    main: &sqlx::PgPool,
    secret_box: &SecretBox,
) -> Result<SealedCounts, sqlx::Error> {
    let stored: Vec<String> = sqlx::query_scalar("SELECT db_password FROM tenants")
        .fetch_all(main)
        .await?;
    let mut counts = SealedCounts::default();
    for value in stored {
        if !value.starts_with(PREFIX) {
            counts.plain += 1;
        } else if secret_box.is_current(&value) {
            counts.current += 1;
        } else {
            counts.earlier += 1;
        }
    }
    Ok(counts)
}

/// Seals every company database password that is plain or sealed with an
/// earlier key again with the current key, in one transaction; returns
/// how many changed. Refuses without a current key, and changes nothing
/// when one value does not open.
pub async fn reseal_tenant_passwords(
    main: &sqlx::PgPool,
    secret_box: &SecretBox,
) -> anyhow::Result<usize> {
    if !secret_box.has_key() {
        anyhow::bail!("secrets.key is not set: nothing to seal with");
    }
    let mut tx = main.begin().await?;
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, db_password FROM tenants ORDER BY id FOR UPDATE")
            .fetch_all(&mut *tx)
            .await?;
    let mut changed = 0;
    for (id, stored) in rows {
        if secret_box.is_current(&stored) {
            continue;
        }
        let plain = Zeroizing::new(
            secret_box
                .open(id, &stored)
                .map_err(|e| anyhow::anyhow!("company {id}: {e}"))?,
        );
        let sealed = secret_box.seal(id, &plain);
        // Opened again before anything is written: a value that would not
        // read back stops the whole rotation (the transaction rolls back).
        match secret_box.open(id, &sealed) {
            Ok(back) if back == *plain => {}
            _ => {
                anyhow::bail!("company {id}: the newly sealed value does not open; nothing changed")
            }
        }
        sqlx::query("UPDATE tenants SET db_password = $2 WHERE id = $1")
            .bind(id)
            .bind(sealed)
            .execute(&mut *tx)
            .await?;
        changed += 1;
    }
    tx.commit().await?;
    Ok(changed)
}

/// A column of a company table whose values are sealed with `[secrets]`,
/// with the row's `id` as associated data (backlog 21). The crate that
/// owns the table registers it (`obvia-integrations`: the webhook secrets,
/// `obvia-migration`: the Odoo API keys), so `obvia_cli secrets rotate`
/// reseals them without the core knowing the crates (ADR 0017).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SealedColumn {
    pub table: &'static str,
    pub column: &'static str,
}

static SEALED_COLUMNS: std::sync::Mutex<Vec<SealedColumn>> = std::sync::Mutex::new(Vec::new());

/// Registers a sealed column; registering it again changes nothing. Panics
/// on a name that is not a plain SQL identifier (lower case, digits, `_`):
/// the names are written into the queries.
pub fn register_sealed_column(column: SealedColumn) {
    let plain = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    assert!(
        plain(column.table) && plain(column.column),
        "not a plain identifier: {column:?}"
    );
    let mut columns = SEALED_COLUMNS.lock().unwrap_or_else(|e| e.into_inner());
    if !columns.contains(&column) {
        columns.push(column);
    }
}

/// The registered sealed columns of the company databases.
pub fn sealed_columns() -> Vec<SealedColumn> {
    SEALED_COLUMNS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Counts the values of the registered columns of one company database by
/// how they are sealed.
pub async fn company_sealed_counts(
    pool: &sqlx::PgPool,
    secret_box: &SecretBox,
) -> Result<SealedCounts, sqlx::Error> {
    let mut counts = SealedCounts::default();
    for c in sealed_columns() {
        let stored: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT {column} FROM {table} WHERE {column} IS NOT NULL",
            table = c.table,
            column = c.column
        )))
        .fetch_all(pool)
        .await?;
        for value in stored {
            if !value.starts_with(PREFIX) {
                counts.plain += 1;
            } else if secret_box.is_current(&value) {
                counts.current += 1;
            } else {
                counts.earlier += 1;
            }
        }
    }
    Ok(counts)
}

/// Seals every value of the registered columns of one company database
/// that is plain or sealed with an earlier key again with the current key,
/// in one transaction; returns how many changed. As for the company
/// passwords: refused without a current key, and nothing changes when one
/// value does not open or the newly sealed value does not read back.
pub async fn reseal_company(pool: &sqlx::PgPool, secret_box: &SecretBox) -> anyhow::Result<usize> {
    if !secret_box.has_key() {
        anyhow::bail!("secrets.key is not set: nothing to seal with");
    }
    let mut tx = pool.begin().await?;
    let mut changed = 0;
    for c in sealed_columns() {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT id, {column} FROM {table} WHERE {column} IS NOT NULL ORDER BY id FOR UPDATE",
            table = c.table,
            column = c.column
        )))
        .fetch_all(&mut *tx)
        .await?;
        for (id, stored) in rows {
            if secret_box.is_current(&stored) {
                continue;
            }
            let plain = Zeroizing::new(
                secret_box
                    .open(id, &stored)
                    .map_err(|e| anyhow::anyhow!("{}.{} {id}: {e}", c.table, c.column))?,
            );
            let sealed = secret_box.seal(id, &plain);
            match secret_box.open(id, &sealed) {
                Ok(back) if back == *plain => {}
                _ => anyhow::bail!(
                    "{}.{} {id}: the newly sealed value does not open; nothing changed",
                    c.table,
                    c.column
                ),
            }
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {table} SET {column} = $2 WHERE id = $1",
                table = c.table,
                column = c.column
            )))
            .bind(id)
            .bind(sealed)
            .execute(&mut *tx)
            .await?;
            changed += 1;
        }
    }
    tx.commit().await?;
    Ok(changed)
}

/// What [`companies_sealed`] found in the company databases.
#[derive(Debug, Default)]
pub struct CompaniesSealed {
    /// All companies together.
    pub counts: SealedCounts,
    /// The companies where values were sealed again, with how many.
    pub changed: Vec<(Uuid, usize)>,
    /// The companies that were not reached, resealed or counted, and why.
    pub failed: Vec<String>,
}

/// Counts, and with `rotate` first reseals ([`reseal_company`]), the
/// registered sealed values of every company of the main database. A
/// company that fails is reported in `failed` and the others go on: each
/// company is its own transaction, and a value left with an earlier key
/// still opens as long as that key stays configured.
pub async fn companies_sealed(
    main: &sqlx::PgPool,
    secret_box: &SecretBox,
    rotate: bool,
) -> anyhow::Result<CompaniesSealed> {
    use crate::common::config::database_config::DatabaseUrlProvider;
    let mut report = CompaniesSealed::default();
    if sealed_columns().is_empty() {
        return Ok(report);
    }
    let tenants = crate::manager::tenants::repository::TenantsRepository::get_all(main).await?;
    for tenant in &tenants {
        let pool = match crate::common::config::BasicDatabaseConfig::try_from(tenant) {
            Ok(db) => sqlx::postgres::PgPoolOptions::new()
                .max_connections(2)
                .connect(&db.url())
                .await
                .map_err(|e| e.to_string()),
            Err(e) => Err(e),
        };
        let pool = match pool {
            Ok(pool) => pool,
            Err(e) => {
                report
                    .failed
                    .push(format!("company {}: not reached: {e}", tenant.id));
                continue;
            }
        };
        if rotate {
            match reseal_company(&pool, secret_box).await {
                Ok(0) => {}
                Ok(changed) => report.changed.push((tenant.id, changed)),
                Err(e) => report.failed.push(format!("company {}: {e}", tenant.id)),
            }
        }
        match company_sealed_counts(&pool, secret_box).await {
            Ok(c) => {
                report.counts.plain += c.plain;
                report.counts.current += c.current;
                report.counts.earlier += c.earlier;
            }
            Err(e) => report
                .failed
                .push(format!("company {}: not counted: {e}", tenant.id)),
        }
        pool.close().await;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(key: &str, id: &str, previous: Vec<(&str, &str)>) -> SecretsConfig {
        SecretsConfig {
            key: Some(key.to_string()),
            key_id: Some(id.to_string()),
            previous: previous
                .into_iter()
                .map(|(id, key)| PreviousSecretsKey {
                    key_id: id.into(),
                    key: key.into(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_sealed_value_opens_only_for_its_row_and_key() {
        let k1 = new_key();
        let b = SecretBox::from_config(&config(&k1, "s1", vec![])).unwrap();
        let row = Uuid::now_v7();
        let sealed = b.seal(row, "Abc123secret");
        assert!(sealed.starts_with("enc:v1:s1:"));
        assert!(!sealed.contains("Abc123secret"));
        assert_eq!(b.open(row, &sealed).unwrap(), "Abc123secret");
        assert_eq!(
            b.open(Uuid::now_v7(), &sealed),
            Err(SecretsError::DoesNotOpen)
        );
        // Two seals of the same value differ (random nonce).
        assert_ne!(b.seal(row, "Abc123secret"), sealed);
        let other = SecretBox::from_config(&config(&new_key(), "s1", vec![])).unwrap();
        assert_eq!(other.open(row, &sealed), Err(SecretsError::DoesNotOpen));
    }

    #[test]
    fn rotation_reads_the_previous_key_and_plain_text() {
        let (k1, k2) = (new_key(), new_key());
        let row = Uuid::now_v7();
        let old = SecretBox::from_config(&config(&k1, "s1", vec![])).unwrap();
        let sealed_old = old.seal(row, "pw");
        let rotated = SecretBox::from_config(&config(&k2, "s2", vec![("s1", &k1)])).unwrap();
        assert_eq!(rotated.open(row, &sealed_old).unwrap(), "pw");
        assert!(!rotated.is_current(&sealed_old));
        assert!(rotated.is_current(&rotated.seal(row, "pw")));
        assert_eq!(rotated.open(row, "legacy plain").unwrap(), "legacy plain");
        assert!(!rotated.is_current("legacy plain"));
        let dropped = SecretBox::from_config(&config(&k2, "s2", vec![])).unwrap();
        assert_eq!(
            dropped.open(row, &sealed_old),
            Err(SecretsError::UnknownKey("s1".into()))
        );
    }

    #[test]
    fn without_a_key_values_stay_plain_and_bad_keys_are_refused() {
        let none = SecretBox::default();
        assert_eq!(none.seal(Uuid::nil(), "pw"), "pw");
        assert!(none.is_current("pw"));
        assert_eq!(
            SecretBox::from_config(&config("short", "s1", vec![])).unwrap_err(),
            SecretsError::BadKey("key".into())
        );
        let mut no_id = config(&new_key(), "s1", vec![]);
        no_id.key_id = None;
        assert_eq!(
            SecretBox::from_config(&no_id).unwrap_err(),
            SecretsError::NoKeyId
        );
        assert!(!format!("{:?}", config("c2VjcmV0", "s1", vec![])).contains("c2VjcmV0"));
        for bad in ["", "a:b", "key 1", "sleutel/2", "é"] {
            assert_eq!(
                SecretBox::from_config(&config(&new_key(), bad, vec![])).unwrap_err(),
                SecretsError::BadKeyId(bad.into())
            );
        }
        assert!(SecretBox::from_config(&config(&new_key(), "prod-2027_01", vec![])).is_ok());
        assert_eq!(
            SecretBox::from_config(&config(&new_key(), "s2", vec![("a:b", &new_key())]))
                .unwrap_err(),
            SecretsError::BadKeyId("a:b".into())
        );
    }

    #[test]
    fn the_key_id_of_a_stored_value() {
        let k = new_key();
        let b = SecretBox::from_config(&config(&k, "s1", vec![])).unwrap();
        let sealed = b.seal(Uuid::nil(), "pw");
        assert_eq!(SecretBox::key_id_of(&sealed), Some("s1"));
        assert_eq!(SecretBox::key_id_of("plain"), None);
        assert!(b.knows("s1"));
        assert!(!b.knows("s0"));
    }

    /// On a scratch main database (backend/testing/db_tests.sh): plain and
    /// earlier-key passwords are sealed with the current key in one go.
    #[tokio::test]
    #[ignore]
    async fn rotation_seals_the_stored_company_passwords() {
        let Ok(url) = std::env::var("OBVIA_TEST_MAIN_DATABASE_URL") else {
            return;
        };
        let main = sqlx::PgPool::connect(&url).await.unwrap();
        let user = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, 'x', 'active')",
        )
        .bind(user)
        .bind(format!("{}@example.com", user.simple()))
        .execute(&main)
        .await
        .unwrap();
        let (k1, k2) = (new_key(), new_key());
        let old = SecretBox::from_config(&config(&k1, "s1", vec![])).unwrap();
        let (plain_row, old_row) = (Uuid::now_v7(), Uuid::now_v7());
        for (id, stored) in [
            (plain_row, "plainpw1".to_string()),
            (old_row, old.seal(old_row, "oldpw2")),
        ] {
            sqlx::query(
                "INSERT INTO tenants (id, name, is_self_hosted, db_host, db_port, db_name,
                     db_user, db_password, db_max_pool_size, db_ssl_mode, created_by)
                 VALUES ($1, 'x', false, 'localhost', 5432, 'x', 'x', $2, 1, 'disable', $3)",
            )
            .bind(id)
            .bind(stored)
            .bind(user)
            .execute(&main)
            .await
            .unwrap();
        }
        let rotated = SecretBox::from_config(&config(&k2, "s2", vec![("s1", &k1)])).unwrap();
        assert_eq!(
            tenant_password_counts(&main, &rotated).await.unwrap(),
            SealedCounts {
                plain: 1,
                current: 0,
                earlier: 1
            }
        );
        assert!(
            reseal_tenant_passwords(&main, &SecretBox::default())
                .await
                .is_err()
        );
        // Before the rotation, the new key alone does not know s1: the
        // server would refuse to start with it.
        let only_new_box = SecretBox::from_config(&config(&k2, "s2", vec![])).unwrap();
        assert_eq!(
            unknown_key_ids(&main, &only_new_box).await.unwrap(),
            vec!["s1".to_string()]
        );
        assert!(unknown_key_ids(&main, &rotated).await.unwrap().is_empty());
        assert_eq!(reseal_tenant_passwords(&main, &rotated).await.unwrap(), 2);
        assert!(
            unknown_key_ids(&main, &only_new_box)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(reseal_tenant_passwords(&main, &rotated).await.unwrap(), 0);
        let stored: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT id, db_password FROM tenants ORDER BY id")
                .fetch_all(&main)
                .await
                .unwrap();
        for (id, value) in stored {
            assert!(value.starts_with("enc:v1:s2:"));
            let want = if id == plain_row {
                "plainpw1"
            } else {
                "oldpw2"
            };
            // The earlier key alone no longer opens it.
            let only_new = SecretBox::from_config(&config(&k2, "s2", vec![])).unwrap();
            assert_eq!(only_new.open(id, &value).unwrap(), want);
        }
    }
}
