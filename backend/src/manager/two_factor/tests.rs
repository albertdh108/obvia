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

//! The second factor: the crypto, the codes and the service steps on a
//! repository in memory (the SQL runs in `access::admin_db_tests`).

use super::repository::{Attempt, TwoFactorRepository, TwoFactorRow};
use super::service::{self, Factor, Passed, TwoFactorError};
use super::*;
use crate::common::config::auth_config::tests::test_auth_config_builder;
use crate::common::error::RepositoryResult;
use async_trait::async_trait;
use chrono::{DateTime, Duration, TimeZone, Utc};
use std::collections::BTreeMap;
use std::sync::Mutex;

fn key() -> TwoFactorKey {
    TwoFactorKey::from_config(&test_auth_config_builder().build().unwrap()).unwrap()
}

fn at(seconds: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(seconds, 0).unwrap()
}

/// RFC 6238, appendix B: the SHA-1 secret "12345678901234567890" gives
/// 94287082 at 59 s; six digits: 287082.
#[test]
fn rfc_6238_vector() {
    let secret = b"12345678901234567890";
    assert_eq!(code_at_step(secret, 59 / STEP_SECONDS).unwrap(), "287082");
    assert_eq!(
        code_at_step(secret, 1_111_111_109 / STEP_SECONDS).unwrap(),
        "081804"
    );
}

#[test]
fn a_code_matches_its_step_and_one_either_side() {
    let secret = new_secret();
    let now = 1_800_000_000;
    let step = now / STEP_SECONDS;
    for (offset, accepted) in [(-2i64, false), (-1, true), (0, true), (1, true), (2, false)] {
        let at_step = (step as i64 + offset) as u64;
        let code = code_at_step(&secret, at_step).unwrap();
        let found = matching_step(&secret, &code, now);
        if accepted {
            assert_eq!(found, Some(at_step), "offset {offset}");
        } else {
            assert_eq!(found, None, "offset {offset}");
        }
    }
    assert_eq!(matching_step(&secret, "12345", now), None);
    assert_eq!(matching_step(&secret, "abcdef", now), None);
    let code = code_at_step(&secret, step).unwrap();
    let spaced = format!("{} {}", &code[..3], &code[3..]);
    assert_eq!(matching_step(&secret, &spaced, now), Some(step));
}

#[test]
fn the_secret_is_sealed_for_one_user_and_one_key() {
    let key = key();
    let (user, other) = (Uuid::now_v7(), Uuid::now_v7());
    let secret = new_secret();
    let sealed = key.seal(user, &secret);
    assert!(!sealed.windows(secret.len()).any(|w| w == secret.as_slice()));
    assert_eq!(key.open(user, &sealed), Some(secret.clone()));
    assert_eq!(key.open(other, &sealed), None, "another user");
    let other_key = TwoFactorKey::from_master(b"another master key");
    assert_eq!(other_key.open(user, &sealed), None, "another key");
    let mut changed = sealed.clone();
    *changed.last_mut().unwrap() ^= 1;
    assert_eq!(key.open(user, &changed), None, "changed bytes");
    assert_ne!(key.seal(user, &secret), sealed, "a new nonce each time");
}

#[test]
fn the_configured_key_must_be_32_bytes_of_base64() {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode([7u8; 32]);
    let config = test_auth_config_builder()
        .two_factor_key(Some(encoded))
        .build()
        .unwrap();
    let configured = TwoFactorKey::from_config(&config).unwrap();
    let derived = key();
    let user = Uuid::now_v7();
    assert_eq!(derived.open(user, &configured.seal(user, b"x")), None);
    for bad in ["not base64!", "AAAA"] {
        let config = test_auth_config_builder()
            .two_factor_key(Some(bad.to_string()))
            .build()
            .unwrap();
        assert!(TwoFactorKey::from_config(&config).is_err(), "{bad}");
    }
    assert!(!format!("{config:?}").contains("AAAA"));
}

