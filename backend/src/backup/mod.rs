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
//! format of `pg_dump`, and `manifest.json`. Every dump is taken in an
//! exported snapshot, and the row count and checksum of every table, the
//! migration versions and the sequence values are read in that same
//! snapshot: they describe exactly what the dump holds, also while the
//! server keeps working. Restore and verify restore the dumps and compare
//! the result with the manifest.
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
/// The dump of the main database in the backup directory.
pub const MAIN_DUMP: &str = "main.dump";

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
    /// Every file of the backup except the manifest.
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

/// The content of a database, read in the snapshot of its dump.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DbState {
    /// The applied sqlx migrations (`_sqlx_migrations`), in order.
    pub migrations: Vec<i64>,
    /// Every table (`schema.table`): rows and checksum.
    pub tables: BTreeMap<String, TableState>,
    /// Every sequence (`schema.sequence`): its last value.
    pub sequences: BTreeMap<String, Option<i64>>,
}

/// Rows and checksum of one table. The checksum is the md5 of the sorted
/// md5 hashes of the rows in their text form (with fixed session settings),
/// so it does not depend on the physical order of the rows.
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
}

/// How a restore may treat the target server.
#[derive(Debug, Clone)]
pub struct RestoreOptions {
    /// Drop and replace databases that exist already. Without it the
    /// restore refuses and changes nothing.
    pub overwrite: bool,
    /// Set `db_host`/`db_port` of the restored managed companies to the
    /// host and port of the target main database.
    pub repoint_tenants: bool,
    /// The database to connect to for `CREATE DATABASE` (`postgres`).
    pub maintenance_db: String,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            overwrite: false,
            repoint_tenants: false,
            maintenance_db: "postgres".to_string(),
        }
    }
}

/// What a restore did.
#[derive(Debug, Default)]
pub struct RestoreOutcome {
    /// The databases created, main first.
    pub databases: Vec<String>,
    pub roles_created: Vec<String>,
    /// Roles that existed: their password is set to the one in the backup.
    pub roles_updated: Vec<String>,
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
        PgConnection::connect_with(&options)
            .await
            .with_context(|| format!("connecting to {self:?}"))
    }

    /// A PostgreSQL client tool for this target: connection in the
    /// environment, password included, never on the command line.
    fn command(&self, tool: &Path) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(tool);
        command
            .env("PGHOST", &self.host)
            .env("PGPORT", self.port.to_string())
            .env("PGUSER", &self.user)
            .env("PGPASSWORD", &self.password)
            .env("PGDATABASE", &self.database)
            .env("PGAPPNAME", "obvia_backup")
            .env_remove("PGSERVICE")
            .env_remove("PGOPTIONS")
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

/// Fixed settings for the text form of the rows (checksums).
const SESSION: &str = "SET TimeZone = 'UTC'; SET DateStyle = 'ISO, YMD'; \
    SET IntervalStyle = 'postgres'; SET extra_float_digits = 1; SET bytea_output = 'hex'";

async fn server_major(conn: &mut PgConnection) -> Result<u32> {
    let number: String = sqlx::query_scalar("SHOW server_version_num")
        .fetch_one(&mut *conn)
        .await?;
    Ok(number.parse::<u32>()? / 10000)
}

/// The content of the database `conn` is connected to, in its current
/// transaction (snapshot).
async fn db_state(conn: &mut PgConnection) -> Result<DbState> {
    sqlx::raw_sql(SESSION).execute(&mut *conn).await?;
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
        ..DbState::default()
    };
    for (name, quoted) in tables {
        let (rows, checksum): (i64, String) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT count(*), md5(coalesce(string_agg(h, '' ORDER BY h), ''))
             FROM (SELECT md5(t::text) AS h FROM {quoted} t) s"
        )))
        .fetch_one(&mut *conn)
        .await
        .with_context(|| format!("reading {name}"))?;
        state.tables.insert(name, TableState { rows, checksum });
    }
    let sequences: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT schemaname || '.' || sequencename, last_value FROM pg_sequences
         WHERE schemaname <> 'information_schema' AND schemaname NOT LIKE 'pg\\_%'
         ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    state.sequences = sequences.into_iter().collect();
    Ok(state)
}

/// What differs between the manifest (`expected`) and a restored database.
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
        let (e, a) = (expected.sequences.get(name), actual.sequences.get(name));
        if e != a {
            let show = |v: Option<&Option<i64>>| match v {
                None => "missing".to_string(),
                Some(None) => "unused".to_string(),
                Some(Some(n)) => n.to_string(),
            };
            problems.push(format!(
                "{what}: sequence {name} is {}, the backup {}",
                show(a),
                show(e)
            ));
        }
    }
    problems
}

