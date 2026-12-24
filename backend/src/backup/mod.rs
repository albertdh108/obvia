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

//! Backup, restore and verify of a whole instance (docs/backup.md).
//!
//! A backup is one directory: `main.dump` (the main database),
//! `tenants/<id>.dump` (one per company database), both in the custom
//! format of `pg_dump`, `manifest.json` and `manifest.sha256`. Every dump
//! is taken in an exported snapshot, and the row count and checksum of
//! every table and the migration versions are read in that same snapshot:
//! they describe exactly what the dump holds, also while the server keeps
//! working. Sequences are not transactional: their values are read just
//! before the dump starts, so they are a lower bound of what the dump
//! holds. Restore and verify restore the dumps and compare the result with
//! the manifest.
//!
//! The databases are dumped one after the other (main first, then the
//! companies in the order of the main database); PostgreSQL has no
//! snapshot across databases. What a company does between the dump of the
//! main database and its own dump is in its dump; see docs/backup.md.
//!
//! `pg_dump` and `pg_restore` of at least the server's major version are
//! needed, from `PATH` or from `OBVIA_PG_BIN_DIR`. Passwords reach them in
//! the environment, never on the command line, and are never printed.

use crate::common::config::BasicDatabaseConfig;
use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::str::FromStr;
use uuid::Uuid;

#[cfg(test)]
mod db_tests;

/// The version of the backup layout and of `manifest.json`.
pub const FORMAT: u32 = 1;
/// The manifest in the backup directory.
pub const MANIFEST: &str = "manifest.json";
/// The sha256 of the manifest (`sha256sum` format), next to it.
pub const MANIFEST_SHA256: &str = "manifest.sha256";
/// The dump of the main database in the backup directory.
pub const MAIN_DUMP: &str = "main.dump";
/// Databases a restore never creates or replaces.
const RESERVED_DATABASES: [&str; 3] = ["postgres", "template0", "template1"];

/// What a backup holds, written last (`manifest.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    /// The Obvia version and commit of the binary that made the backup.
    pub obvia_version: String,
    pub git_commit: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    /// `server_version` of the PostgreSQL server of the main database.
    pub server_version: String,
    /// `pg_dump --version`.
    pub pg_dump_version: String,
    pub main: DatabaseEntry,
    pub tenants: Vec<TenantEntry>,
    /// Companies in the main database whose database is not in the backup.
    pub skipped: Vec<SkippedTenant>,
    /// Every file of the backup except the manifest and its checksum.
    pub files: Vec<FileEntry>,
}

/// One dumped database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatabaseEntry {
    /// Its name on the server it was dumped from.
    pub database: String,
    /// The dump, relative to the backup directory.
    pub file: String,
    /// Its content at the moment of the dump.
    pub state: DbState,
}

/// One company database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TenantEntry {
    pub id: Uuid,
    pub name: String,
    /// The login role that owns the database (`tenants.db_user`); its
    /// password is in the main database (`tenants.db_password`).
    pub role: String,
    pub database: DatabaseEntry,
}

/// A company of the main database that is not in the backup, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkippedTenant {
    pub id: Uuid,
    pub name: String,
    pub reason: String,
}

/// A file of the backup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// The content of a database.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DbState {
    /// The applied sqlx migrations (`_sqlx_migrations`), in order.
    pub migrations: Vec<i64>,
    /// Every table (`schema.table`): rows and checksum, in the snapshot.
    pub tables: BTreeMap<String, TableState>,
    /// Every sequence (`schema.sequence`): its last value, read before the
    /// dump; the dump holds this value or a higher one.
    pub sequences: BTreeMap<String, Option<i64>>,
    /// Sequences whose last value is below the largest value of the column
    /// that owns them (the next value would collide).
    #[serde(default)]
    pub sequences_behind: BTreeSet<String>,
}

/// Rows and checksum of one table. The checksum is the md5 over the
/// md5 hashes of the rows in their text form (fixed session settings),
/// sorted byte-wise and grouped by their first three hex digits, so it does
/// not depend on the physical order and stays far below the size limits of
/// a text value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TableState {
    pub rows: i64,
    pub checksum: String,
}

/// A backup just made.
#[derive(Debug)]
pub struct BackupOutcome {
    pub dir: PathBuf,
    pub manifest: Manifest,
    /// The sha256 of `manifest.json`; kept apart from the backup, it
    /// proves the manifest unchanged (`--manifest-sha256`).
    pub manifest_sha256: String,
    /// Unfinished backup directories of earlier runs that were removed.
    pub removed_partials: Vec<PathBuf>,
}

/// How a restore may treat the target server.
#[derive(Debug, Clone)]
pub struct RestoreOptions {
    /// Replace databases that exist already (after everything is restored
    /// and checked under temporary names). Without it the restore refuses
    /// and changes nothing.
    pub overwrite: bool,
    /// With `overwrite`: disconnect other sessions of the databases that
    /// are replaced. Without it the restore refuses while there are any.
    pub force: bool,
    /// Set `db_host`/`db_port` of the restored managed companies to the
    /// host and port of the target main database.
    pub repoint_tenants: bool,
    /// The database to connect to for `CREATE DATABASE` (`postgres`).
    pub maintenance_db: String,
    /// The temporary names: `<prefix>_0`, ... and `<prefix>_old_0`, ...
    pub scratch_prefix: String,
    /// The sha256 of `manifest.json` kept apart from the backup.
    pub manifest_sha256: Option<String>,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            overwrite: false,
            force: false,
            repoint_tenants: false,
            maintenance_db: "postgres".to_string(),
            scratch_prefix: format!("obvia_restore_{}", std::process::id()),
            manifest_sha256: None,
        }
    }
}

/// What a restore did.
#[derive(Debug, Default)]
pub struct RestoreOutcome {
    /// The databases restored, main first.
    pub databases: Vec<String>,
    /// Databases that existed and were replaced (`overwrite`).
    pub replaced: Vec<String>,
    pub roles_created: Vec<String>,
    /// Roles that existed: their password is set to the one in the backup.
    pub roles_updated: Vec<String>,
    /// Sessions disconnected (`force`).
    pub disconnected: i64,
    /// Companies whose `db_host`/`db_port` was changed (`repoint_tenants`).
    pub repointed: u64,
    /// Companies whose stored host/port differ from the target (without
    /// `repoint_tenants`): the server connects to what is stored.
    pub elsewhere: Vec<String>,
}

/// How verify works.
#[derive(Debug, Clone)]
pub struct VerifyOptions {
    /// Only check the files against the manifest (size and sha256),
    /// without restoring.
    pub files_only: bool,
    /// The names of the scratch databases: `<prefix>_0`, `<prefix>_1`, ...;
    /// they must not exist and are dropped afterwards.
    pub scratch_prefix: String,
    pub maintenance_db: String,
    /// The sha256 of `manifest.json` kept apart from the backup.
    pub manifest_sha256: Option<String>,
}

/// What verify found: no problems is a good backup.
#[derive(Debug, Default)]
pub struct VerifyOutcome {
    pub files_checked: usize,
    pub databases_checked: usize,
    pub problems: Vec<String>,
}

