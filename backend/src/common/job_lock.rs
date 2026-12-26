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
//! never a wait). It is held on one connection per company and process,
//! opened outside the company's pool and reused by every job and run: a
//! job that holds its lock takes no connection of the pool (the pool,
//! three connections by default, stays for the work and the users), and
//! a run opens no new connection. Inside the process a set of held jobs
//! keeps two tasks apart (a session lock would let the same session in
//! twice). A lock that is dropped without [`JobLock::release`] (a panic, a
//! cancelled task) is released by a task spawned on drop; when the lock
//! connection breaks, PostgreSQL releases its locks and the next run
//! opens a new one. An advisory lock is per database, and every company
//! has its own, so the key is the job only.

use sqlx::postgres::{PgConnectOptions, PgConnection};
use sqlx::{Connection, PgPool};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex};

/// The lock key of a job: `obvia.job.<name>`, hashed by PostgreSQL.
fn key(job: &str) -> String {
    format!("obvia.job.{job}")
}

/// The lock connection of one company database in this process.
pub(crate) struct Locker {
    options: PgConnectOptions,
    conn: tokio::sync::Mutex<Option<PgConnection>>,
    held: Mutex<HashSet<&'static str>>,
}

/// One [`Locker`] per company database (host, port, database).
static LOCKERS: LazyLock<Mutex<HashMap<String, Arc<Locker>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn locker_of(pool: &PgPool) -> Arc<Locker> {
    let options = pool.connect_options();
    let name = format!(
        "{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or_default()
    );
    let mut lockers = LOCKERS.lock().unwrap_or_else(|e| e.into_inner());
    lockers
        .entry(name)
        .or_insert_with(|| Arc::new(Locker::new((*options).clone())))
        .clone()
}

impl Locker {
    pub(crate) fn new(options: PgConnectOptions) -> Self {
        Self {
            options,
            conn: tokio::sync::Mutex::new(None),
            held: Mutex::new(HashSet::new()),
        }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, HashSet<&'static str>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs one statement on the lock connection, opening it when needed;
    /// a failed connection is dropped (PostgreSQL then frees its locks).
    async fn on_conn(&self, sql: &'static str, job: &str) -> sqlx::Result<bool> {
        let mut conn = self.conn.lock().await;
        if conn.is_none() {
            *conn = Some(PgConnection::connect_with(&self.options).await?);
        }
        let Some(c) = conn.as_mut() else {
            return Ok(false);
        };
        match sqlx::query_scalar::<_, bool>(sql)
            .bind(key(job))
            .fetch_one(&mut *c)
            .await
        {
            Ok(v) => Ok(v),
            Err(e) => {
                *conn = None;
                Err(e)
            }
        }
    }

    pub(crate) async fn try_lock(
        self: &Arc<Self>,
        job: &'static str,
    ) -> sqlx::Result<Option<JobLock>> {
        if !self.held().insert(job) {
            return Ok(None);
        }
        match self
            .on_conn("SELECT pg_try_advisory_lock(hashtext($1))", job)
            .await
        {
            Ok(true) => Ok(Some(JobLock {
                locker: self.clone(),
                job,
                released: false,
            })),
            other => {
                self.held().remove(job);
                other.map(|_| None)
            }
        }
    }

    async fn unlock(&self, job: &'static str) {
        let _ = self
            .on_conn("SELECT pg_advisory_unlock(hashtext($1))", job)
            .await;
        self.held().remove(job);
    }
}

/// A held job lock; released by [`JobLock::release`] or when dropped.
pub struct JobLock {
    locker: Arc<Locker>,
    job: &'static str,
    released: bool,
}

impl JobLock {
    /// Takes the lock of `job` in the company of `pool` if nobody holds
    /// it; `None` when another process (or task) runs the job there now.
    /// Takes no connection of the pool.
    pub async fn try_acquire(pool: &PgPool, job: &'static str) -> sqlx::Result<Option<Self>> {
        locker_of(pool).try_lock(job).await
    }