#[test]
fn recovery_codes_are_random_and_hashed_per_user() {
    let codes = new_recovery_codes();
    assert_eq!(codes.len(), RECOVERY_CODES);
    let unique: std::collections::BTreeSet<_> = codes.iter().collect();
    assert_eq!(unique.len(), RECOVERY_CODES);
    for code in &codes {
        assert_eq!(code.len(), 14, "{code}");
        assert!(looks_like_recovery_code(code));
    }
    let key = key();
    let (user, other) = (Uuid::now_v7(), Uuid::now_v7());
    let hash = key.code_hash(user, &codes[0]);
    assert_eq!(hash.len(), 32);
    assert_eq!(
        hash,
        key.code_hash(user, &codes[0].to_lowercase().replace('-', " "))
    );
    assert_ne!(hash, key.code_hash(other, &codes[0]));
    assert!(!looks_like_recovery_code("123456"));
}

#[test]
fn the_app_gets_an_otpauth_address() {
    let secret = new_secret();
    let uri = otpauth_uri(&secret, "owner@example.com").unwrap();
    assert!(
        uri.starts_with("otpauth://totp/Obvia:owner%40example.com?"),
        "{uri}"
    );
    assert!(uri.contains(&format!("secret={}", base32(&secret))));
    assert!(uri.contains("issuer=Obvia"));
}

/// The repository in memory, with the same rules as the SQL.
#[derive(Default)]
pub(crate) struct Memory {
    pub row: Mutex<TwoFactorRow>,
    pub last_step: Mutex<Option<i64>>,
    /// hash -> used
    pub codes: Mutex<BTreeMap<Vec<u8>, bool>>,
    pub now: Mutex<DateTime<Utc>>,
}

impl Memory {
    pub(crate) fn new(now: DateTime<Utc>) -> Self {
        let memory = Memory::default();
        memory.row.lock().unwrap().email = "owner@example.com".into();
        *memory.now.lock().unwrap() = now;
        memory
    }
}