impl VerifyOutcome {
    pub fn is_good(&self) -> bool {
        self.problems.is_empty()
    }
}

/// A connection target. The password never appears in `Debug`.
#[derive(Clone)]
struct Pg {
    host: String,
    port: u16,
    user: String,
    password: String,
    database: String,
    ssl_mode: Option<String>,
}

impl fmt::Debug for Pg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}@{}:{}/{}",
            self.user, self.host, self.port, self.database
        )
    }
}

impl Pg {
    fn from_config(config: &BasicDatabaseConfig) -> Self {
        Self {
            host: config.host.clone(),
            port: config.port,
            user: config.username.clone(),
            password: config.password.clone(),
            database: config.database.clone(),
            ssl_mode: config.ssl_mode.clone(),
        }
    }

    fn database(&self, database: &str) -> Self {
        Self {
            database: database.to_string(),
            ..self.clone()
        }
    }

    async fn connect(&self) -> Result<PgConnection> {
        let mut options = PgConnectOptions::new()
            .host(&self.host)
            .port(self.port)
            .username(&self.user)
            .password(&self.password)
            .database(&self.database)
            .application_name("obvia_backup");
        if let Some(mode) = &self.ssl_mode {
            options = options.ssl_mode(
                PgSslMode::from_str(mode).map_err(|_| anyhow!("invalid ssl_mode {mode:?}"))?,
            );
        }
        let mut conn = PgConnection::connect_with(&options)
            .await
            .with_context(|| format!("connecting to {self:?}"))?;
        sqlx::raw_sql(SESSION).execute(&mut conn).await?;
        Ok(conn)
    }

    /// A PostgreSQL client tool for this target: connection in the
    /// environment, password included, never on the command line; no
    /// timeouts of the role or the server apply.
    fn command(&self, tool: &Path) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(tool);
        command
            .env("PGHOST", &self.host)
            .env("PGPORT", self.port.to_string())
            .env("PGUSER", &self.user)
            .env("PGPASSWORD", &self.password)
            .env("PGDATABASE", &self.database)
            .env("PGAPPNAME", "obvia_backup")
            .env(
                "PGOPTIONS",
                "-c statement_timeout=0 -c lock_timeout=0 -c idle_in_transaction_session_timeout=0",
            )
            .env_remove("PGSERVICE")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        match &self.ssl_mode {
            Some(mode) => command.env("PGSSLMODE", mode),
            None => command.env_remove("PGSSLMODE"),
        };
        command
    }
}

/// `pg_dump` and `pg_restore`: from `OBVIA_PG_BIN_DIR`, else from `PATH`.
struct Tools {
    dump: PathBuf,
    restore: PathBuf,
}

impl Tools {
    fn find() -> Self {
        let dir = std::env::var_os("OBVIA_PG_BIN_DIR").map(PathBuf::from);
        let path = |name: &str| match &dir {
            Some(dir) => dir.join(name),
            None => PathBuf::from(name),
        };
        Self {
            dump: path("pg_dump"),
            restore: path("pg_restore"),
        }
    }

    /// The `--version` line and the major version of a tool.
    async fn version(tool: &Path) -> Result<(String, u32)> {
        let out = tokio::process::Command::new(tool)
            .arg("--version")
            .output()
            .await
            .with_context(|| {
                format!(
                    "{} not found: install the PostgreSQL client tools or set OBVIA_PG_BIN_DIR",
                    tool.display()
                )
            })?;
        let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok((line.clone(), major_of(&line)?))
    }

    /// Refuses a tool older than the server: it cannot read its catalogue.
    async fn check(tool: &Path, server_major: u32) -> Result<String> {
        let (line, major) = Self::version(tool).await?;
        if major < server_major {
            bail!(
                "{line} is older than the PostgreSQL {server_major} server; install the client \
                 tools of version {server_major} or newer, or point OBVIA_PG_BIN_DIR at them"
            );
        }
        Ok(line)
    }

    /// Whether `pg_restore` can read a dump (its table of contents).
    async fn list(&self, dump: &Path) -> Result<()> {
        let mut command = tokio::process::Command::new(&self.restore);
        command
            .arg("--list")
            .arg(dump)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        run(command, &format!("pg_restore --list {}", dump.display())).await
    }
}

/// The major version in `pg_dump (PostgreSQL) 18.7 (...)`.
fn major_of(version_line: &str) -> Result<u32> {
    version_line
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .and_then(|word| {
            word.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .ok()
        })
        .ok_or_else(|| anyhow!("no version in {version_line:?}"))
}