/// Dumps the database `conn` is connected to into `file`, and reads its
/// state in the same snapshot. Returns with the snapshot transaction still
/// open, so the caller can read more in it; it ends with the connection.
async fn dump_in_snapshot(
    conn: &mut PgConnection,
    target: &Pg,
    tools: &Tools,
    file: &Path,
) -> Result<DbState> {
    sqlx::raw_sql(SESSION).execute(&mut *conn).await?;
    sqlx::raw_sql("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *conn)
        .await?;
    let snapshot: String = sqlx::query_scalar("SELECT pg_export_snapshot()")
        .fetch_one(&mut *conn)
        .await?;
    let mut command = target.command(&tools.dump);
    command
        .arg("--format=custom")
        .arg("--no-password")
        .arg(format!("--snapshot={snapshot}"))
        .arg("--file")
        .arg(file);
    run(command, &format!("pg_dump of {}", target.database)).await?;
    private_file(file)?;
    db_state(conn).await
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
    let hex = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((size, hex))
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

/// Backs up the whole instance into a new directory
/// `obvia-backup-<UTC time>` under `parent`: the main database (from
/// `main`), then every company database that is not deleted and not
/// self-hosted, with the credentials stored in the main database. The
/// directory appears only when everything succeeded.
pub async fn backup(main: &BasicDatabaseConfig, parent: &Path) -> Result<BackupOutcome> {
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
    match backup_into(main, &work, started_at).await {
        Ok(manifest) => {
            std::fs::rename(&work, &dir)?;
            Ok(BackupOutcome { dir, manifest })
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
) -> Result<Manifest> {
    let tools = Tools::find();
    let main = Pg::from_config(main_config);
    let mut conn = main.connect().await?;
    let major = server_major(&mut conn).await?;
    let pg_dump_version = Tools::check(&tools.dump, major).await?;
    let server_version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&mut conn)
        .await?;

    let main_state = dump_in_snapshot(&mut conn, &main, &tools, &work.join(MAIN_DUMP)).await?;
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
            password: row.db_password,
            database: row.db_name.clone(),
            ssl_mode: Some(row.db_ssl_mode),
        };
        let file = format!("tenants/{}.dump", row.id);
        let mut conn = target
            .connect()
            .await
            .with_context(|| format!("company {} ({})", row.id, row.name))?;
        Tools::check(&tools.dump, server_major(&mut conn).await?).await?;
        let state = dump_in_snapshot(&mut conn, &target, &tools, &work.join(&file))
            .await
            .with_context(|| format!("company {} ({})", row.id, row.name))?;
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
    let path = work.join(MANIFEST);
    std::fs::write(&path, serde_json::to_vec_pretty(&manifest)?)?;
    private_file(&path)?;
    std::fs::File::open(&path)?.sync_all()?;
    Ok(manifest)
}

/// Reads `manifest.json` of a backup directory.
pub fn read_manifest(dir: &Path) -> Result<Manifest> {
    let path = dir.join(MANIFEST);
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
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

async fn existing_databases(admin: &mut PgConnection, names: &[String]) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT datname::text FROM pg_database WHERE datname = ANY($1) ORDER BY 1",
    )
    .bind(names)
    .fetch_all(&mut *admin)
    .await?)
}