#[async_trait]
impl TwoFactorRepository for Memory {
    async fn row(&self, _user_id: Uuid) -> RepositoryResult<Option<TwoFactorRow>> {
        let mut row = self.row.lock().unwrap().clone();
        row.recovery_left = self.codes.lock().unwrap().values().filter(|u| !**u).count() as i64;
        Ok(Some(row))
    }
    async fn store_secret(&self, _user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()> {
        let mut row = self.row.lock().unwrap();
        row.secret_enc = Some(sealed);
        row.plain_secret = None;
        Ok(())
    }
    async fn set_pending(&self, _user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()> {
        self.row.lock().unwrap().pending_enc = Some(sealed);
        Ok(())
    }
    async fn enable(
        &self,
        _user_id: Uuid,
        step: i64,
        hashes: Vec<Vec<u8>>,
        expected: Vec<u8>,
    ) -> RepositoryResult<bool> {
        let mut row = self.row.lock().unwrap();
        if row.is_on() || row.pending_enc.as_ref() != Some(&expected) {
            return Ok(false);
        }
        row.enabled = true;
        row.secret_enc = row.pending_enc.take();
        row.plain_secret = None;
        row.failures = 0;
        row.locked_until = None;
        row.epoch += 1;
        *self.last_step.lock().unwrap() = Some(step);
        *self.codes.lock().unwrap() = hashes.into_iter().map(|h| (h, false)).collect();
        Ok(true)
    }
    async fn replace_recovery_codes(
        &self,
        _user_id: Uuid,
        hashes: Vec<Vec<u8>>,
    ) -> RepositoryResult<()> {
        *self.codes.lock().unwrap() = hashes.into_iter().map(|h| (h, false)).collect();
        Ok(())
    }
    async fn accept_step(&self, _user_id: Uuid, step: i64) -> RepositoryResult<bool> {
        let mut last = self.last_step.lock().unwrap();
        if last.is_some_and(|l| l >= step) {
            return Ok(false);
        }
        *last = Some(step);
        let mut row = self.row.lock().unwrap();
        row.failures = 0;
        row.locked_until = None;
        Ok(true)
    }
    async fn use_recovery_code(&self, _user_id: Uuid, hash: Vec<u8>) -> RepositoryResult<bool> {
        let mut codes = self.codes.lock().unwrap();
        match codes.get_mut(&hash) {
            Some(used) if !*used => {
                *used = true;
                let mut row = self.row.lock().unwrap();
                row.failures = 0;
                row.locked_until = None;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    async fn begin_attempt(&self, _user_id: Uuid) -> RepositoryResult<Attempt> {
        let now = *self.now.lock().unwrap();
        let mut row = self.row.lock().unwrap();
        if let Some(until) = row.locked_until
            && until > now
        {
            return Ok(Attempt::Locked(Some(until)));
        }
        row.failures += 1;
        Ok(Attempt::Counted(row.failures))
    }
    async fn lock(&self, _user_id: Uuid) -> RepositoryResult<bool> {
        let now = *self.now.lock().unwrap();
        let mut row = self.row.lock().unwrap();
        if row.locked_until.is_some_and(|until| until > now) {
            return Ok(false);
        }
        row.failures = 0;
        row.locked_until = Some(now + Duration::minutes(i64::from(LOCK_MINUTES)));
        Ok(true)
    }
    async fn disable(&self, _user_id: Uuid) -> RepositoryResult<()> {
        let mut row = self.row.lock().unwrap();
        row.enabled = false;
        row.secret_enc = None;
        row.pending_enc = None;
        row.plain_secret = None;
        row.failures = 0;
        row.locked_until = None;
        row.epoch += 1;
        self.codes.lock().unwrap().clear();
        Ok(())
    }
    async fn mark_required(&self, _user_id: Uuid) -> RepositoryResult<()> {
        let now = *self.now.lock().unwrap();
        self.row.lock().unwrap().required_at.get_or_insert(now);
        Ok(())
    }
    async fn clear_required(&self, _user_id: Uuid) -> RepositoryResult<()> {
        self.row.lock().unwrap().required_at = None;
        Ok(())
    }
    async fn active_companies(&self, _user_id: Uuid) -> RepositoryResult<Vec<Uuid>> {
        Ok(Vec::new())
    }
}

/// Sets the second factor up through the service; the secret and the
/// recovery codes.
pub(crate) async fn set_up(
    memory: &Memory,
    key: &TwoFactorKey,
    user: Uuid,
    now: DateTime<Utc>,
) -> (Vec<u8>, Vec<String>) {
    let setup = service::begin_setup(memory, key, user).await.unwrap();
    let secret = Secret::try_from_base32(&setup.secret)
        .unwrap()
        .as_ref()
        .to_vec();
    let codes = service::confirm_setup(memory, key, user, &service::code_now(&secret, now), now)
        .await
        .unwrap();
    (secret, codes)
}

#[tokio::test]
async fn setup_needs_a_code_of_the_new_secret_and_returns_the_codes_once() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    assert!(matches!(
        service::confirm_setup(&memory, &key, user, "123456", now).await,
        Err(TwoFactorError::NoPending)
    ));
    let setup = service::begin_setup(&memory, &key, user).await.unwrap();
    assert!(setup.uri.contains(&setup.secret));
    let secret = Secret::try_from_base32(&setup.secret)
        .unwrap()
        .as_ref()
        .to_vec();
    // The pending secret is stored encrypted, not in plain.
    let pending = memory.row.lock().unwrap().pending_enc.clone().unwrap();
    assert_eq!(key.open(user, &pending), Some(secret.clone()));
    let wrong = code_at_step(&secret, 1).unwrap();
    assert!(matches!(
        service::confirm_setup(&memory, &key, user, &wrong, now).await,
        Err(TwoFactorError::Invalid)
    ));
    assert!(!memory.row.lock().unwrap().enabled);
    let codes = service::confirm_setup(&memory, &key, user, &service::code_now(&secret, now), now)
        .await
        .unwrap();
    assert_eq!(codes.len(), RECOVERY_CODES);
    assert!(memory.row.lock().unwrap().enabled);
    // Only hashes are kept.
    let stored = memory.codes.lock().unwrap().clone();
    assert!(stored.keys().all(|h| h.len() == 32));
    assert!(
        codes
            .iter()
            .all(|c| stored.contains_key(&key.code_hash(user, c)))
    );
    // Set up again only after turning it off.
    assert!(matches!(
        service::begin_setup(&memory, &key, user).await,
        Err(TwoFactorError::AlreadyOn)
    ));
}

#[tokio::test]
async fn a_code_is_accepted_once() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let (secret, _) = set_up(&memory, &key, user, now).await;
    // The confirming code itself cannot log in (same step).
    let code = service::code_now(&secret, now);
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Code(&code), now).await,
        Err(TwoFactorError::Invalid)
    ));
    // The next step's code: once.
    let later = now + Duration::seconds(30);
    let code = service::code_now(&secret, later);
    assert_eq!(
        service::verify(&memory, &key, user, Factor::Code(&code), later)
            .await
            .unwrap(),
        Passed::Code
    );
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Code(&code), later).await,
        Err(TwoFactorError::Invalid)
    ));
    // An older code (still within the skew) after a newer one: refused.
    let newest = later + Duration::seconds(30);
    let code_new = service::code_now(&secret, newest);
    service::verify(&memory, &key, user, Factor::Code(&code_new), newest)
        .await
        .unwrap();
    let code_old = service::code_now(&secret, later);
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Code(&code_old), newest).await,
        Err(TwoFactorError::Invalid)
    ));
}