async fn run(mut command: tokio::process::Command, what: &str) -> Result<()> {
    let out = command
        .output()
        .await
        .with_context(|| format!("starting {what}"))?;
    if !out.status.success() {
        bail!(
            "{what} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Every session of these commands: fixed settings for the text form of
/// the rows (checksums), and no timeouts (a long dump keeps its snapshot
/// transaction open).
const SESSION: &str = "SET TimeZone = 'UTC'; SET DateStyle = 'ISO, YMD'; \
    SET IntervalStyle = 'postgres'; SET extra_float_digits = 1; SET bytea_output = 'hex'; \
    SET statement_timeout = 0; SET lock_timeout = 0; SET idle_in_transaction_session_timeout = 0";

async fn server_major(conn: &mut PgConnection) -> Result<u32> {
    let number: String = sqlx::query_scalar("SHOW server_version_num")
        .fetch_one(&mut *conn)
        .await?;
    Ok(number.parse::<u32>()? / 10000)
}

/// Every sequence and its last value.
async fn read_sequences(conn: &mut PgConnection) -> Result<BTreeMap<String, Option<i64>>> {
    let sequences: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT schemaname || '.' || sequencename, last_value FROM pg_sequences
         WHERE schemaname <> 'information_schema' AND schemaname NOT LIKE 'pg\\_%'
         ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(sequences.into_iter().collect())
}

/// The migrations, tables and sequences behind their column, in the
/// current transaction (snapshot); `sequences` as given.
async fn read_state(
    conn: &mut PgConnection,
    sequences: BTreeMap<String, Option<i64>>,
) -> Result<DbState> {
    let has_migrations: bool =
        sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NOT NULL")
            .fetch_one(&mut *conn)
            .await?;
    let migrations = if has_migrations {
        sqlx::query_scalar("SELECT version FROM public._sqlx_migrations WHERE success ORDER BY 1")
            .fetch_all(&mut *conn)
            .await?
    } else {
        Vec::new()
    };
    // Every ordinary table outside the system schemas; the names come
    // quoted from the server.
    let tables: Vec<(String, String)> = sqlx::query_as(
        "SELECT n.nspname || '.' || c.relname, format('%I.%I', n.nspname, c.relname)
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE c.relkind = 'r' AND n.nspname <> 'information_schema'
           AND n.nspname NOT LIKE 'pg\\_%'
         ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut state = DbState {
        migrations,
        sequences,
        ..DbState::default()
    };
    for (name, quoted) in tables {
        // Row hashes grouped by their first three hex digits (4096 groups
        // at most), each group hashed in byte order, then the groups in
        // order: deterministic, and no text value grows with the table.
        let (rows, checksum): (i64, String) = sqlx::query_as(AssertSqlSafe(format!(
            r#"SELECT coalesce(sum(n), 0)::bigint,
                      md5(coalesce(string_agg(g || c, '' ORDER BY g COLLATE "C"), ''))
               FROM (SELECT left(h, 3) AS g, count(*) AS n,
                            md5(string_agg(h, '' ORDER BY h COLLATE "C")) AS c
                     FROM (SELECT md5((obvia_row.*)::text) AS h FROM {quoted} obvia_row) r
                     GROUP BY 1) s"#
        )))
        .fetch_one(&mut *conn)
        .await
        .with_context(|| format!("reading {name}"))?;
        state.tables.insert(name, TableState { rows, checksum });
    }
    // Sequences owned by a column (serial, identity), counting up.
    let owned: Vec<(String, String, String, Option<i64>)> = sqlx::query_as(
        "SELECT ps.schemaname || '.' || ps.sequencename, format('%I.%I', tn.nspname, t.relname),
                quote_ident(a.attname), ps.last_value
         FROM pg_depend d
         JOIN pg_class s ON s.oid = d.objid AND s.relkind = 'S'
         JOIN pg_namespace sn ON sn.oid = s.relnamespace
         JOIN pg_sequences ps ON ps.schemaname = sn.nspname AND ps.sequencename = s.relname
         JOIN pg_class t ON t.oid = d.refobjid
         JOIN pg_namespace tn ON tn.oid = t.relnamespace
         JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = d.refobjsubid
         WHERE d.classid = 'pg_class'::regclass AND d.refclassid = 'pg_class'::regclass
           AND d.deptype IN ('a', 'i') AND d.refobjsubid > 0 AND ps.increment_by > 0
           AND sn.nspname <> 'information_schema' AND sn.nspname NOT LIKE 'pg\\_%'
         ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    for (sequence, table, column, last) in owned {
        let max: Option<i64> = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT max({column})::bigint FROM {table}"
        )))
        .fetch_one(&mut *conn)
        .await
        .with_context(|| format!("reading {table}"))?;
        if max.is_some_and(|max| last.unwrap_or(0) < max) {
            state.sequences_behind.insert(sequence);
        }
    }
    Ok(state)
}

/// The content of a restored database (no concurrent changes).
async fn db_state(conn: &mut PgConnection) -> Result<DbState> {
    let sequences = read_sequences(conn).await?;
    read_state(conn, sequences).await
}

/// What differs between the manifest (`expected`) and a restored database.
/// Tables must be equal; a sequence may be ahead of the manifest (it moved
/// while the dump started), never behind it or behind its column.
pub fn differences(what: &str, expected: &DbState, actual: &DbState) -> Vec<String> {
    let mut problems = Vec::new();
    if expected.migrations != actual.migrations {
        problems.push(format!(
            "{what}: migrations differ (backup {}, restored {})",
            expected.migrations.len(),
            actual.migrations.len()
        ));
    }
    let names: BTreeSet<&String> = expected.tables.keys().chain(actual.tables.keys()).collect();
    for name in names {
        match (expected.tables.get(name), actual.tables.get(name)) {
            (Some(e), Some(a)) if e == a => {}
            (Some(e), Some(a)) if e.rows != a.rows => problems.push(format!(
                "{what}: {name} has {} rows, the backup {}",
                a.rows, e.rows
            )),
            (Some(_), Some(_)) => problems.push(format!("{what}: {name}: other content")),
            (Some(_), None) => problems.push(format!("{what}: table {name} is missing")),
            (None, _) => problems.push(format!("{what}: table {name} is not in the backup")),
        }
    }
    let names: BTreeSet<&String> = expected
        .sequences
        .keys()
        .chain(actual.sequences.keys())
        .collect();
    for name in names {
        match (expected.sequences.get(name), actual.sequences.get(name)) {
            (Some(_), None) => problems.push(format!("{what}: sequence {name} is missing")),
            (None, Some(_)) => {
                problems.push(format!("{what}: sequence {name} is not in the backup"))
            }
            (Some(Some(e)), Some(a)) if a.is_none_or(|a| a < *e) => problems.push(format!(
                "{what}: sequence {name} is at {}, the backup at least {e}",
                a.map_or("unused".to_string(), |a| a.to_string())
            )),
            _ => {}
        }
    }
    for name in actual
        .sequences_behind
        .difference(&expected.sequences_behind)
    {
        problems.push(format!(
            "{what}: sequence {name} is behind the largest value of its column"
        ));
    }
    problems
}

/// Dumps the database `conn` is connected to into `file`: the sequences
/// first, then (after `between`, a test hook run on another connection)
/// pg_dump in the exported snapshot, then the tables in that snapshot.
/// Returns with the snapshot transaction still open, so the caller can read
/// more in it; it ends with the connection.
async fn dump_in_snapshot(
    conn: &mut PgConnection,
    target: &Pg,
    tools: &Tools,
    file: &Path,
    between: Option<&'static str>,
) -> Result<DbState> {
    sqlx::raw_sql("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *conn)
        .await?;
    let snapshot: String = sqlx::query_scalar("SELECT pg_export_snapshot()")
        .fetch_one(&mut *conn)
        .await?;
    let sequences = read_sequences(conn).await?;
    if let Some(sql) = between {
        let mut other = target.connect().await?;
        sqlx::raw_sql(sql).execute(&mut other).await?;
        other.close().await?;
    }
    let mut command = target.command(&tools.dump);
    command
        .arg("--format=custom")
        .arg("--no-password")
        .arg(format!("--snapshot={snapshot}"))
        .arg("--file")
        .arg(file);
    run(command, &format!("pg_dump of {}", target.database)).await?;
    private_file(file)?;
    read_state(conn, sequences).await
}

#[cfg(unix)]
fn private_file(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(std::fs::set_permissions(
        path,
        std::fs::Permissions::from_mode(if path.is_dir() { 0o700 } else { 0o600 }),
    )?)
}

#[cfg(not(unix))]
fn private_file(_path: &Path) -> Result<()> {
    Ok(())
}

/// Makes a rename or a new file in `dir` durable.
fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(path: &Path) -> Result<(u64, String)> {
    let mut file =
        std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buffer[..n]);
    }
    Ok((size, hex(&hasher.finalize())))
}

/// A company row of the main database, as the backup needs it.
#[derive(sqlx::FromRow)]
struct TenantRow {
    id: Uuid,
    name: String,
    is_self_hosted: bool,
    db_host: String,
    db_port: i32,
    db_name: String,
    db_user: String,
    db_password: String,
    db_ssl_mode: String,
    deleted: bool,
}

/// Removes unfinished backup directories (`.obvia-backup-*.partial`) of
/// this user under `parent` that are older than a day: a backup that was
/// killed. A younger one may belong to a backup that is still running.
fn remove_stale_partials(parent: &Path) -> Vec<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let Ok(me) = std::fs::metadata("/proc/self").map(|m| m.uid()) else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(parent) else {
            return Vec::new();
        };
        let day = std::time::Duration::from_secs(24 * 3600);
        entries
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with(".obvia-backup-") && name.ends_with(".partial")
            })
            .filter(|e| {
                e.metadata().is_ok_and(|m| {
                    m.is_dir()
                        && m.uid() == me
                        && m.modified()
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|age| age > day)
                })
            })
            .map(|e| e.path())
            .filter(|path| std::fs::remove_dir_all(path).is_ok())
            .collect()
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
        Vec::new()
    }
}

