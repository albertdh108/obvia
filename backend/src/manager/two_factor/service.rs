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

//! The steps of the second factor, on its repository: verify a code or a
//! recovery code (at login and before a change), set it up, confirm it,
//! new recovery codes, turn it off.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde_json::json;
use thiserror::Error;
use tracing::Level;
use uuid::Uuid;

use super::repository::{Attempt, TwoFactorRepository, TwoFactorRow};
use super::{
    LOCK_MINUTES, MAX_FAILURES, TwoFactorKey, base32, matching_step, new_recovery_codes,
    new_secret, otpauth_uri,
};
use crate::common::error::RepositoryError;
use crate::common::error::v2::{AppError, AppErrorVisibility};

pub const INVALID_CODE: &str = "Hibás kétlépcsős azonosító kód!";
pub const LOCKED: &str = "Túl sok próbálkozás történt. Próbáld újra {0} perc múlva!";
pub const NOT_ON: &str = "A kétlépcsős azonosítás nincs bekapcsolva";
pub const ALREADY_ON: &str = "A kétlépcsős azonosítás már be van kapcsolva";
pub const NO_PENDING: &str = "Nincs folyamatban lévő beállítás; kezdje újra";
pub const STILL_REQUIRED: &str =
    "A kétlépcsős azonosítás nem kapcsolható ki, amíg a szerepköre megköveteli";
pub const WRONG_PASSWORD: &str = "Hibás jelszó";
pub const UNREADABLE: &str =
    "A kétlépcsős azonosító titok nem olvasható; forduljon a rendszergazdához";

#[derive(Debug, Error)]
pub enum TwoFactorError {
    #[error("{}", INVALID_CODE)]
    Invalid,
    /// Locked for this many minutes.
    #[error("locked for {0} minutes")]
    Locked(i64),
    /// This attempt locked it (for `LOCK_MINUTES`): to be logged.
    #[error("locked now")]
    LockedNow,
    #[error("{}", WRONG_PASSWORD)]
    WrongPassword,
    #[error("{}", NOT_ON)]
    NotOn,
    #[error("{}", ALREADY_ON)]
    AlreadyOn,
    #[error("{}", NO_PENDING)]
    NoPending,
    #[error("{}", STILL_REQUIRED)]
    StillRequired,
    #[error("{}", UNREADABLE)]
    Unreadable,
    #[error("user not found")]
    UserGone,
    #[error("{0}")]
    Internal(String),
    #[error("{0}")]
    Repository(#[from] RepositoryError),
}

impl From<TwoFactorError> for AppError {
    fn from(value: TwoFactorError) -> Self {
        let user_facing = |status: StatusCode, message: String| {
            AppError::new(
                Level::INFO,
                status,
                AppErrorVisibility::UserFacing,
                json!({"message": message}),
            )
        };
        match value {
            TwoFactorError::Invalid => {
                user_facing(StatusCode::UNPROCESSABLE_ENTITY, INVALID_CODE.into())
            }
            TwoFactorError::WrongPassword => {
                user_facing(StatusCode::UNPROCESSABLE_ENTITY, WRONG_PASSWORD.into())
            }
            TwoFactorError::LockedNow => user_facing(
                StatusCode::TOO_MANY_REQUESTS,
                LOCKED.replace("{0}", &LOCK_MINUTES.to_string()),
            ),
            TwoFactorError::Locked(minutes) => user_facing(
                StatusCode::TOO_MANY_REQUESTS,
                LOCKED.replace("{0}", &minutes.to_string()),
            ),
            TwoFactorError::NotOn
            | TwoFactorError::AlreadyOn
            | TwoFactorError::NoPending
            | TwoFactorError::StillRequired => user_facing(StatusCode::CONFLICT, value.to_string()),
            TwoFactorError::Unreadable => {
                tracing::error!("a two-factor secret does not decrypt with the configured key");
                user_facing(StatusCode::INTERNAL_SERVER_ERROR, UNREADABLE.into())
            }
            TwoFactorError::UserGone => {
                user_facing(StatusCode::UNAUTHORIZED, "Hozzáférés megtagadva!".into())
            }
            TwoFactorError::Internal(_) | TwoFactorError::Repository(_) => AppError::new(
                Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": value.to_string()}),
            ),
        }
    }
}

pub type TwoFactorResult<T> = Result<T, TwoFactorError>;

/// What the user gives as the second factor.
#[derive(Debug, Clone, Copy)]
pub enum Factor<'a> {
    /// A 6-digit code of the authenticator app.
    Code(&'a str),
    /// One of the recovery codes.
    Recovery(&'a str),
}

/// How the second factor was passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passed {
    Code,
    /// A recovery code; this many are left.
    Recovery {
        left: i64,
    },
}

/// A secret being set up: for the QR code and for typing in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub secret: String,
    pub uri: String,
}