    /// Releases the lock now.
    pub async fn release(mut self) {
        self.released = true;
        self.locker.unlock(self.job).await;
    }
}

impl Drop for JobLock {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        let (locker, job) = (self.locker.clone(), self.job);
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move { locker.unlock(job).await });
            }
            // No runtime left (the process ends): drop the connection,
            // which frees the lock on the server.
            Err(_) => {
                if let Ok(mut conn) = locker.conn.try_lock() {
                    *conn = None;
                }
                locker.held().remove(job);
            }
        }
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn url() -> String {
        std::env::var("OBVIA_TEST_DATABASE_URL").expect("OBVIA_TEST_DATABASE_URL")
    }

    async fn pool(size: u32) -> PgPool {
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(size)
            .acquire_timeout(std::time::Duration::from_secs(2))
            .connect(&url())
            .await
            .unwrap()
    }

    /// The lock connection of another process on the same database.
    fn other_process() -> Arc<Locker> {
        Arc::new(Locker::new(url().parse().unwrap()))
    }

    /// Two runners on one database (two processes): while one holds the
    /// job, the other skips it; another job is free; a second task of the
    /// same process skips it too; after the release, and after a holder is
    /// dropped without releasing (a panic), the job can be taken again.
    #[tokio::test]
    #[ignore]
    async fn one_runner_per_job_and_company() {
        let a = pool(3).await;
        let b = other_process();
        let held = JobLock::try_acquire(&a, "test").await.unwrap().unwrap();
        assert!(b.try_lock("test").await.unwrap().is_none());
        assert!(JobLock::try_acquire(&a, "test").await.unwrap().is_none());
        assert!(run_locked(&a, "test", async { 1 }).await.is_none());
        let other = b.try_lock("other").await.unwrap().unwrap();
        held.release().await;
        let again = b.try_lock("test").await.unwrap().unwrap();
        again.release().await;
        other.release().await;
        assert_eq!(run_locked(&a, "test", async { 2 }).await, Some(2));

        let dropped = JobLock::try_acquire(&a, "test").await.unwrap().unwrap();
        drop(dropped);
        let mut taken = None;
        for _ in 0..50 {
            taken = b.try_lock("test").await.unwrap();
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

    /// Many runners of two processes at once: the work never runs twice
    /// at the same time.
    #[tokio::test]
    #[ignore]
    async fn concurrent_runners_never_overlap() {
        let a = pool(3).await;
        let b = other_process();
        let running = Arc::new(AtomicUsize::new(0));
        let overlaps = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for i in 0..16 {
            let (a, b) = (a.clone(), b.clone());
            let (running, overlaps) = (running.clone(), overlaps.clone());
            tasks.push(tokio::spawn(async move {
                let lock = if i % 2 == 0 {
                    JobLock::try_acquire(&a, "overlap").await.unwrap()
                } else {
                    b.try_lock("overlap").await.unwrap()
                };
                let Some(lock) = lock else { return false };
                if running.fetch_add(1, Ordering::SeqCst) > 0 {
                    overlaps.fetch_add(1, Ordering::SeqCst);
                }
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                running.fetch_sub(1, Ordering::SeqCst);
                lock.release().await;
                true
            }));
        }
        let mut ran = 0;
        for t in tasks {
            ran += usize::from(t.await.unwrap());
        }
        assert!(ran >= 1);
        assert_eq!(overlaps.load(Ordering::SeqCst), 0);
    }

    /// Six jobs that hold their locks for a second and a user request, on
    /// a pool of three with a two-second acquire timeout: the locks take
    /// no pool connection, so the request is answered at once, and the
    /// jobs open one lock connection between them.
    #[tokio::test]
    #[ignore]
    async fn held_locks_leave_the_pool_to_the_work() {
        let pool = pool(3).await;
        const JOBS: [&str; 6] = ["j1", "j2", "j3", "j4", "j5", "j6"];
        let jobs = JOBS.map(|job| {
            let pool = pool.clone();
            tokio::spawn(async move {
                run_locked(&pool, job, async {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    // The work uses the pool briefly.
                    sqlx::query("SELECT 1").execute(&pool).await.unwrap();
                })
                .await
                .is_some()
            })
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let started = std::time::Instant::now();
        sqlx::query("SELECT 1").execute(&pool).await.unwrap();
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
        for j in jobs {
            assert!(j.await.unwrap());
        }
        let backends: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND pid <> pg_backend_pid()
               AND query LIKE '%pg_advisory%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(backends, 1, "one lock connection for all jobs");
    }
}