/// Backs up the whole instance into a new directory
/// `obvia-backup-<UTC time>` under `parent`: the main database (from
/// `main`), then every company database that is not deleted and not
/// self-hosted, with the credentials stored in the main database. The
/// directory appears only when everything succeeded.
pub async fn backup(main: &BasicDatabaseConfig, parent: &Path) -> Result<BackupOutcome> {
    backup_with(main, parent, None).await
}

async fn backup_with(
    main: &BasicDatabaseConfig,
    parent: &Path,
    between: Option<&'static str>,
) -> Result<BackupOutcome> {
    let removed_partials = remove_stale_partials(parent);
    let started_at = Utc::now();
    let name = format!("obvia-backup-{}", started_at.format("%Y%m%dT%H%M%SZ"));
    let dir = parent.join(&name);
    if dir.exists() {
        bail!("{} exists already", dir.display());
    }
    let work = parent.join(format!(".{name}.partial"));
    std::fs::create_dir_all(work.join("tenants"))
        .with_context(|| format!("creating {}", work.display()))?;
    private_file(&work)?;
    private_file(&work.join("tenants"))?;
    match backup_into(main, &work, started_at, between).await {
        Ok((manifest, manifest_sha256)) => {
            std::fs::rename(&work, &dir)?;
            sync_dir(parent)?;
            Ok(BackupOutcome {
                dir,
                manifest,
                manifest_sha256,
                removed_partials,
            })
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&work);
            Err(e)
        }
    }
}

async fn backup_into(
    main_config: &BasicDatabaseConfig,
    work: &Path,
    started_at: DateTime<Utc>,
    between: Option<&'static str>,
) -> Result<(Manifest, String)> {
    let tools = Tools::find();
    let main = Pg::from_config(main_config);
    let mut conn = main.connect().await?;
    let major = server_major(&mut conn).await?;
    let pg_dump_version = Tools::check(&tools.dump, major).await?;
    let server_version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&mut conn)
        .await?;

    let main_state =
        dump_in_snapshot(&mut conn, &main, &tools, &work.join(MAIN_DUMP), between).await?;
    // The companies as the main dump has them.
    let rows: Vec<TenantRow> = sqlx::query_as(
        "SELECT id, name, is_self_hosted, db_host, db_port, db_name, db_user, db_password,
                db_ssl_mode, deleted_at IS NOT NULL AS deleted
         FROM tenants ORDER BY created_at, id",
    )
    .fetch_all(&mut conn)
    .await
    .context("reading the companies")?;
    conn.close().await?;

    let mut tenants = Vec::new();
    let mut skipped = Vec::new();
    for row in rows {
        let reason = if row.deleted {
            Some("deleted (its database was dropped)")
        } else if row.is_self_hosted {
            Some("self-hosted: back it up where it runs")
        } else {
            None
        };
        if let Some(reason) = reason {
            skipped.push(SkippedTenant {
                id: row.id,
                name: row.name,
                reason: reason.to_string(),
            });
            continue;
        }
        let target = Pg {
            host: row.db_host,
            port: u16::try_from(row.db_port)
                .map_err(|_| anyhow!("company {}: invalid db_port", row.id))?,
            user: row.db_user.clone(),
            password: crate::common::secrets::installed()
                .open(row.id, &row.db_password)
                .with_context(|| format!("company {}: its database password", row.id))?,
            database: row.db_name.clone(),
            ssl_mode: Some(row.db_ssl_mode),
        };
        let file = format!("tenants/{}.dump", row.id);
        let context = || format!("company {} ({})", row.id, row.name);
        let mut conn = target.connect().await.with_context(context)?;
        Tools::check(&tools.dump, server_major(&mut conn).await?).await?;
        let state = dump_in_snapshot(&mut conn, &target, &tools, &work.join(&file), between)
            .await
            .with_context(context)?;
        conn.close().await?;
        tenants.push(TenantEntry {
            id: row.id,
            name: row.name,
            role: row.db_user,
            database: DatabaseEntry {
                database: row.db_name,
                file,
                state,
            },
        });
    }

    let mut files = Vec::new();
    for path in std::iter::once(MAIN_DUMP.to_string())
        .chain(tenants.iter().map(|t| t.database.file.clone()))
    {
        let (size, sha256) = sha256_file(&work.join(&path))?;
        files.push(FileEntry { path, size, sha256 });
    }
    let manifest = Manifest {
        format: FORMAT,
        obvia_version: env!("CARGO_PKG_VERSION").to_string(),
        git_commit: env!("OBVIA_GIT_COMMIT").to_string(),
        started_at,
        finished_at: Utc::now(),
        server_version,
        pg_dump_version,
        main: DatabaseEntry {
            database: main.database.clone(),
            file: MAIN_DUMP.to_string(),
            state: main_state,
        },
        tenants,
        skipped,
        files,
    };
    let sha256 = write_manifest(work, &manifest)?;
    Ok((manifest, sha256))
}

/// Writes `manifest.json` and `manifest.sha256`; returns the sha256.
fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<String> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    let sha256 = hex(&Sha256::digest(&bytes));
    for (name, content) in [
        (MANIFEST, bytes),
        (
            MANIFEST_SHA256,
            format!("{sha256}  {MANIFEST}\n").into_bytes(),
        ),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, content)?;
        private_file(&path)?;
        std::fs::File::open(&path)?.sync_all()?;
    }
    Ok(sha256)
}

/// Reads `manifest.json` of a backup directory, after checking it against
/// `manifest.sha256` and, when given, against the sha256 kept apart.
pub fn read_manifest(dir: &Path, expected_sha256: Option<&str>) -> Result<Manifest> {
    let path = dir.join(MANIFEST);
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let sha256 = hex(&Sha256::digest(&bytes));
    let recorded = std::fs::read_to_string(dir.join(MANIFEST_SHA256))
        .with_context(|| format!("reading {MANIFEST_SHA256}"))?;
    if recorded.split_whitespace().next() != Some(sha256.as_str()) {
        bail!("{MANIFEST} does not match {MANIFEST_SHA256}: the backup is damaged");
    }
    if let Some(expected) = expected_sha256
        && !expected.trim().eq_ignore_ascii_case(&sha256)
    {
        bail!("{MANIFEST} does not match the sha256 kept apart from the backup");
    }
    let manifest: Manifest =
        serde_json::from_slice(&bytes).with_context(|| format!("reading {}", path.display()))?;
    if manifest.format != FORMAT {
        bail!(
            "backup format {} is not supported (this version reads {FORMAT})",
            manifest.format
        );
    }
    Ok(manifest)
}