async fn row_of(repo: &dyn TwoFactorRepository, user: Uuid) -> TwoFactorResult<TwoFactorRow> {
    repo.row(user).await?.ok_or(TwoFactorError::UserGone)
}

fn minutes_left(until: DateTime<Utc>, now: DateTime<Utc>) -> i64 {
    let seconds = (until - now).num_seconds().max(1);
    (seconds + 59) / 60
}

fn unix(now: DateTime<Utc>) -> u64 {
    u64::try_from(now.timestamp()).unwrap_or(0)
}

/// The user's secret: decrypted, or the upstream plain one, which is then
/// stored encrypted and removed.
async fn secret_of(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
    row: &TwoFactorRow,
) -> TwoFactorResult<Vec<u8>> {
    if let Some(sealed) = &row.secret_enc {
        return key.open(user, sealed).ok_or(TwoFactorError::Unreadable);
    }
    let plain = row
        .plain_secret
        .as_ref()
        .ok_or(TwoFactorError::Unreadable)?;
    let secret = totp_rs::Secret::try_from_base32(plain)
        .map_err(|_| TwoFactorError::Unreadable)?
        .as_ref()
        .to_vec();
    repo.store_secret(user, key.seal(user, &secret)).await?;
    Ok(secret)
}

/// Counts the attempt before it is checked: parallel attempts each get
/// their own number, and only the first `MAX_FAILURES` since the last
/// success are checked. Past that, or while locked, refused unchecked.
async fn count_attempt(
    repo: &dyn TwoFactorRepository,
    user: Uuid,
    now: DateTime<Utc>,
) -> TwoFactorResult<i32> {
    match repo.begin_attempt(user).await? {
        Attempt::Counted(number) if number > MAX_FAILURES => Err(lock(repo, user).await),
        Attempt::Counted(number) => Ok(number),
        Attempt::Locked(until) => Err(TwoFactorError::Locked(
            until.map_or(i64::from(LOCK_MINUTES), |until| minutes_left(until, now)),
        )),
    }
}

/// Locks the second factor; `LockedNow` for the attempt that locked it.
async fn lock(repo: &dyn TwoFactorRepository, user: Uuid) -> TwoFactorError {
    match repo.lock(user).await {
        Ok(true) => TwoFactorError::LockedNow,
        Ok(false) => TwoFactorError::Locked(i64::from(LOCK_MINUTES)),
        Err(e) => e.into(),
    }
}

/// The error of a wrong entry, attempt `number`: the last one allowed
/// locks the second factor.
async fn failed(repo: &dyn TwoFactorRepository, user: Uuid, number: i32) -> TwoFactorError {
    if number >= MAX_FAILURES {
        lock(repo, user).await
    } else {
        TwoFactorError::Invalid
    }
}

/// Checks the second factor of a user who has it on: a code once (in its
/// time step or a later one than the last accepted), a recovery code once;
/// five wrong entries lock it for 15 minutes.
pub async fn verify(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
    factor: Factor<'_>,
    now: DateTime<Utc>,
) -> TwoFactorResult<Passed> {
    verify_with_epoch(repo, key, user, factor, now)
        .await
        .map(|(passed, _)| passed)
}