#[tokio::test]
async fn five_wrong_codes_lock_the_second_factor() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let (secret, codes) = set_up(&memory, &key, user, now).await;
    let later = now + Duration::seconds(60);
    for attempt in 1..MAX_FAILURES {
        assert!(
            matches!(
                service::verify(&memory, &key, user, Factor::Code("000000"), later).await,
                Err(TwoFactorError::Invalid)
            ),
            "attempt {attempt}"
        );
    }
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Code("000000"), later).await,
        Err(TwoFactorError::LockedNow)
    ));
    // Locked: the right code and a recovery code are refused too.
    let right = service::code_now(&secret, later);
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Code(&right), later).await,
        Err(TwoFactorError::Locked(_))
    ));
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Recovery(&codes[0]), later).await,
        Err(TwoFactorError::Locked(_))
    ));
    // After 15 minutes the right code passes and the count starts again.
    let after = later + Duration::minutes(15) + Duration::seconds(30);
    *memory.now.lock().unwrap() = after;
    let right = service::code_now(&secret, after);
    assert_eq!(
        service::verify(&memory, &key, user, Factor::Code(&right), after)
            .await
            .unwrap(),
        Passed::Code
    );
    assert_eq!(memory.row.lock().unwrap().failures, 0);
}

#[tokio::test]
async fn a_recovery_code_is_used_once() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let (_, codes) = set_up(&memory, &key, user, now).await;
    assert_eq!(
        service::verify(&memory, &key, user, Factor::Recovery(&codes[3]), now)
            .await
            .unwrap(),
        Passed::Recovery {
            left: RECOVERY_CODES as i64 - 1
        }
    );
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Recovery(&codes[3]), now).await,
        Err(TwoFactorError::Invalid)
    ));
    // Typed in lower case without dashes: the same code.
    let typed = codes[4].to_lowercase().replace('-', "");
    assert!(
        service::verify(&memory, &key, user, Factor::Recovery(&typed), now)
            .await
            .is_ok()
    );
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Recovery("AAAA-BBBB-CCCC"), now).await,
        Err(TwoFactorError::Invalid)
    ));
}