/// The files against the manifest: present, size and sha256; every dump
/// listed. Returns the problems.
pub fn check_files(dir: &Path, manifest: &Manifest) -> Vec<String> {
    let mut problems = Vec::new();
    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    for entry in std::iter::once(&manifest.main).chain(manifest.tenants.iter().map(|t| &t.database))
    {
        if !listed.contains(entry.file.as_str()) {
            problems.push(format!("{}: not in the file list", entry.file));
        }
    }
    for file in &manifest.files {
        let relative = Path::new(&file.path);
        if relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            problems.push(format!("{}: not a path inside the backup", file.path));
            continue;
        }
        match sha256_file(&dir.join(relative)) {
            Ok((size, _)) if size != file.size => problems.push(format!(
                "{}: {size} bytes, the manifest says {}",
                file.path, file.size
            )),
            Ok((_, sha256)) if sha256 != file.sha256 => {
                problems.push(format!("{}: sha256 differs from the manifest", file.path))
            }
            Ok(_) => {}
            Err(e) => problems.push(format!("{}: {e:#}", file.path)),
        }
    }
    problems
}

/// Refuses a backup with migrations this binary does not have: the server
/// of this version would refuse to start on it.
fn check_migrations_known(manifest: &Manifest) -> Result<()> {
    let known = |migrator: sqlx::migrate::Migrator| -> BTreeSet<i64> {
        migrator.iter().map(|m| m.version).collect()
    };
    let main = known(sqlx::migrate!("./migrations/main"));
    let tenant = known(sqlx::migrate!("./migrations/tenant"));
    let mut unknown: Vec<String> = Vec::new();
    for v in &manifest.main.state.migrations {
        if !main.contains(v) {
            unknown.push(format!("main {v}"));
        }
    }
    for t in &manifest.tenants {
        for v in &t.database.state.migrations {
            if !tenant.contains(v) {
                unknown.push(format!("company {} {v}", t.id));
            }
        }
    }
    if !unknown.is_empty() {
        bail!(
            "the backup has migrations this Obvia version does not know ({}); restore it with \
             Obvia {} or newer",
            unknown.join(", "),
            manifest.obvia_version
        );
    }
    Ok(())
}

/// The name of a company's role and database, as the server makes them:
/// `tenant_` and the 32 hex digits of its id. The restore test uses its
/// own scratch names.
fn is_company_name(id: Uuid, name: &str) -> bool {
    name == format!("tenant_{}", id.simple())
        || (cfg!(test) && name.starts_with("obvia_scratch_bk_"))
}

/// The names a restore would create, before anything is touched: company
/// roles and databases as the server names them, none of them reserved,
/// the maintenance database or the main database, no name twice.
fn check_names(manifest: &Manifest, main: &str, maintenance_db: &str) -> Result<()> {
    let reserved = |name: &str| RESERVED_DATABASES.contains(&name) || name == maintenance_db;
    if reserved(main) {
        bail!("the main database cannot be named {main}");
    }
    let mut seen = BTreeSet::from([main.to_string()]);
    for t in &manifest.tenants {
        for (what, name) in [("role", &t.role), ("database", &t.database.database)] {
            if !is_company_name(t.id, name) {
                bail!(
                    "company {}: {what} {name:?} is not the name of a company {what} \
                     (tenant_<id>); nothing was changed",
                    t.id
                );
            }
        }
        let db = &t.database.database;
        if reserved(db) || !seen.insert(db.clone()) {
            bail!(
                "company {}: database {db} cannot be restored; nothing was changed",
                t.id
            );
        }
    }
    Ok(())
}

/// `pg_restore` of a dump into an existing empty database.
async fn pg_restore(tools: &Tools, target: &Pg, dump: &Path, role: Option<&str>) -> Result<()> {
    let mut command = target.command(&tools.restore);
    command.args([
        "--no-password",
        "--no-owner",
        "--no-acl",
        "--single-transaction",
        "--exit-on-error",
        "--dbname",
        &target.database,
    ]);
    if let Some(role) = role {
        command.arg(format!("--role={role}"));
    }
    command.arg(dump);
    run(command, &format!("pg_restore into {}", target.database)).await
}

/// Runs DDL built by the server with `format()`, so names and literals are
/// quoted by PostgreSQL itself.
async fn ddl(conn: &mut PgConnection, template: &'static str, args: &[&str]) -> Result<()> {
    let mut query = sqlx::query_scalar::<_, String>(template);
    for arg in args {
        query = query.bind(*arg);
    }
    let statement = query.fetch_one(&mut *conn).await?;
    sqlx::raw_sql(AssertSqlSafe(statement))
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn create_database(conn: &mut PgConnection, name: &str, owner: Option<&str>) -> Result<()> {
    match owner {
        Some(owner) => {
            ddl(
                conn,
                "SELECT format('CREATE DATABASE %I OWNER %I', $1::text, $2::text)",
                &[name, owner],
            )
            .await
        }
        None => {
            ddl(
                conn,
                "SELECT format('CREATE DATABASE %I', $1::text)",
                &[name],
            )
            .await
        }
    }
}

async fn drop_database(conn: &mut PgConnection, name: &str) -> Result<()> {
    ddl(
        conn,
        "SELECT format('DROP DATABASE IF EXISTS %I WITH (FORCE)', $1::text)",
        &[name],
    )
    .await
}

async fn rename_database(conn: &mut PgConnection, from: &str, to: &str) -> Result<()> {
    ddl(
        conn,
        "SELECT format('ALTER DATABASE %I RENAME TO %I', $1::text, $2::text)",
        &[from, to],
    )
    .await
    .with_context(|| format!("renaming database {from} to {to}"))
}

/// Creates a login role, or sets its password; the password goes as a
/// SCRAM verifier, never in plain text, so it is not in the server's
/// statement log.
async fn set_login(
    conn: &mut PgConnection,
    role: &str,
    password: &str,
    create: bool,
) -> Result<()> {
    let secret = crate::common::scram::verifier(password).ok_or_else(|| {
        anyhow!(
            "role {role}: the password is not printable ASCII; it is not sent in plain text, \
             nothing more was changed"
        )
    })?;
    let template = if create {
        "SELECT format('CREATE ROLE %I WITH LOGIN PASSWORD %L', $1::text, $2::text)"
    } else {
        "SELECT format('ALTER ROLE %I WITH LOGIN PASSWORD %L', $1::text, $2::text)"
    };
    ddl(conn, template, &[role, &secret])
        .await
        .with_context(|| format!("setting the login of role {role}"))
}

async fn existing_databases(admin: &mut PgConnection, names: &[String]) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT datname::text FROM pg_database WHERE datname = ANY($1) ORDER BY 1",
    )
    .bind(names)
    .fetch_all(&mut *admin)
    .await?)
}

/// Sessions of other clients in these databases.
async fn other_sessions(admin: &mut PgConnection, names: &[String]) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity
         WHERE datname = ANY($1) AND pid <> pg_backend_pid()",
    )
    .bind(names)
    .fetch_one(&mut *admin)
    .await?)
}