/// Restores a backup onto the server of `target`: the main database under
/// the name `target.database`, the companies under their own names, their
/// login roles created (or their password set) from the restored main
/// database. Checks the files first and the restored content against the
/// manifest after. Refuses when a database exists, unless
/// `options.overwrite`.
pub async fn restore(
    target_config: &BasicDatabaseConfig,
    dir: &Path,
    options: &RestoreOptions,
) -> Result<RestoreOutcome> {
    let manifest = read_manifest(dir)?;
    let problems = check_files(dir, &manifest);
    if !problems.is_empty() {
        bail!(
            "the backup is damaged, nothing was restored:\n  {}",
            problems.join("\n  ")
        );
    }
    check_migrations_known(&manifest)?;

    let tools = Tools::find();
    let target = Pg::from_config(target_config);
    let mut admin = target.database(&options.maintenance_db).connect().await?;
    Tools::check(&tools.restore, server_major(&mut admin).await?).await?;

    let mut names = vec![target.database.clone()];
    names.extend(manifest.tenants.iter().map(|t| t.database.database.clone()));
    if names.iter().collect::<BTreeSet<_>>().len() != names.len() {
        bail!("the main database and a company database would have the same name");
    }
    let existing = existing_databases(&mut admin, &names).await?;
    if !existing.is_empty() {
        if !options.overwrite {
            bail!(
                "these databases exist already: {}; nothing was changed. Restore into an empty \
                 server, or give --overwrite to drop and replace them",
                existing.join(", ")
            );
        }
        for name in &existing {
            ddl(
                &mut admin,
                "SELECT format('DROP DATABASE %I WITH (FORCE)', $1::text)",
                &[name],
            )
            .await?;
        }
    }

    let mut outcome = RestoreOutcome::default();
    // The main database, owned by the user of the target configuration.
    ddl(
        &mut admin,
        "SELECT format('CREATE DATABASE %I', $1::text)",
        &[&target.database],
    )
    .await?;
    outcome.databases.push(target.database.clone());
    pg_restore(&tools, &target, &dir.join(&manifest.main.file), None).await?;

    let mut main = target.connect().await?;
    let ids: Vec<Uuid> = manifest.tenants.iter().map(|t| t.id).collect();
    let credentials: BTreeMap<Uuid, (String, String)> =
        sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT id, db_user, db_password FROM tenants WHERE id = ANY($1)",
        )
        .bind(&ids)
        .fetch_all(&mut main)
        .await?
        .into_iter()
        .map(|(id, user, password)| (id, (user, password)))
        .collect();
    let superuser: bool =
        sqlx::query_scalar("SELECT rolsuper FROM pg_roles WHERE rolname = current_user")
            .fetch_one(&mut admin)
            .await?;

    for tenant in &manifest.tenants {
        let (role, password) = credentials
            .get(&tenant.id)
            .ok_or_else(|| anyhow!("company {} is not in the restored main database", tenant.id))?;
        if *role != tenant.role {
            bail!(
                "company {}: role {role} in the main database, {} in the manifest",
                tenant.id,
                tenant.role
            );
        }
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(role)
                .fetch_one(&mut admin)
                .await?;
        if exists {
            ddl(
                &mut admin,
                "SELECT format('ALTER ROLE %I WITH LOGIN PASSWORD %L', $1::text, $2::text)",
                &[role, password],
            )
            .await
            .with_context(|| format!("setting the password of role {role}"))?;
            outcome.roles_updated.push(role.clone());
        } else {
            ddl(
                &mut admin,
                "SELECT format('CREATE ROLE %I WITH LOGIN PASSWORD %L', $1::text, $2::text)",
                &[role, password],
            )
            .await
            .with_context(|| format!("creating role {role}"))?;
            outcome.roles_created.push(role.clone());
        }
        // As the server does when it creates a company: the main user may
        // act as the company role.
        if !superuser {
            ddl(
                &mut admin,
                "SELECT format('GRANT %I TO %I', $1::text, current_user)",
                &[role],
            )
            .await
            .with_context(|| format!("granting role {role}"))?;
        }
        let database = &tenant.database.database;
        ddl(
            &mut admin,
            "SELECT format('CREATE DATABASE %I OWNER %I', $1::text, $2::text)",
            &[database, role],
        )
        .await?;
        outcome.databases.push(database.clone());
        pg_restore(
            &tools,
            &target.database(database),
            &dir.join(&tenant.database.file),
            Some(role),
        )
        .await?;
    }

    // The restored content against the manifest; the companies through
    // their own login, as the server connects.
    let mut problems = differences("main", &manifest.main.state, &db_state(&mut main).await?);
    for tenant in &manifest.tenants {
        let (role, password) = &credentials[&tenant.id];
        let login = Pg {
            user: role.clone(),
            password: password.clone(),
            database: tenant.database.database.clone(),
            ..target.clone()
        };
        let mut conn = login.connect().await?;
        problems.extend(differences(
            &format!("company {}", tenant.id),
            &tenant.database.state,
            &db_state(&mut conn).await?,
        ));
        conn.close().await?;
    }
    if !problems.is_empty() {
        bail!(
            "the restored databases differ from the backup (they are left as restored for \
             inspection):\n  {}",
            problems.join("\n  ")
        );
    }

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

/// Proves a backup: the files against the manifest, then (unless
/// `files_only`) every dump restored into a scratch database on the server
/// of `server`, compared with the manifest and dropped again.
pub async fn verify(
    server_config: &BasicDatabaseConfig,
    dir: &Path,
    options: &VerifyOptions,
) -> Result<VerifyOutcome> {
    let manifest = read_manifest(dir)?;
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
        ddl(
            &mut admin,
            "SELECT format('CREATE DATABASE %I', $1::text)",
            &[name],
        )
        .await?;
        let scratch = server.database(name);
        let result = async {
            pg_restore(&tools, &scratch, &dir.join(&entry.file), None).await?;
            let mut conn = scratch.connect().await?;
            let state = db_state(&mut conn).await?;
            conn.close().await?;
            Ok::<_, anyhow::Error>(state)
        }
        .await;
        ddl(
            &mut admin,
            "SELECT format('DROP DATABASE %I WITH (FORCE)', $1::text)",
            &[name],
        )
        .await?;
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
        assert_eq!(
            differences("x", &state(1, "a"), &other),
            [
                "x: migrations differ (backup 2, restored 1)",
                "x: table public.t is missing",
                "x: sequence public.s is unused, the backup 3",
            ]
        );
    }

    #[test]
    fn a_path_outside_the_backup_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.dump"), b"x").unwrap();
        let (size, sha256) = sha256_file(&dir.path().join("main.dump")).unwrap();
        let mut manifest = Manifest {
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
        };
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
}