/// `verify`, with the setup counter the factor was passed at (for the
/// token's claim).
pub async fn verify_with_epoch(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
    factor: Factor<'_>,
    now: DateTime<Utc>,
) -> TwoFactorResult<(Passed, i32)> {
    let row = row_of(repo, user).await?;
    if !row.is_on() {
        return Err(TwoFactorError::NotOn);
    }
    let number = count_attempt(repo, user, now).await?;
    let passed = match factor {
        Factor::Code(code) => {
            let secret = secret_of(repo, key, user, &row).await?;
            match matching_step(&secret, code, unix(now)) {
                Some(step) if repo.accept_step(user, step_i64(step)).await? => Passed::Code,
                _ => return Err(failed(repo, user, number).await),
            }
        }
        Factor::Recovery(code) => {
            if repo
                .use_recovery_code(user, key.code_hash(user, code))
                .await?
            {
                Passed::Recovery {
                    left: (row.recovery_left - 1).max(0),
                }
            } else {
                return Err(failed(repo, user, number).await);
            }
        }
    };
    Ok((passed, row.epoch))
}

/// Checks the password of the user before a change of the second factor.
pub fn check_password(password_hash: &str, password: &str) -> TwoFactorResult<()> {
    use argon2::{Argon2, PasswordHash, PasswordVerifier};
    let parsed = PasswordHash::new(password_hash)
        .map_err(|e| TwoFactorError::Internal(format!("password hash: {e}")))?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| TwoFactorError::WrongPassword)
}

fn step_i64(step: u64) -> i64 {
    i64::try_from(step).unwrap_or(i64::MAX)
}

/// Starts the setup: a new secret, kept as pending until a code confirms
/// it. Refused when the second factor is on (turn it off first).
pub async fn begin_setup(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
) -> TwoFactorResult<Setup> {
    let row = row_of(repo, user).await?;
    if row.is_on() {
        return Err(TwoFactorError::AlreadyOn);
    }
    let secret = new_secret();
    let uri = otpauth_uri(&secret, &row.email).map_err(TwoFactorError::Internal)?;
    repo.set_pending(user, key.seal(user, &secret)).await?;
    Ok(Setup {
        secret: base32(&secret),
        uri,
    })
}

/// Confirms the pending secret with a code of the app: the second factor
/// is on, and the recovery codes are returned (shown once).
pub async fn confirm_setup(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
    code: &str,
    now: DateTime<Utc>,
) -> TwoFactorResult<Vec<String>> {
    let row = row_of(repo, user).await?;
    if row.is_on() {
        return Err(TwoFactorError::AlreadyOn);
    }
    let sealed = row.pending_enc.clone().ok_or(TwoFactorError::NoPending)?;
    let secret = key.open(user, &sealed).ok_or(TwoFactorError::NoPending)?;
    let number = count_attempt(repo, user, now).await?;
    let Some(step) = matching_step(&secret, code, unix(now)) else {
        return Err(failed(repo, user, number).await);
    };
    let codes = new_recovery_codes();
    let hashes = codes.iter().map(|c| key.code_hash(user, c)).collect();
    // Only the secret checked here: a setup started meanwhile is not
    // turned on by this code.
    if !repo.enable(user, step_i64(step), hashes, sealed).await? {
        return Err(TwoFactorError::NoPending);
    }
    Ok(codes)
}

/// New recovery codes (the old ones stop working), after a code of the app.
pub async fn renew_recovery_codes(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
    code: &str,
    now: DateTime<Utc>,
) -> TwoFactorResult<Vec<String>> {
    verify(repo, key, user, Factor::Code(code), now).await?;
    let codes = new_recovery_codes();
    let hashes = codes.iter().map(|c| key.code_hash(user, c)).collect();
    repo.replace_recovery_codes(user, hashes).await?;
    Ok(codes)
}

/// Turns the second factor off, after a code of the app; refused while a
/// role requires it (`required`).
pub async fn disable(
    repo: &dyn TwoFactorRepository,
    key: &TwoFactorKey,
    user: Uuid,
    code: &str,
    required: bool,
    now: DateTime<Utc>,
) -> TwoFactorResult<()> {
    if required {
        return Err(TwoFactorError::StillRequired);
    }
    verify(repo, key, user, Factor::Code(code), now).await?;
    repo.disable(user).await?;
    Ok(())
}

/// Test helper: the code of the app at `now`.
#[cfg(test)]
pub fn code_now(secret: &[u8], now: DateTime<Utc>) -> String {
    super::code_at_step(secret, unix(now) / super::STEP_SECONDS).unwrap()
}