/// What the restoring user may do.
#[derive(sqlx::FromRow)]
struct Me {
    name: String,
    superuser: bool,
    create_role: bool,
    create_db: bool,
}

/// Restores a backup onto the server of `target`: the main database under
/// the name `target.database`, the companies under their own names, their
/// login roles created (or their password set) from the restored main
/// database.
///
/// Every check runs before anything existing is touched: the manifest and
/// the files, the names, that `pg_restore` reads every dump, the rights of
/// the user, existing databases (refused without `overwrite`) and their
/// sessions (refused without `force`). Then everything is restored under
/// temporary names and compared with the manifest; only then the existing
/// databases are renamed away, the new ones renamed into place, and the old
/// ones dropped. A failure before the swap leaves the server as it was
/// (temporary databases and new roles removed).
pub async fn restore(
    target_config: &BasicDatabaseConfig,
    dir: &Path,
    options: &RestoreOptions,
) -> Result<RestoreOutcome> {
    // Checks on the backup, without the server.
    let manifest = read_manifest(dir, options.manifest_sha256.as_deref())?;
    let problems = check_files(dir, &manifest);
    if !problems.is_empty() {
        bail!(
            "the backup is damaged, nothing was restored:\n  {}",
            problems.join("\n  ")
        );
    }
    check_migrations_known(&manifest)?;
    let target = Pg::from_config(target_config);
    check_names(&manifest, &target.database, &options.maintenance_db)?;
    let tools = Tools::find();
    let mut admin = target.database(&options.maintenance_db).connect().await?;
    Tools::check(&tools.restore, server_major(&mut admin).await?).await?;
    for entry in std::iter::once(&manifest.main).chain(manifest.tenants.iter().map(|t| &t.database))
    {
        tools.list(&dir.join(&entry.file)).await?;
    }

    // Checks on the server.
    let me: Me = sqlx::query_as(
        "SELECT rolname::text AS name, rolsuper AS superuser, rolcreaterole AS create_role,
                rolcreatedb AS create_db
         FROM pg_roles WHERE rolname = current_user",
    )
    .fetch_one(&mut admin)
    .await?;
    if !me.superuser && !(me.create_db && me.create_role) {
        bail!(
            "user {} needs CREATEDB and CREATEROLE to restore; nothing was changed",
            me.name
        );
    }
    let mut existing_roles = BTreeSet::new();
    for t in &manifest.tenants {
        if t.role == me.name {
            bail!("company {}: role {} is the restoring user", t.id, t.role);
        }
        let role: Option<(bool, bool)> = sqlx::query_as(
            "SELECT rolsuper, pg_has_role(current_user, oid, 'MEMBER WITH ADMIN OPTION')
             FROM pg_roles WHERE rolname = $1",
        )
        .bind(&t.role)
        .fetch_optional(&mut admin)
        .await?;
        match role {
            Some((true, _)) => bail!("company {}: role {} is a superuser", t.id, t.role),
            Some((_, admin_option)) if !me.superuser && !admin_option => bail!(
                "company {}: role {} exists and {} may not change it; nothing was changed",
                t.id,
                t.role,
                me.name
            ),
            Some(_) => {
                existing_roles.insert(t.role.clone());
            }
            None => {}
        }
    }
    let mut targets = vec![target.database.clone()];
    targets.extend(manifest.tenants.iter().map(|t| t.database.database.clone()));
    let existing = existing_databases(&mut admin, &targets).await?;
    if !existing.is_empty() {
        if !options.overwrite {
            bail!(
                "these databases exist already: {}; nothing was changed. Restore into an empty \
                 server, or give --overwrite to replace them",
                existing.join(", ")
            );
        }
        let sessions = other_sessions(&mut admin, &existing).await?;
        if sessions > 0 && !options.force {
            bail!(
                "{sessions} session(s) are connected to {}; stop the server first, or give \
                 --force to disconnect them; nothing was changed",
                existing.join(", ")
            );
        }
    }
    let scratch: Vec<String> = (0..targets.len())
        .map(|i| format!("{}_{i}", options.scratch_prefix))
        .collect();
    let old: Vec<String> = (0..targets.len())
        .map(|i| format!("{}_old_{i}", options.scratch_prefix))
        .collect();
    let mut temporary = scratch.clone();
    temporary.extend(old.iter().cloned());
    let taken = existing_databases(&mut admin, &temporary).await?;
    if !taken.is_empty() {
        bail!(
            "temporary databases exist already: {}; nothing was changed",
            taken.join(", ")
        );
    }

    // Restore under the temporary names and compare.
    let mut outcome = RestoreOutcome {
        databases: targets.clone(),
        ..RestoreOutcome::default()
    };
    let staged = stage(
        &mut admin,
        &target,
        &tools,
        dir,
        &manifest,
        &me,
        &existing_roles,
        &scratch,
        &mut outcome,
    )
    .await;
    let credentials = match staged {
        Ok(credentials) => credentials,
        Err(e) => {
            for name in &scratch {
                let _ = drop_database(&mut admin, name).await;
            }
            for role in &outcome.roles_created {
                let _ = ddl(
                    &mut admin,
                    "SELECT format('DROP ROLE %I', $1::text)",
                    &[role],
                )
                .await;
            }
            return Err(e.context("nothing was changed"));
        }
    };

    // The swap.
    if !existing.is_empty() && options.force {
        outcome.disconnected = sqlx::query_scalar(
            "SELECT count(*) FROM (SELECT pg_terminate_backend(pid) FROM pg_stat_activity
             WHERE datname = ANY($1) AND pid <> pg_backend_pid()) t",
        )
        .bind(&existing)
        .fetch_one(&mut admin)
        .await?;
    }
    let mut done: Vec<(String, String)> = Vec::new();
    let mut swapped = Ok(());
    for (i, name) in targets.iter().enumerate() {
        if existing.contains(name) {
            swapped = rename_database(&mut admin, name, &old[i]).await;
            if swapped.is_err() {
                break;
            }
            done.push((name.clone(), old[i].clone()));
        }
        swapped = rename_database(&mut admin, &scratch[i], name).await;
        if swapped.is_err() {
            break;
        }
        done.push((scratch[i].clone(), name.clone()));
    }
    if let Err(e) = swapped {
        for (from, to) in done.iter().rev() {
            let _ = rename_database(&mut admin, to, from).await;
        }
        for name in &scratch {
            let _ = drop_database(&mut admin, name).await;
        }
        return Err(e.context(
            "the databases could not be swapped (a session connected?); the existing ones were \
             renamed back",
        ));
    }
    outcome.replaced = existing.clone();
    for (i, name) in targets.iter().enumerate() {
        if existing.contains(name) {
            drop_database(&mut admin, &old[i]).await?;
        }
    }

    // The logins: roles that existed get the password of the backup; then
    // each company is opened through its own login, as the server does.
    for tenant in &manifest.tenants {
        let (role, password) = &credentials[&tenant.id];
        if existing_roles.contains(role) {
            set_login(&mut admin, role, password, false).await?;
            outcome.roles_updated.push(role.clone());
        }
        let login = Pg {
            user: role.clone(),
            password: password.clone(),
            database: tenant.database.database.clone(),
            ..target.clone()
        };
        login
            .connect()
            .await
            .with_context(|| format!("company {}: its login does not work", tenant.id))?
            .close()
            .await?;
    }

    let mut main = target.connect().await?;
    let ids: Vec<Uuid> = manifest.tenants.iter().map(|t| t.id).collect();
    let port = i32::from(target.port);
    if options.repoint_tenants {
        outcome.repointed = sqlx::query(
            "UPDATE tenants SET db_host = $1, db_port = $2
             WHERE id = ANY($3) AND NOT is_self_hosted AND (db_host <> $1 OR db_port <> $2)",
        )
        .bind(&target.host)
        .bind(port)
        .bind(&ids)
        .execute(&mut main)
        .await?
        .rows_affected();
    } else {
        outcome.elsewhere = sqlx::query_scalar(
            "SELECT id::text || ' (' || db_host || ':' || db_port || ')' FROM tenants
             WHERE id = ANY($3) AND (db_host <> $1 OR db_port <> $2) ORDER BY 1",
        )
        .bind(&target.host)
        .bind(port)
        .bind(&ids)
        .fetch_all(&mut main)
        .await?;
    }
    main.close().await?;
    Ok(outcome)
}

