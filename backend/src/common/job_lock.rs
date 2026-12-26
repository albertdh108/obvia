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

//! One run of a background job per company at a time, whatever the number
//! of server processes (backlog 20, docs/integrity.md).
//!
//! Every job of the core and of the module crates that goes over the
//! companies (Peppol, follow-up, stock valuation, depreciation, purchase
//! order matching, webhooks, the clean-up of imports and exports) takes
//! the lock of its job in the company's database before it works there;
//! a process that does not get it skips the company this round, the one
//! that holds it does the work. The work itself stays safe to repeat
//! (every job checks again under its own row locks), so the lock is the
//! guard against doing it twice at once, not the only one.
//!
//! The lock is a PostgreSQL session advisory lock (`pg_try_advisory_lock`,
//! never a wait) on a connection of its own that is closed when the lock
//! is dropped, never returned to the pool: a job that panics or is
//! cancelled releases its lock with its connection. An advisory lock is
//! per database, and every company has its own, so the key is the job
//! only.

use sqlx::pool::PoolConnection;
use sqlx::{PgPool, Postgres};
use std::future::Future;

/// The lock key of a job: `obvia.job.<name>`, hashed by PostgreSQL.
fn key(job: &str) -> String {
    format!("obvia.job.{job}")
}

/// A held job lock; released by [`JobLock::release`] or when dropped.
pub struct JobLock {
    conn: PoolConnection<Postgres>,
    job: &'static str,
}

impl JobLock {
    /// Takes the lock of `job` in the company of `pool` if nobody holds
    /// it; `None` when another process (or task) runs the job there now.
    pub async fn try_acquire(pool: &PgPool, job: &'static str) -> sqlx::Result<Option<Self>> {
        let mut conn = pool.acquire().await?;
        conn.close_on_drop();
        let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtext($1))")
            .bind(key(job))
            .fetch_one(&mut *conn)
            .await?;
        Ok(got.then_some(Self { conn, job }))
    }

    /// Releases the lock now; the connection is closed in any case.
    pub async fn release(mut self) {
        let _ = sqlx::query("SELECT pg_advisory_unlock(hashtext($1))")
            .bind(key(self.job))
            .execute(&mut *self.conn)
            .await;
    }
}

/// Runs `work` under the lock of `job` in the company of `pool`. `None`
/// when the lock is held elsewhere (the work did not run) or could not be
/// taken (logged); the work's own outcome otherwise.
pub async fn run_locked<F, T>(pool: &PgPool, job: &'static str, work: F) -> Option<T>
where
    F: Future<Output = T>,
{
    let lock = match JobLock::try_acquire(pool, job).await {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            tracing::debug!(job, "job runs in another process: skipped");
            return None;
        }
        Err(e) => {
            tracing::warn!(job, "job lock not taken: {e}");
            return None;
        }
    };
    let outcome = work.await;
    lock.release().await;
    Some(outcome)
}

#[cfg(test)]
mod db_tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn pool() -> PgPool {
        let url = std::env::var("OBVIA_TEST_DATABASE_URL").expect("OBVIA_TEST_DATABASE_URL");
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(8)
            .connect(&url)
            .await
            .unwrap()
    }

    /// Two runners on one database (two pools, as two processes): while
    /// one holds the job, the other skips it; another job is free; after
    /// the release, and after a holder is dropped without releasing (a
    /// panic), the job can be taken again.
    #[tokio::test]
    #[ignore]
    async fn one_runner_per_job_and_company() {
        let (a, b) = (pool().await, pool().await);
        let held = JobLock::try_acquire(&a, "test").await.unwrap().unwrap();
        assert!(JobLock::try_acquire(&b, "test").await.unwrap().is_none());
        assert!(run_locked(&b, "test", async { 1 }).await.is_none());
        let other = JobLock::try_acquire(&b, "other").await.unwrap().unwrap();
        held.release().await;
        assert_eq!(run_locked(&b, "test", async { 2 }).await, Some(2));
        other.release().await;

        let dropped = JobLock::try_acquire(&a, "test").await.unwrap().unwrap();
        drop(dropped);
        // The closed connection's lock is gone once the server sees it.
        let mut taken = None;
        for _ in 0..50 {
            taken = JobLock::try_acquire(&b, "test").await.unwrap();
            if taken.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        taken
            .expect("lock of a dropped holder released")
            .release()
            .await;
    }

    /// Many runners at once: the work runs once per round, never twice
    /// at the same time.
    #[tokio::test]
    #[ignore]
    async fn concurrent_runners_never_overlap() {
        let pools = [pool().await, pool().await];
        let running = Arc::new(AtomicUsize::new(0));
        let overlaps = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for i in 0..16 {
            let pool = pools[i % 2].clone();
            let (running, overlaps) = (running.clone(), overlaps.clone());
            tasks.push(tokio::spawn(async move {
                run_locked(&pool, "overlap", async {
                    if running.fetch_add(1, Ordering::SeqCst) > 0 {
                        overlaps.fetch_add(1, Ordering::SeqCst);
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    running.fetch_sub(1, Ordering::SeqCst);
                })
                .await
                .is_some()
            }));
        }
        let mut ran = 0;
        for t in tasks {
            ran += usize::from(t.await.unwrap());
        }
        assert!(ran >= 1);
        assert_eq!(overlaps.load(Ordering::SeqCst), 0);
    }
}
