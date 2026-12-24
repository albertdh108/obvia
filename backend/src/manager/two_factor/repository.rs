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

//! The second factor in the main database (`users`, `mfa_recovery_codes`).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::common::error::RepositoryResult;

use super::LOCK_MINUTES;

/// A user's second factor as stored.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct TwoFactorRow {
    pub email: String,
    /// `is_mfa_enabled`: the second factor is on.
    pub enabled: bool,
    /// The upstream plain secret (base32); moved into `secret_enc` the
    /// first time it is read.
    pub plain_secret: Option<String>,
    pub secret_enc: Option<Vec<u8>>,
    pub pending_enc: Option<Vec<u8>>,
    pub failures: i32,
    pub locked_until: Option<DateTime<Utc>>,
    pub required_at: Option<DateTime<Utc>>,
    pub instance_admin: bool,
    /// Recovery codes not used yet.
    pub recovery_left: i64,
    /// The setup counter (`mfa_epoch`), carried by the token's claim.
    pub epoch: i32,
}

impl TwoFactorRow {
    /// On, with a secret: `is_mfa_enabled` without one counts as not set
    /// up (it can be set up again).
    pub fn is_on(&self) -> bool {
        self.enabled && (self.secret_enc.is_some() || self.plain_secret.is_some())
    }
}