/// Restores every dump under its temporary name (main first, then the
/// companies with their roles) and compares with the manifest. Returns the
/// company credentials of the restored main database.
#[allow(clippy::too_many_arguments)]
async fn stage(
    admin: &mut PgConnection,
    target: &Pg,
    tools: &Tools,
    dir: &Path,
    manifest: &Manifest,
    me: &Me,
    existing_roles: &BTreeSet<String>,
    scratch: &[String],
    outcome: &mut RestoreOutcome,
) -> Result<BTreeMap<Uuid, (String, String)>> {
    create_database(admin, &scratch[0], None).await?;
    let main = target.database(&scratch[0]);
    pg_restore(tools, &main, &dir.join(&manifest.main.file), None).await?;
    let mut conn = main.connect().await?;
    let ids: Vec<Uuid> = manifest.tenants.iter().map(|t| t.id).collect();
    let rows: Vec<(Uuid, String, String, String)> =
        sqlx::query_as::<_, (Uuid, String, String, String)>(
            "SELECT id, db_user, db_name, db_password FROM tenants WHERE id = ANY($1)",
        )
        .bind(&ids)
        .fetch_all(&mut conn)
        .await?;
    // A sealed password opens with the configured keys (docs/security.md).
    let mut credentials: BTreeMap<Uuid, (String, String, String)> = BTreeMap::new();
    for (id, user, name, stored) in rows {
        let password = crate::common::secrets::installed()
            .open(id, &stored)
            .with_context(|| format!("company {id}: its database password"))?;
        credentials.insert(id, (user, name, password));
    }
    let mut problems = differences("main", &manifest.main.state, &db_state(&mut conn).await?);
    conn.close().await?;

    for (i, tenant) in manifest.tenants.iter().enumerate() {
        let (role, name, password) = credentials
            .get(&tenant.id)
            .ok_or_else(|| anyhow!("company {} is not in the restored main database", tenant.id))?;
        if *role != tenant.role || *name != tenant.database.database {
            bail!(
                "company {}: the main database has role {role} and database {name}, the \
                 manifest {} and {}",
                tenant.id,
                tenant.role,
                tenant.database.database
            );
        }
        if !existing_roles.contains(role) {
            set_login(admin, role, password, true).await?;
            outcome.roles_created.push(role.clone());
        }
        // As the server does when it creates a company: the main user may
        // act as the company role.
        if !me.superuser {
            ddl(
                admin,
                "SELECT format('GRANT %I TO %I', $1::text, current_user)",
                &[role],
            )
            .await
            .with_context(|| format!("granting role {role}"))?;
        }
        let name = &scratch[i + 1];
        create_database(admin, name, Some(role)).await?;
        let company = target.database(name);
        pg_restore(
            tools,
            &company,
            &dir.join(&tenant.database.file),
            Some(role),
        )
        .await?;
        let mut conn = company.connect().await?;
        problems.extend(differences(
            &format!("company {}", tenant.id),
            &tenant.database.state,
            &db_state(&mut conn).await?,
        ));
        conn.close().await?;
    }
    if !problems.is_empty() {
        bail!(
            "the restored databases differ from the backup:\n  {}",
            problems.join("\n  ")
        );
    }
    Ok(credentials
        .into_iter()
        .map(|(id, (role, _, password))| (id, (role, password)))
        .collect())
}

/// Compares databases restored earlier (by [`restore`], under the names
/// of the manifest, main under `target.database`) with the manifest, as
/// the user of `target`. Returns the problems.
pub async fn compare_restored(
    target_config: &BasicDatabaseConfig,
    manifest: &Manifest,
) -> Result<Vec<String>> {
    let target = Pg::from_config(target_config);
    let mut conn = target.connect().await?;
    let mut problems = differences("main", &manifest.main.state, &db_state(&mut conn).await?);
    conn.close().await?;
    for tenant in &manifest.tenants {
        let mut conn = target.database(&tenant.database.database).connect().await?;
        problems.extend(differences(
            &format!("company {}", tenant.id),
            &tenant.database.state,
            &db_state(&mut conn).await?,
        ));
        conn.close().await?;
    }
    Ok(problems)
}