#[tokio::test]
async fn new_recovery_codes_replace_the_old_ones() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let (secret, old) = set_up(&memory, &key, user, now).await;
    let later = now + Duration::seconds(30);
    let new = service::renew_recovery_codes(
        &memory,
        &key,
        user,
        &service::code_now(&secret, later),
        later,
    )
    .await
    .unwrap();
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Recovery(&old[0]), later).await,
        Err(TwoFactorError::Invalid)
    ));
    assert!(
        service::verify(&memory, &key, user, Factor::Recovery(&new[0]), later)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn disabling_is_refused_while_a_role_requires_it() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let (secret, _) = set_up(&memory, &key, user, now).await;
    let later = now + Duration::seconds(30);
    let code = service::code_now(&secret, later);
    assert!(matches!(
        service::disable(&memory, &key, user, &code, true, later).await,
        Err(TwoFactorError::StillRequired)
    ));
    assert!(memory.row.lock().unwrap().enabled);
    // Not required: a wrong code is refused, the right one turns it off.
    assert!(matches!(
        service::disable(&memory, &key, user, "000000", false, later).await,
        Err(TwoFactorError::Invalid)
    ));
    service::disable(&memory, &key, user, &code, false, later)
        .await
        .unwrap();
    let row = memory.row.lock().unwrap();
    assert!(!row.enabled && row.secret_enc.is_none());
    assert!(memory.codes.lock().unwrap().is_empty());
}

/// A secret of the upstream code (plain base32) still works and is then
/// stored encrypted.
#[tokio::test]
async fn a_plain_upstream_secret_is_encrypted_on_first_use() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let secret = new_secret();
    {
        let mut row = memory.row.lock().unwrap();
        row.enabled = true;
        row.plain_secret = Some(base32(&secret));
    }
    let code = service::code_now(&secret, now);
    service::verify(&memory, &key, user, Factor::Code(&code), now)
        .await
        .unwrap();
    let row = memory.row.lock().unwrap();
    assert_eq!(row.plain_secret, None);
    assert_eq!(
        key.open(user, row.secret_enc.as_ref().unwrap()),
        Some(secret)
    );
}

#[tokio::test]
async fn a_secret_under_another_key_is_reported_not_guessed() {
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    {
        let mut row = memory.row.lock().unwrap();
        row.enabled = true;
        row.secret_enc = Some(TwoFactorKey::from_master(b"old key").seal(user, &new_secret()));
    }
    assert!(matches!(
        service::verify(&memory, &key(), user, Factor::Code("123456"), now).await,
        Err(TwoFactorError::Unreadable)
    ));
}

/// A repository that counts the checks of a recovery code and gives way
/// at each step, so parallel attempts interleave.
pub(crate) struct Counting<'a> {
    pub inner: &'a (dyn TwoFactorRepository + Sync),
    pub checks: std::sync::atomic::AtomicUsize,
}