/// An attempt at the second factor, counted before it is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt {
    /// The number of this attempt since the last success or lock.
    Counted(i32),
    /// Locked until then; not counted.
    Locked(Option<DateTime<Utc>>),
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait TwoFactorRepository: Send + Sync {
    /// The user's second factor; `None`: no such user (or deleted).
    async fn row(&self, user_id: Uuid) -> RepositoryResult<Option<TwoFactorRow>>;
    /// Stores the encrypted secret and empties the plain upstream column.
    async fn store_secret(&self, user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()>;
    /// A new secret being set up (replaces an earlier one not confirmed).
    async fn set_pending(&self, user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()>;
    /// Turns the pending secret on, with the step of its confirming code
    /// and new recovery codes, and raises the setup counter; false when the
    /// pending secret is not `expected` (another setup started meanwhile)
    /// or the second factor is already on.
    async fn enable(
        &self,
        user_id: Uuid,
        step: i64,
        code_hashes: Vec<Vec<u8>>,
        expected: Vec<u8>,
    ) -> RepositoryResult<bool>;
    /// Replaces the recovery codes.
    async fn replace_recovery_codes(
        &self,
        user_id: Uuid,
        code_hashes: Vec<Vec<u8>>,
    ) -> RepositoryResult<()>;
    /// Accepts a code of `step` once: only a step later than the last one
    /// accepted. Resets the failures. False: the step was used (replay).
    async fn accept_step(&self, user_id: Uuid, step: i64) -> RepositoryResult<bool>;
    /// Uses a recovery code once. Resets the failures. False: unknown or
    /// used.
    async fn use_recovery_code(&self, user_id: Uuid, code_hash: Vec<u8>) -> RepositoryResult<bool>;
    /// Counts an attempt before it is checked, in one statement (parallel
    /// attempts each get their own number); not while locked. A success
    /// resets the count (`accept_step`, `use_recovery_code`, `enable`).
    async fn begin_attempt(&self, user_id: Uuid) -> RepositoryResult<Attempt>;
    /// Locks the second factor for `LOCK_MINUTES` and resets the count;
    /// false when it is already locked (another attempt locked it).
    async fn lock(&self, user_id: Uuid) -> RepositoryResult<bool>;
    /// Turns the second factor off, removes its secret and codes and raises
    /// the setup counter.
    async fn disable(&self, user_id: Uuid) -> RepositoryResult<()>;
    /// Records that a role requires the second factor (the grace period
    /// starts at the first time).
    async fn mark_required(&self, user_id: Uuid) -> RepositoryResult<()>;
    /// No role requires it any more.
    async fn clear_required(&self, user_id: Uuid) -> RepositoryResult<()>;
    /// The companies the user is an active member of (where a role could
    /// require the second factor).
    async fn active_companies(&self, user_id: Uuid) -> RepositoryResult<Vec<Uuid>>;
}

#[async_trait]
impl TwoFactorRepository for PgPool {
    async fn row(&self, user_id: Uuid) -> RepositoryResult<Option<TwoFactorRow>> {
        Ok(sqlx::query_as(
            "SELECT u.email, u.is_mfa_enabled AS enabled, u.mfa_secret AS plain_secret,
                    u.mfa_secret_enc AS secret_enc, u.mfa_pending_secret_enc AS pending_enc,
                    u.mfa_failures AS failures, u.mfa_locked_until AS locked_until,
                    u.mfa_required_at AS required_at, u.is_instance_admin AS instance_admin,
                    u.mfa_epoch AS epoch,
                    (SELECT count(*) FROM mfa_recovery_codes c
                     WHERE c.user_id = u.id AND c.used_at IS NULL) AS recovery_left
             FROM users u WHERE u.id = $1 AND u.deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_optional(self)
        .await?)
    }

    async fn store_secret(&self, user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()> {
        sqlx::query("UPDATE users SET mfa_secret_enc = $2, mfa_secret = NULL WHERE id = $1")
            .bind(user_id)
            .bind(sealed)
            .execute(self)
            .await?;
        Ok(())
    }

    async fn set_pending(&self, user_id: Uuid, sealed: Vec<u8>) -> RepositoryResult<()> {
        sqlx::query("UPDATE users SET mfa_pending_secret_enc = $2 WHERE id = $1")
            .bind(user_id)
            .bind(sealed)
            .execute(self)
            .await?;
        Ok(())
    }

    async fn enable(
        &self,
        user_id: Uuid,
        step: i64,
        code_hashes: Vec<Vec<u8>>,
        expected: Vec<u8>,
    ) -> RepositoryResult<bool> {
        let mut tx = self.begin().await?;
        let done = sqlx::query(
            "UPDATE users SET is_mfa_enabled = true, mfa_secret_enc = mfa_pending_secret_enc,
                    mfa_pending_secret_enc = NULL, mfa_secret = NULL, mfa_last_step = $2,
                    mfa_failures = 0, mfa_locked_until = NULL, mfa_epoch = mfa_epoch + 1
             WHERE id = $1 AND mfa_pending_secret_enc = $3
               AND NOT (is_mfa_enabled AND (mfa_secret_enc IS NOT NULL OR mfa_secret IS NOT NULL))",
        )
        .bind(user_id)
        .bind(step)
        .bind(expected)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if !done {
            return Ok(false);
        }
        replace_codes(&mut tx, user_id, &code_hashes).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn replace_recovery_codes(
        &self,
        user_id: Uuid,
        code_hashes: Vec<Vec<u8>>,
    ) -> RepositoryResult<()> {
        let mut tx = self.begin().await?;
        replace_codes(&mut tx, user_id, &code_hashes).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn accept_step(&self, user_id: Uuid, step: i64) -> RepositoryResult<bool> {
        Ok(sqlx::query(
            "UPDATE users SET mfa_last_step = $2, mfa_failures = 0, mfa_locked_until = NULL
             WHERE id = $1 AND (mfa_last_step IS NULL OR mfa_last_step < $2)",
        )
        .bind(user_id)
        .bind(step)
        .execute(self)
        .await?
        .rows_affected()
            == 1)
    }

    async fn use_recovery_code(&self, user_id: Uuid, code_hash: Vec<u8>) -> RepositoryResult<bool> {
        let mut tx = self.begin().await?;
        let used = sqlx::query(
            "UPDATE mfa_recovery_codes SET used_at = now()
             WHERE user_id = $1 AND code_hash = $2 AND used_at IS NULL",
        )
        .bind(user_id)
        .bind(code_hash)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if used {
            sqlx::query("UPDATE users SET mfa_failures = 0, mfa_locked_until = NULL WHERE id = $1")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(used)
    }

    async fn begin_attempt(&self, user_id: Uuid) -> RepositoryResult<Attempt> {
        let counted: Option<i32> = sqlx::query_scalar(
            "UPDATE users SET mfa_failures = mfa_failures + 1
             WHERE id = $1 AND (mfa_locked_until IS NULL OR mfa_locked_until <= now())
             RETURNING mfa_failures",
        )
        .bind(user_id)
        .fetch_optional(self)
        .await?;
        if let Some(number) = counted {
            return Ok(Attempt::Counted(number));
        }
        let until: Option<Option<DateTime<Utc>>> =
            sqlx::query_scalar("SELECT mfa_locked_until FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(self)
                .await?;
        Ok(Attempt::Locked(until.flatten()))
    }

    async fn lock(&self, user_id: Uuid) -> RepositoryResult<bool> {
        let done = sqlx::query(
            "UPDATE users SET mfa_failures = 0,
                    mfa_locked_until = now() + make_interval(mins => $2)
             WHERE id = $1 AND (mfa_locked_until IS NULL OR mfa_locked_until <= now())",
        )
        .bind(user_id)
        .bind(LOCK_MINUTES)
        .execute(self)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    async fn disable(&self, user_id: Uuid) -> RepositoryResult<()> {
        let mut tx = self.begin().await?;
        sqlx::query(
            "UPDATE users SET is_mfa_enabled = false, mfa_secret = NULL, mfa_secret_enc = NULL,
                    mfa_pending_secret_enc = NULL, mfa_failures = 0, mfa_locked_until = NULL,
                    mfa_epoch = mfa_epoch + 1, sessions_revoked_at = NOW()
             WHERE id = $1",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        // Turning the second factor off ends every session (docs/security.md).
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM mfa_recovery_codes WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn mark_required(&self, user_id: Uuid) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE users SET mfa_required_at = now()
             WHERE id = $1 AND mfa_required_at IS NULL",
        )
        .bind(user_id)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn clear_required(&self, user_id: Uuid) -> RepositoryResult<()> {
        sqlx::query("UPDATE users SET mfa_required_at = NULL WHERE id = $1")
            .bind(user_id)
            .execute(self)
            .await?;
        Ok(())
    }

    async fn active_companies(&self, user_id: Uuid) -> RepositoryResult<Vec<Uuid>> {
        Ok(sqlx::query_scalar(
            "SELECT ut.tenant_id FROM user_tenants ut JOIN tenants t ON t.id = ut.tenant_id
             WHERE ut.user_id = $1 AND ut.deleted_at IS NULL AND ut.status = 'active'
               AND t.deleted_at IS NULL
             ORDER BY ut.tenant_id",
        )
        .bind(user_id)
        .fetch_all(self)
        .await?)
    }
}

async fn replace_codes(
    tx: &mut sqlx::PgConnection,
    user_id: Uuid,
    code_hashes: &[Vec<u8>],
) -> RepositoryResult<()> {
    sqlx::query("DELETE FROM mfa_recovery_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO mfa_recovery_codes (user_id, code_hash)
         SELECT $1, unnest($2::bytea[])",
    )
    .bind(user_id)
    .bind(code_hashes)
    .execute(&mut *tx)
    .await?;
    Ok(())
}