/// Proves a backup: the manifest and the files, then (unless `files_only`)
/// every dump restored into a scratch database on the server of `server`,
/// compared with the manifest and dropped again.
pub async fn verify(
    server_config: &BasicDatabaseConfig,
    dir: &Path,
    options: &VerifyOptions,
) -> Result<VerifyOutcome> {
    let manifest = read_manifest(dir, options.manifest_sha256.as_deref())?;
    let mut outcome = VerifyOutcome {
        files_checked: manifest.files.len(),
        problems: check_files(dir, &manifest),
        ..VerifyOutcome::default()
    };
    if options.files_only || !outcome.problems.is_empty() {
        return Ok(outcome);
    }
    let tools = Tools::find();
    let server = Pg::from_config(server_config);
    let mut admin = server.database(&options.maintenance_db).connect().await?;
    Tools::check(&tools.restore, server_major(&mut admin).await?).await?;

    let entries: Vec<(String, &DatabaseEntry)> =
        std::iter::once(("main".to_string(), &manifest.main))
            .chain(
                manifest
                    .tenants
                    .iter()
                    .map(|t| (format!("company {}", t.id), &t.database)),
            )
            .collect();
    let names: Vec<String> = (0..entries.len())
        .map(|i| format!("{}_{i}", options.scratch_prefix))
        .collect();
    let existing = existing_databases(&mut admin, &names).await?;
    if !existing.is_empty() {
        bail!(
            "scratch databases exist already: {}; choose another prefix",
            existing.join(", ")
        );
    }
    for ((what, entry), name) in entries.iter().zip(&names) {
        create_database(&mut admin, name, None).await?;
        let scratch = server.database(name);
        let result = async {
            pg_restore(&tools, &scratch, &dir.join(&entry.file), None).await?;
            let mut conn = scratch.connect().await?;
            let state = db_state(&mut conn).await?;
            conn.close().await?;
            Ok::<_, anyhow::Error>(state)
        }
        .await;
        drop_database(&mut admin, name).await?;
        match result {
            Ok(state) => outcome
                .problems
                .extend(differences(what, &entry.state, &state)),
            Err(e) => outcome.problems.push(format!("{what}: {e:#}")),
        }
        outcome.databases_checked += 1;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_major_version_of_a_tool() {
        assert_eq!(
            major_of("pg_dump (PostgreSQL) 18.7 (Ubuntu 18.7-0ubuntu0.26.04.1)").unwrap(),
            18
        );
        assert_eq!(major_of("pg_restore (PostgreSQL) 16.4").unwrap(), 16);
        assert_eq!(major_of("pg_dump (PostgreSQL) 19devel").unwrap(), 19);
        assert!(major_of("no version").is_err());
    }

    fn state(rows: i64, checksum: &str) -> DbState {
        DbState {
            migrations: vec![1, 2],
            tables: BTreeMap::from([(
                "public.t".to_string(),
                TableState {
                    rows,
                    checksum: checksum.to_string(),
                },
            )]),
            sequences: BTreeMap::from([("public.s".to_string(), Some(3))]),
            sequences_behind: BTreeSet::new(),
        }
    }

    #[test]
    fn differences_name_what_differs() {
        assert!(differences("main", &state(1, "a"), &state(1, "a")).is_empty());
        assert_eq!(
            differences("main", &state(1, "a"), &state(2, "b")),
            ["main: public.t has 2 rows, the backup 1"]
        );
        assert_eq!(
            differences("main", &state(1, "a"), &state(1, "b")),
            ["main: public.t: other content"]
        );
        let mut other = state(1, "a");
        other.migrations.pop();
        other.tables.clear();
        other.sequences.insert("public.s".into(), None);
        other.sequences_behind.insert("public.s".into());
        assert_eq!(
            differences("x", &state(1, "a"), &other),
            [
                "x: migrations differ (backup 2, restored 1)",
                "x: table public.t is missing",
                "x: sequence public.s is at unused, the backup at least 3",
                "x: sequence public.s is behind the largest value of its column",
            ]
        );
    }

    #[test]
    fn a_sequence_may_be_ahead_of_the_manifest() {
        let mut ahead = state(1, "a");
        ahead.sequences.insert("public.s".into(), Some(7));
        assert!(differences("x", &state(1, "a"), &ahead).is_empty());
        let mut behind = state(1, "a");
        behind.sequences.insert("public.s".into(), Some(2));
        assert_eq!(
            differences("x", &state(1, "a"), &behind),
            ["x: sequence public.s is at 2, the backup at least 3"]
        );
        // Behind its column already in the backup: not a restore problem.
        let mut both = state(1, "a");
        both.sequences_behind.insert("public.s".into());
        assert!(differences("x", &both, &both).is_empty());
    }

    #[test]
    fn company_names_are_those_of_the_server() {
        let id = Uuid::from_u128(0xab);
        let good = format!("tenant_{}", id.simple());
        assert!(is_company_name(id, &good));
        for bad in [
            "postgres",
            "template1",
            "tenant_000000000000000000000000000000ac",
            "TENANT_000000000000000000000000000000ab",
            "tenant_000000000000000000000000000000ab ",
        ] {
            assert!(!is_company_name(id, bad), "{bad}");
        }
    }

    fn manifest_with(dir: &Path) -> Manifest {
        std::fs::write(dir.join("main.dump"), b"x").unwrap();
        let (size, sha256) = sha256_file(&dir.join("main.dump")).unwrap();
        Manifest {
            format: FORMAT,
            obvia_version: String::new(),
            git_commit: String::new(),
            started_at: Utc::now(),
            finished_at: Utc::now(),
            server_version: String::new(),
            pg_dump_version: String::new(),
            main: DatabaseEntry {
                database: "m".into(),
                file: MAIN_DUMP.into(),
                state: DbState::default(),
            },
            tenants: Vec::new(),
            skipped: Vec::new(),
            files: vec![FileEntry {
                path: MAIN_DUMP.into(),
                size,
                sha256,
            }],
        }
    }

    #[test]
    fn a_path_outside_the_backup_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut manifest = manifest_with(dir.path());
        assert!(check_files(dir.path(), &manifest).is_empty());
        manifest.files[0].sha256 = "0".repeat(64);
        assert_eq!(
            check_files(dir.path(), &manifest),
            ["main.dump: sha256 differs from the manifest"]
        );
        manifest.files.push(FileEntry {
            path: "../etc/passwd".into(),
            size: 1,
            sha256: String::new(),
        });
        assert!(check_files(dir.path(), &manifest)[1].contains("not a path inside"));
    }

    #[test]
    fn the_manifest_is_checked_against_its_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = manifest_with(dir.path());
        let sha256 = write_manifest(dir.path(), &manifest).unwrap();
        assert_eq!(read_manifest(dir.path(), None).unwrap(), manifest);
        assert_eq!(read_manifest(dir.path(), Some(&sha256)).unwrap(), manifest);
        assert!(read_manifest(dir.path(), Some(&"0".repeat(64))).is_err());
        let path = dir.path().join(MANIFEST);
        let changed = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\"m\"", "\"n\"");
        std::fs::write(&path, changed).unwrap();
        assert!(
            read_manifest(dir.path(), None)
                .unwrap_err()
                .to_string()
                .contains("damaged")
        );
        std::fs::remove_file(dir.path().join(MANIFEST_SHA256)).unwrap();
        assert!(read_manifest(dir.path(), None).is_err());
    }

    #[test]
    fn names_are_checked_before_anything_is_touched() {
        let dir = tempfile::tempdir().unwrap();
        let mut manifest = manifest_with(dir.path());
        let id = Uuid::from_u128(1);
        let name = format!("tenant_{}", id.simple());
        manifest.tenants.push(TenantEntry {
            id,
            name: "A".into(),
            role: name.clone(),
            database: DatabaseEntry {
                database: name.clone(),
                file: "tenants/a.dump".into(),
                state: DbState::default(),
            },
        });
        assert!(check_names(&manifest, "obvia_main", "postgres").is_ok());
        assert!(check_names(&manifest, "postgres", "postgres").is_err());
        assert!(check_names(&manifest, "template1", "maintenance").is_err());
        assert!(check_names(&manifest, &name, "postgres").is_err());
        manifest.tenants[0].role = "postgres".into();
        assert!(check_names(&manifest, "obvia_main", "postgres").is_err());
        manifest.tenants[0].role = name.clone();
        manifest.tenants[0].database.database = "template1".into();
        assert!(check_names(&manifest, "obvia_main", "postgres").is_err());
    }
}