impl<'a> Counting<'a> {
    pub(crate) fn new(inner: &'a (dyn TwoFactorRepository + Sync)) -> Self {
        Counting {
            inner,
            checks: std::sync::atomic::AtomicUsize::new(0),
        }
    }
    pub(crate) fn checks(&self) -> usize {
        self.checks.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[async_trait]
impl TwoFactorRepository for Counting<'_> {
    async fn row(&self, user_id: Uuid) -> RepositoryResult<Option<TwoFactorRow>> {
        tokio::task::yield_now().await;
        self.inner.row(user_id).await
    }
    async fn store_secret(&self, user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()> {
        self.inner.store_secret(user_id, sealed).await
    }
    async fn set_pending(&self, user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()> {
        self.inner.set_pending(user_id, sealed).await
    }
    async fn enable(
        &self,
        user_id: Uuid,
        step: i64,
        hashes: Vec<Vec<u8>>,
        expected: Vec<u8>,
    ) -> RepositoryResult<bool> {
        self.inner.enable(user_id, step, hashes, expected).await
    }
    async fn replace_recovery_codes(
        &self,
        user_id: Uuid,
        hashes: Vec<Vec<u8>>,
    ) -> RepositoryResult<()> {
        self.inner.replace_recovery_codes(user_id, hashes).await
    }
    async fn accept_step(&self, user_id: Uuid, step: i64) -> RepositoryResult<bool> {
        self.inner.accept_step(user_id, step).await
    }
    async fn use_recovery_code(&self, user_id: Uuid, hash: Vec<u8>) -> RepositoryResult<bool> {
        self.checks
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        tokio::task::yield_now().await;
        self.inner.use_recovery_code(user_id, hash).await
    }
    async fn begin_attempt(&self, user_id: Uuid) -> RepositoryResult<Attempt> {
        tokio::task::yield_now().await;
        let attempt = self.inner.begin_attempt(user_id).await;
        tokio::task::yield_now().await;
        attempt
    }
    async fn lock(&self, user_id: Uuid) -> RepositoryResult<bool> {
        self.inner.lock(user_id).await
    }
    async fn disable(&self, user_id: Uuid) -> RepositoryResult<()> {
        self.inner.disable(user_id).await
    }
    async fn mark_required(&self, user_id: Uuid) -> RepositoryResult<()> {
        self.inner.mark_required(user_id).await
    }
    async fn clear_required(&self, user_id: Uuid) -> RepositoryResult<()> {
        self.inner.clear_required(user_id).await
    }
    async fn active_companies(&self, user_id: Uuid) -> RepositoryResult<Vec<Uuid>> {
        self.inner.active_companies(user_id).await
    }
}

/// 50 wrong recovery codes at once: at most `MAX_FAILURES` are checked,
/// the lock is reported once, the rest are refused unchecked.
pub(crate) async fn fifty_at_once(
    repo: &(dyn TwoFactorRepository + Sync),
    key: &TwoFactorKey,
    user: Uuid,
) {
    let counting = Counting::new(repo);
    let now = Utc::now();
    let attempts = (0..50).map(|i| {
        let wrong = format!("AAAA-BBBB-{i:04}");
        let counting = &counting;
        async move { service::verify(counting, key, user, Factor::Recovery(&wrong), now).await }
    });
    let results = futures_util::future::join_all(attempts).await;
    let (mut invalid, mut locked_now, mut locked) = (0, 0, 0);
    for result in results {
        match result {
            Err(TwoFactorError::Invalid) => invalid += 1,
            Err(TwoFactorError::LockedNow) => locked_now += 1,
            Err(TwoFactorError::Locked(_)) => locked += 1,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(
        counting.checks() <= MAX_FAILURES as usize,
        "{} checks",
        counting.checks()
    );
    assert_eq!(locked_now, 1, "the lock is reported once");
    assert_eq!(invalid + locked_now + locked, 50);
    assert!(invalid < MAX_FAILURES);
}

#[tokio::test]
async fn fifty_wrong_codes_at_once_are_checked_at_most_five_times() {
    let key = key();
    let user = Uuid::now_v7();
    let now = Utc::now();
    let memory = Memory::new(now);
    set_up(&memory, &key, user, now).await;
    fifty_at_once(&memory, &key, user).await;
    assert!(memory.row.lock().unwrap().locked_until.is_some());
}

/// A setup started again between reading the pending secret and turning
/// it on: the code of the first secret does not turn the second one on.
#[tokio::test]
async fn confirm_turns_on_only_the_secret_it_checked() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let first = service::begin_setup(&memory, &key, user).await.unwrap();
    let first_secret = Secret::try_from_base32(&first.secret)
        .unwrap()
        .as_ref()
        .to_vec();
    let checked = memory.row.lock().unwrap().pending_enc.clone().unwrap();
    service::begin_setup(&memory, &key, user).await.unwrap();
    assert!(
        !memory.enable(user, 1, Vec::new(), checked).await.unwrap(),
        "another pending secret"
    );
    assert!(!memory.row.lock().unwrap().enabled);
    // Through the service: the first secret's code is not the pending one.
    assert!(matches!(
        service::confirm_setup(
            &memory,
            &key,
            user,
            &service::code_now(&first_secret, now),
            now
        )
        .await,
        Err(TwoFactorError::Invalid)
    ));
    assert!(!memory.row.lock().unwrap().enabled);
}

/// `is_mfa_enabled` without a secret (upstream data) counts as not set up.
#[tokio::test]
async fn on_without_a_secret_can_be_set_up() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    memory.row.lock().unwrap().enabled = true;
    assert!(matches!(
        service::verify(&memory, &key, user, Factor::Code("123456"), now).await,
        Err(TwoFactorError::NotOn)
    ));
    set_up(&memory, &key, user, now).await;
    assert!(memory.row.lock().unwrap().is_on());
}

/// Turning on and off raises the setup counter, and a pass reports it.
#[tokio::test]
async fn the_setup_counter_goes_up_on_and_off() {
    let key = key();
    let user = Uuid::now_v7();
    let now = at(1_800_000_000);
    let memory = Memory::new(now);
    let (secret, _) = set_up(&memory, &key, user, now).await;
    assert_eq!(memory.row.lock().unwrap().epoch, 1);
    let later = now + Duration::seconds(30);
    let (_, epoch) = service::verify_with_epoch(
        &memory,
        &key,
        user,
        Factor::Code(&service::code_now(&secret, later)),
        later,
    )
    .await
    .unwrap();
    assert_eq!(epoch, 1);
    let latest = later + Duration::seconds(30);
    service::disable(
        &memory,
        &key,
        user,
        &service::code_now(&secret, latest),
        false,
        latest,
    )
    .await
    .unwrap();
    assert_eq!(memory.row.lock().unwrap().epoch, 2);
    set_up(&memory, &key, user, latest).await;
    assert_eq!(memory.row.lock().unwrap().epoch, 3);
}

#[test]
fn the_password_is_checked_with_argon2() {
    let hash = crate::manager::auth::service::generate_password_hash(b"correct horse").unwrap();
    assert!(service::check_password(&hash, "correct horse").is_ok());
    assert!(matches!(
        service::check_password(&hash, "wrong"),
        Err(TwoFactorError::WrongPassword)
    ));
}

/// The routes: the password before a setup and its confirmation, the
/// limit per address, the lock logged once.
mod routes {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::extractors::{ClientContext, ValidJson};
    use crate::common::handler::tests::extract_json_response;
    use crate::common::tests::MockAppState;
    use crate::manager::auth::dto::claims::Claims;
    use crate::manager::auth::middleware::AuthenticatedUser;
    use crate::manager::auth::model::{AccountEventLogEntry, AccountEventStatus, AccountEventType};
    use crate::manager::auth::repository::MockAuthRepository;
    use crate::manager::two_factor::handler::{self, CodeRequest, ConfirmRequest, PasswordRequest};
    use crate::manager::users::model::User;
    use axum::extract::State;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    type Events = Arc<Mutex<Vec<(AccountEventType, AccountEventStatus)>>>;

    struct World {
        user: Uuid,
        memory: Arc<Memory>,
        events: Events,
        /// Failures from the address in the last hour.
        failures: Arc<AtomicI64>,
        state: Arc<MockAppState>,
    }

    fn world() -> World {
        let user = Uuid::now_v7();
        let memory = Arc::new(Memory::new(Utc::now()));
        let events: Events = Arc::default();
        let failures = Arc::new(AtomicI64::new(0));
        let mut repo = MockAuthRepository::new();
        let hash = crate::manager::auth::service::generate_password_hash(b"correct horse").unwrap();
        repo.expect_get_user_by_id().returning(move |id| {
            Ok(User {
                id,
                email: "owner@example.com".into(),
                password_hash: hash.clone(),
                first_name: None,
                last_name: None,
                phone: None,
                status: "active".into(),
                last_login_at: None,
                profile_picture_url: None,
                locale: "hu-HU".into(),
                invited_by: None,
                email_verified_at: Some(Utc::now()),
                created_at: Utc::now(),
                updated_at: Utc::now(),
                deleted_at: None,
                is_mfa_enabled: false,
                mfa_secret: None,
                timezone: "Europe/Budapest".into(),
            })
        });
        repo.expect_account_event_log_ip_and_event_status_count()
            .returning({
                let failures = failures.clone();
                move |_, _, _| Ok(failures.load(Ordering::SeqCst))
            });
        repo.expect_insert_account_event_log().returning({
            let events = events.clone();
            move |user_id, identifier, event_type, status, _, user_agent, metadata| {
                events
                    .lock()
                    .unwrap()
                    .push((event_type.clone(), status.clone()));
                Ok(AccountEventLogEntry {
                    id: Uuid::now_v7(),
                    user_id,
                    identifier,
                    event_type,
                    status,
                    ip_address: None,
                    user_agent,
                    metadata,
                    created_at: Utc::now(),
                })
            }
        });
        let repo = Arc::new(repo);
        let mut state = MockAppState::new();
        state.expect_auth_repo().returning(move || repo.clone());
        state.expect_two_factor_repo().returning({
            let memory = memory.clone();
            move || memory.clone()
        });
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        World {
            user,
            memory,
            events,
            failures,
            state: Arc::new(state),
        }
    }

    impl World {
        fn claims(&self) -> AuthenticatedUser {
            let config = test_app_config_builder().build().unwrap();
            AuthenticatedUser(
                Claims::from_token(
                    &crate::common::handler::tests::generate_valid_jwt(Some(self.user), None),
                    config.auth().jwt_secret().as_bytes(),
                    config.auth().jwt_issuer(),
                    &format!("{}-api", config.auth().jwt_audience()),
                )
                .unwrap(),
            )
        }
        fn client(&self) -> ClientContext {
            ClientContext {
                ip: "192.0.2.7".parse().unwrap(),
                user_agent: None,
            }
        }
        async fn setup(&self, password: &str) -> (StatusCode, serde_json::Value) {
            let response = handler::setup(
                self.claims(),
                State(self.state.clone()),
                self.client(),
                ValidJson(PasswordRequest {
                    password: password.into(),
                }),
            )
            .await
            .into_response();
            (response.status(), extract_json_response(response).await)
        }
        async fn confirm(&self, code: &str, password: &str) -> StatusCode {
            handler::confirm(
                self.claims(),
                State(self.state.clone()),
                self.client(),
                ValidJson(ConfirmRequest {
                    code: code.into(),
                    password: password.into(),
                }),
            )
            .await
            .into_response()
            .status()
        }
        fn count(&self, event: AccountEventType, status: AccountEventStatus) -> usize {
            self.events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| **e == (event.clone(), status.clone()))
                .count()
        }
    }

    #[tokio::test]
    async fn setup_and_confirm_need_the_password() {
        let world = world();
        let (status, _) = world.setup("wrong").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(world.memory.row.lock().unwrap().pending_enc.is_none());
        assert_eq!(
            world.count(AccountEventType::MfaEnable, AccountEventStatus::Failure),
            1
        );
        let (status, body) = world.setup("correct horse").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let secret = Secret::try_from_base32(body["data"]["secret"].as_str().unwrap())
            .unwrap()
            .as_ref()
            .to_vec();
        let code = service::code_now(&secret, Utc::now());
        assert_eq!(
            world.confirm(&code, "wrong").await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert!(!world.memory.row.lock().unwrap().enabled);
        assert_eq!(world.confirm(&code, "correct horse").await, StatusCode::OK);
        assert!(world.memory.row.lock().unwrap().is_on());
    }

    #[tokio::test]
    async fn too_many_failures_from_an_address_are_refused() {
        let world = world();
        world.failures.store(10, Ordering::SeqCst);
        let (status, _) = world.setup("correct horse").await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!(world.memory.row.lock().unwrap().pending_enc.is_none());
        let response = handler::disable(
            world.claims(),
            State(world.state.clone()),
            world.client(),
            ValidJson(CodeRequest {
                code: "123456".into(),
            }),
        )
        .await
        .into_response();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn the_lock_is_logged_once() {
        let world = world();
        let (_, body) = world.setup("correct horse").await;
        assert!(body["data"]["secret"].is_string(), "{body}");
        for attempt in 1..=MAX_FAILURES + 2 {
            let status = world.confirm("000000", "correct horse").await;
            let expected = if attempt < MAX_FAILURES {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                StatusCode::TOO_MANY_REQUESTS
            };
            assert_eq!(status, expected, "attempt {attempt}");
        }
        assert_eq!(
            world.count(AccountEventType::AccountLocked, AccountEventStatus::Success),
            1
        );
    }
}
