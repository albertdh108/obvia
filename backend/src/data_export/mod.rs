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

//! The full data export of a company (`docs/data-export.md`): every
//! business table as CSV and JSON, the PDFs of the final sales invoices,
//! the attachments and XML files, in one ZIP with a manifest and SHA-256
//! checksums. Made in the background from one consistent snapshot of the
//! company database; downloadable by whoever asked for it until it
//! expires (`[integrations] export_link_hours`). Never in it: password
//! hashes and second factors (in the main database, not exported), API
//! key hashes, webhook secrets and the operational tables of the
//! integration API ([`EXCLUDED_TABLES`], [`EXCLUDED_COLUMNS`],
//! [`secret_like`]).
//!
//! Who may: `data_export:export` (decision 32, approved by the owner on
//! 25 Dec 2026: the bedrijfsbeheerder and the externe accountant; never an
//! API key). The export of anyone but the bedrijfsbeheerder leaves out the
//! people of the company and the access log ([`Scope`]); every export
//! strips the query string and credentials of webhook URLs.

pub mod handler;
pub mod routes;

#[cfg(test)]
mod db_tests;

use crate::common::AppStateInterface;
use crate::manager::auth::dto::claims::Claims;
use chrono::{DateTime, Utc};
use futures_util::TryStreamExt;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use utoipa::ToSchema;
use uuid::Uuid;

/// The format of the ZIP; raised on a change that a reader must know.
pub const FORMAT_VERSION: u32 = 1;

/// Tables left out: migrations bookkeeping, the operational tables of the
/// integration API and the exports themselves.
pub const EXCLUDED_TABLES: &[&str] = &[
    "_sqlx_migrations",
    "idempotency_keys",
    "outbox_events",
    "webhook_deliveries",
    "outbox_once",
    "data_exports",
];

/// Columns left out: secrets, and binary or XML contents that are in the
/// ZIP as files of their own.
pub const EXCLUDED_COLUMNS: &[(&str, &str)] = &[
    ("api_keys", "secret_hash"),
    ("webhook_subscriptions", "secret"),
    ("purchase_invoice_attachments", "data"),
    ("peppol_documents", "xml"),
    ("vat_returns", "xml"),
    ("batch_payments", "xml"),
];

/// A column whose name says it holds a secret: left out of every table,
/// also of tables added later.
pub fn secret_like(column: &str) -> bool {
    let c = column.to_ascii_lowercase();
    [
        "password",
        "secret",
        "token",
        "totp",
        "mfa",
        "recovery_code",
        "private_key",
    ]
    .iter()
    .any(|w| c.contains(w))
}

/// What an export holds, by who asked for it (owner, 25 Dec 2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// The bedrijfsbeheerder (every permission): every business table.
    Full,
    /// Anyone else with `data_export:export` (the externe accountant):
    /// without [`PEOPLE_TABLES`].
    WithoutPeople,
}

impl Scope {
    /// The scope of a requester: full only with every permission.
    pub fn of(granted_all: bool) -> Self {
        if granted_all {
            Scope::Full
        } else {
            Scope::WithoutPeople
        }
    }
}

/// Left out of an export that is not [`Scope::Full`], with the reason: the
/// people of the company (names, e-mail addresses, phone numbers) and the
/// access log. Records keep the ids of who made them.
pub const PEOPLE_TABLES: &[(&str, &str)] = &[
    (
        "users",
        "the people of the company (names, e-mail addresses, phone numbers); only for the bedrijfsbeheerder",
    ),
    (
        "access_audit",
        "the access log; only for the bedrijfsbeheerder",
    ),
];

/// The reason a table is left out of an export of `scope`, if it is.
pub fn left_out(table: &str, scope: Scope) -> Option<&'static str> {
    if EXCLUDED_TABLES.contains(&table) {
        return Some("operational table of the integration API or the export itself");
    }
    if scope == Scope::WithoutPeople {
        return PEOPLE_TABLES
            .iter()
            .find(|(t, _)| *t == table)
            .map(|(_, why)| *why);
    }
    None
}

/// A webhook URL without user name, password, query string or fragment
/// (they can carry a token of the receiving program).
pub fn strip_url(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(mut parsed) => {
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => String::new(),
    }
}

/// A column rewritten in every export: table, column, rewrite.
type Rewrite = (&'static str, &'static str, fn(&str) -> String);

/// Columns rewritten in every export.
const REWRITTEN: &[Rewrite] = &[("webhook_subscriptions", "url", strip_url)];

fn rewrite_row(table: &str, row: &mut Map<String, Value>) {
    for (t, column, rewrite) in REWRITTEN {
        if *t == table
            && let Some(Value::String(value)) = row.get_mut(*column)
        {
            *value = rewrite(value);
        }
    }
}

fn excluded_column(table: &str, column: &str) -> bool {
    secret_like(column) || EXCLUDED_COLUMNS.contains(&(table, column))
}

/// A name usable as a file name in the ZIP.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_start_matches('.');
    if trimmed.is_empty() {
        "file".into()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// A value of a JSON row as a CSV field: text as is, `null` empty, the
/// rest as JSON.
fn csv_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// One file of the ZIP as written: path, size, checksum.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Writes files into the ZIP and keeps their checksums.
struct Writer {
    zip: zip::ZipWriter<std::fs::File>,
    files: Vec<FileEntry>,
    current: Option<(String, Sha256, u64)>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Writer {
    fn start(&mut self, path: &str) -> anyhow::Result<()> {
        self.finish()?;
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        self.zip.start_file(path, options)?;
        self.current = Some((path.to_string(), Sha256::new(), 0));
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
        let (_, hasher, size) = self
            .current
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("no file started"))?;
        hasher.update(bytes);
        *size += bytes.len() as u64;
        self.zip.write_all(bytes)?;
        Ok(())
    }

    fn finish(&mut self) -> anyhow::Result<()> {
        if let Some((path, hasher, bytes)) = self.current.take() {
            self.files.push(FileEntry {
                path,
                bytes,
                sha256: hex(&hasher.finalize()),
            });
        }
        Ok(())
    }

    fn file(&mut self, path: &str, bytes: &[u8]) -> anyhow::Result<()> {
        self.start(path)?;
        self.write(bytes)?;
        self.finish()
    }
}

/// A table as exported, for the manifest.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TableEntry {
    pub name: String,
    pub rows: u64,
    pub columns: Vec<String>,
    pub excluded_columns: Vec<String>,
    pub csv: String,
    pub json: String,
}

/// What [`build`] made.
#[derive(Debug)]
pub struct Built {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
    pub manifest: Value,
}

/// The folder of a company's exports.
pub fn company_dir(export_dir: &str, tenant: Uuid) -> PathBuf {
    Path::new(export_dir).join(tenant.to_string())
}

/// The ZIP of an export.
pub fn zip_path(export_dir: &str, tenant: Uuid, export: Uuid) -> PathBuf {
    company_dir(export_dir, tenant).join(format!("{export}.zip"))
}

/// Writes every table of the company database to the ZIP; `tx` holds the
/// snapshot of the whole export.
async fn write_tables(
    tx: &mut sqlx::PgConnection,
    w: &mut Writer,
    scope: Scope,
    left: &mut Vec<Value>,
) -> anyhow::Result<Vec<TableEntry>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' ORDER BY table_name",
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut out = Vec::new();
    for table in tables {
        if let Some(reason) = left_out(&table, scope) {
            left.push(json!({ "table": table, "reason": reason }));
            continue;
        }
        let all: Vec<String> = sqlx::query_scalar(
            "SELECT column_name::text FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position",
        )
        .bind(&table)
        .fetch_all(&mut *tx)
        .await?;
        let (columns, excluded): (Vec<String>, Vec<String>) =
            all.into_iter().partition(|c| !excluded_column(&table, c));
        if columns.is_empty() {
            continue;
        }
        let list = columns
            .iter()
            .map(|c| quote_ident(c))
            .collect::<Vec<_>>()
            .join(", ");
        // Names from the catalogue, quoted: no input of a user.
        let sql = format!(
            "SELECT row_to_json(t)::text FROM (SELECT {list} FROM public.{}) t",
            quote_ident(&table)
        );
        let csv_path = format!("csv/{table}.csv");
        w.start(&csv_path)?;
        w.write(crate::common::csv::line(&columns, ',').as_bytes())?;
        let mut rows = 0u64;
        {
            let mut stream =
                sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql.clone())).fetch(&mut *tx);
            while let Some(text) = stream.try_next().await? {
                let mut row: Map<String, Value> = serde_json::from_str(&text)?;
                rewrite_row(&table, &mut row);
                let fields: Vec<String> = columns.iter().map(|c| csv_value(row.get(c))).collect();
                w.write(crate::common::csv::line(&fields, ',').as_bytes())?;
                rows += 1;
            }
        }
        let json_path = format!("json/{table}.json");
        w.start(&json_path)?;
        w.write(b"[")?;
        {
            let mut stream =
                sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql)).fetch(&mut *tx);
            let mut first = true;
            let rewritten = REWRITTEN.iter().any(|(t, _, _)| *t == table);
            while let Some(text) = stream.try_next().await? {
                w.write(if first { b"\n" } else { b",\n" })?;
                if rewritten {
                    let mut row: Map<String, Value> = serde_json::from_str(&text)?;
                    rewrite_row(&table, &mut row);
                    w.write(serde_json::to_string(&row)?.as_bytes())?;
                } else {
                    w.write(text.as_bytes())?;
                }
                first = false;
            }
        }
        w.write(b"\n]\n")?;
        w.finish()?;
        out.push(TableEntry {
            name: table,
            rows,
            columns,
            excluded_columns: excluded,
            csv: csv_path,
            json: json_path,
        });
    }
    Ok(out)
}

/// The attachments and XML files stored in the database.
async fn write_files(tx: &mut sqlx::PgConnection, w: &mut Writer) -> anyhow::Result<()> {
    let mut attachments = sqlx::query_as::<_, (Uuid, Uuid, String, Vec<u8>)>(
        "SELECT id, purchase_invoice_id, file_name, data FROM purchase_invoice_attachments
         ORDER BY created_at, id",
    )
    .fetch(&mut *tx);
    while let Some((id, invoice, name, data)) = attachments.try_next().await? {
        w.file(
            &format!(
                "attachments/purchase_invoices/{invoice}/{id}_{}",
                safe_name(&name)
            ),
            &data,
        )?;
    }
    drop(attachments);
    for (table, folder) in [
        ("peppol_documents", "xml/peppol"),
        ("vat_returns", "xml/vat_returns"),
        ("batch_payments", "xml/batch_payments"),
    ] {
        let sql = format!(
            "SELECT id, xml FROM {} WHERE xml IS NOT NULL ORDER BY created_at, id",
            quote_ident(table)
        );
        let mut rows =
            sqlx::query_as::<_, (Uuid, String)>(sqlx::AssertSqlSafe(sql)).fetch(&mut *tx);
        while let Some((id, xml)) = rows.try_next().await? {
            w.file(&format!("{folder}/{id}.xml"), xml.as_bytes())?;
        }
    }
    Ok(())
}

/// The PDFs of the sales invoices and credit notes final in the snapshot,
/// as printed (a final invoice no longer changes), each named after its id
/// so no two share a name; the ones that fail are listed in the manifest.
async fn write_pdfs<A: AppStateInterface>(
    app: &Arc<A>,
    claims: &Claims,
    tx: &mut sqlx::PgConnection,
    w: &mut Writer,
) -> anyhow::Result<Vec<Value>> {
    use crate::tenant::invoices::service::InvoicesService;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM invoices WHERE status = 'final' ORDER BY year, kind, number",
    )
    .fetch_all(&mut *tx)
    .await?;
    let service = crate::common::service::BaseService::new(Some(claims), app.clone());
    let mut failed = Vec::new();
    for id in ids {
        match service.print(id).await {
            Ok((pdf, name)) => w.file(&format!("pdf/invoices/{id}_{}", safe_name(&name)), &pdf)?,
            Err(e) => failed.push(json!({ "invoice_id": id, "error": e.to_string() })),
        }
    }
    Ok(failed)
}

/// Makes the ZIP of an export at `path` (through a `.part` file).
#[allow(clippy::too_many_arguments)]
pub async fn build<A: AppStateInterface>(
    app: &Arc<A>,
    claims: &Claims,
    pool: &PgPool,
    tenant: Uuid,
    export: Uuid,
    path: &Path,
    with_pdfs: bool,
    scope: Scope,
) -> anyhow::Result<Built> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let part = path.with_extension("zip.part");
    let file = std::fs::File::create(&part)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600))?;
    }
    let mut w = Writer {
        zip: zip::ZipWriter::new(file),
        files: Vec::new(),
        current: None,
    };
    let started = Utc::now();
    let result = async {
        // One snapshot for the tables, the files and the list of PDFs.
        let mut tx = pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let mut left = Vec::new();
        let tables = write_tables(&mut tx, &mut w, scope, &mut left).await?;
        write_files(&mut tx, &mut w).await?;
        let pdf_failures = if with_pdfs {
            write_pdfs(app, claims, &mut tx, &mut w).await?
        } else {
            Vec::new()
        };
        tx.commit().await?;
        w.finish()?;
        let manifest = json!({
            "format": "obvia-data-export",
            "format_version": FORMAT_VERSION,
            "export_id": export,
            "company_id": tenant,
            "obvia_version": env!("CARGO_PKG_VERSION"),
            "started_at": started,
            "finished_at": Utc::now(),
            "csv": { "separator": ",", "encoding": "UTF-8", "line_end": "CRLF", "header": true },
            "scope": scope,
            "excluded_tables": left,
            "rewritten_columns": REWRITTEN
                .iter()
                .map(|(t, c, _)| json!({ "table": t, "column": c,
                    "reason": "user name, password, query string and fragment removed" }))
                .collect::<Vec<_>>(),
            "tables": tables,
            "files": w.files,
            "pdf_failures": pdf_failures,
        });
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        w.file("manifest.json", &manifest_bytes)?;
        let sums: String = w
            .files
            .iter()
            .map(|f| format!("{}  {}\n", f.sha256, f.path))
            .collect();
        w.file("checksums.sha256", sums.as_bytes())?;
        anyhow::Ok(manifest)
    }
    .await;
    let manifest = match result {
        Ok(manifest) => manifest,
        Err(e) => {
            drop(w);
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    w.zip.finish()?;
    let (size, sha256) = file_digest(&part)?;
    std::fs::rename(&part, path)?;
    Ok(Built {
        path: path.to_path_buf(),
        size,
        sha256,
        manifest,
    })
}

fn file_digest(path: &Path) -> std::io::Result<(u64, String)> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        size += n as u64;
    }
    Ok((size, hex(&hasher.finalize())))
}

pub const NOT_FOUND: &str = "Az export nem található";
pub const NOT_READY: &str = "Az export még nem kész, vagy lejárt";
pub const RUNNING: &str = "Egy export már folyamatban van";

/// An export as the screen shows it.
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq, sqlx::FromRow)]
pub struct ExportView {
    pub id: Uuid,
    pub requested_by_id: Uuid,
    pub requested_by: String,
    /// Started by the user who asks: only he downloads it.
    pub mine: bool,
    /// `running`, `done`, `failed` or `expired`.
    pub status: String,
    pub size_bytes: Option<i64>,
    pub sha256: Option<String>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub downloads: i32,
}

pub async fn list(pool: &PgPool, actor: Uuid) -> sqlx::Result<Vec<ExportView>> {
    sqlx::query_as(
        "SELECT e.id, e.requested_by_id,
                btrim(coalesce(u.first_name, '') || ' ' || coalesce(u.last_name, '')) AS requested_by,
                e.requested_by_id = $1 AS mine,
                e.status, e.size_bytes, e.sha256::text AS sha256, e.error, e.created_at,
                e.finished_at, e.expires_at, e.downloads
         FROM data_exports e JOIN users u ON u.id = e.requested_by_id
         ORDER BY e.created_at DESC LIMIT 50",
    )
    .bind(actor)
    .fetch_all(pool)
    .await
}

/// A running export writes its heartbeat this often.
pub const HEARTBEAT: Duration = Duration::from_secs(60);
/// A running export whose heartbeat is older than this was interrupted (a
/// restart); a long export that is alive is never taken for a dead one.
const INTERRUPTED_AFTER_MINUTES: i32 = 15;

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Marks expired and interrupted exports; deletes the files of every
/// export that is not done and live (again at every run, so a removal
/// that failed is tried again), and any file in the company's folder that
/// belongs to no export.
pub async fn clean_up(pool: &PgPool, export_dir: &str, tenant: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE data_exports SET status = 'expired'
         WHERE status = 'done' AND expires_at <= now()",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "UPDATE data_exports SET status = 'failed', error = 'interrupted', finished_at = now()
         WHERE status = 'running'
           AND coalesce(heartbeat_at, created_at) < now() - make_interval(mins => $1)",
    )
    .bind(INTERRUPTED_AFTER_MINUTES)
    .execute(pool)
    .await?;
    let (keep, running): (Vec<Uuid>, Vec<Uuid>) = {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, status FROM data_exports WHERE status IN ('done', 'running')",
        )
        .fetch_all(pool)
        .await?;
        let keep = rows.iter().filter(|r| r.1 == "done").map(|r| r.0).collect();
        let running = rows
            .iter()
            .filter(|r| r.1 == "running")
            .map(|r| r.0)
            .collect();
        (keep, running)
    };
    let dir = company_dir(export_dir, tenant);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let id = name
            .split('.')
            .next()
            .and_then(|stem| Uuid::parse_str(stem).ok());
        let wanted = match id {
            // The ZIP of a live export, and the part file of a running one.
            Some(id) if name.ends_with(".zip") => keep.contains(&id),
            Some(id) if name.ends_with(".zip.part") => running.contains(&id),
            _ => false,
        };
        if !wanted && let Err(e) = remove(&entry.path()) {
            tracing::warn!(%tenant, file = %name, "export file not deleted: {e}");
        }
    }
    Ok(())
}

async fn audit(pool: &PgPool, actor: Uuid, detail: Value) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, detail)
         VALUES ($1, 'user', 'data_export', $2)",
    )
    .bind(actor)
    .bind(detail)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Registers a new export; `None` when one is already running.
pub async fn begin(pool: &PgPool, actor: Uuid) -> sqlx::Result<Option<Uuid>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia.data_export'))")
        .execute(&mut *tx)
        .await?;
    let running: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM data_exports WHERE status = 'running'
                        AND coalesce(heartbeat_at, created_at) >= now() - make_interval(mins => $1))",
    )
    .bind(INTERRUPTED_AFTER_MINUTES)
    .fetch_one(&mut *tx)
    .await?;
    if running {
        return Ok(None);
    }
    let id: Uuid =
        sqlx::query_scalar("INSERT INTO data_exports (requested_by_id) VALUES ($1) RETURNING id")
            .bind(actor)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    audit(pool, actor, json!({ "export": id, "action": "started" })).await?;
    Ok(Some(id))
}

/// Makes the export and records the outcome.
#[allow(clippy::too_many_arguments)]
pub async fn run<A: AppStateInterface>(
    app: Arc<A>,
    claims: Claims,
    pool: Arc<PgPool>,
    tenant: Uuid,
    export: Uuid,
    with_pdfs: bool,
    scope: Scope,
) {
    let config = app.config().integrations().clone();
    let path = zip_path(&config.export_dir, tenant, export);
    // The heartbeat while the export is made (see clean_up).
    let beat = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut timer = tokio::time::interval(HEARTBEAT);
            loop {
                timer.tick().await;
                if let Err(e) = sqlx::query(
                    "UPDATE data_exports SET heartbeat_at = now() WHERE id = $1 AND status = 'running'",
                )
                .bind(export)
                .execute(&*pool)
                .await
                {
                    tracing::warn!(%export, "export heartbeat not written: {e}");
                }
            }
        })
    };
    let result = build(
        &app, &claims, &pool, tenant, export, &path, with_pdfs, scope,
    )
    .await;
    beat.abort();
    let outcome = match result {
        Ok(built) => {
            tracing::info!(%tenant, %export, bytes = built.size, "data export made");
            sqlx::query(
                "UPDATE data_exports SET status = 'done', file_name = $2, size_bytes = $3,
                     sha256 = $4, finished_at = now(),
                     expires_at = now() + make_interval(hours => $5)
                 WHERE id = $1",
            )
            .bind(export)
            .bind(format!(
                "obvia-export-{}.zip",
                Utc::now().format("%Y%m%d-%H%M%S")
            ))
            .bind(built.size as i64)
            .bind(&built.sha256)
            .bind(config.export_link_hours.max(1) as i32)
            .execute(&*pool)
            .await
        }
        Err(e) => {
            tracing::error!(%tenant, %export, "data export failed: {e:#}");
            sqlx::query(
                "UPDATE data_exports SET status = 'failed', error = $2, finished_at = now()
                 WHERE id = $1",
            )
            .bind(export)
            .bind(format!("{e:#}").chars().take(1000).collect::<String>())
            .execute(&*pool)
            .await
        }
    };
    if let Err(e) = outcome {
        tracing::error!(%tenant, %export, "data export outcome not written: {e}");
    }
}

/// The ZIP of a finished export of `actor`, for download; counted and
/// logged.
pub async fn download(
    pool: &PgPool,
    export_dir: &str,
    tenant: Uuid,
    actor: Uuid,
    export: Uuid,
) -> sqlx::Result<Result<(PathBuf, String), &'static str>> {
    let row: Option<(Uuid, String, Option<String>, bool)> = sqlx::query_as(
        "SELECT requested_by_id, status, file_name, coalesce(expires_at > now(), false)
         FROM data_exports WHERE id = $1",
    )
    .bind(export)
    .fetch_optional(pool)
    .await?;
    let Some((owner, status, file_name, live)) = row else {
        return Ok(Err(NOT_FOUND));
    };
    // Only who asked for it downloads it.
    if owner != actor {
        return Ok(Err(NOT_FOUND));
    }
    let path = zip_path(export_dir, tenant, export);
    if status != "done" || !live || !path.exists() {
        return Ok(Err(NOT_READY));
    }
    sqlx::query("UPDATE data_exports SET downloads = downloads + 1 WHERE id = $1")
        .bind(export)
        .execute(pool)
        .await?;
    audit(
        pool,
        actor,
        json!({ "export": export, "action": "downloaded" }),
    )
    .await?;
    Ok(Ok((
        path,
        file_name.unwrap_or_else(|| "obvia-export.zip".into()),
    )))
}

/// The job lock of the clean-up (`common::job_lock`).
pub const CLEAN_UP_JOB: &str = "data_export_clean_up";

/// Every hour, in every company: expired exports are deleted.
pub fn spawn_clean_up<A: AppStateInterface>(app_state: Arc<A>) {
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(3600));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            let Ok(tenants) = app_state.tenants_repo().get_all().await else {
                continue;
            };
            let dir = app_state.config().integrations().export_dir.clone();
            for tenant in tenants {
                let Ok(pool) = app_state.get_tenant_pool(tenant.id) else {
                    continue;
                };
                // Backlog 20: one process at a time per company.
                let cleaned = crate::common::job_lock::run_locked(
                    &pool,
                    CLEAN_UP_JOB,
                    clean_up(&pool, &dir, tenant.id),
                )
                .await;
                if let Some(Err(e)) = cleaned {
                    tracing::warn!(tenant = %tenant.id, "exports not cleaned up: {e}");
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_left_out_by_name_and_by_list() {
        for c in [
            "password_hash",
            "mfa_secret",
            "totp_key",
            "refresh_token",
            "recovery_codes",
        ] {
            assert!(excluded_column("users", c), "{c}");
        }
        assert!(excluded_column("api_keys", "secret_hash"));
        assert!(excluded_column("webhook_subscriptions", "secret"));
        assert!(!excluded_column("customers", "name"));
        assert!(!excluded_column("api_keys", "prefix"));
    }

    #[test]
    fn webhook_urls_lose_credentials_query_and_fragment() {
        assert_eq!(
            strip_url("https://shop:pw@example.com:8443/hook/x?token=t&a=b#f"),
            "https://example.com:8443/hook/x"
        );
        assert_eq!(strip_url("https://example.com/h"), "https://example.com/h");
        assert_eq!(strip_url("not a url"), "");
    }

    #[test]
    fn only_the_bedrijfsbeheerder_export_holds_people_and_the_access_log() {
        assert_eq!(Scope::of(true), Scope::Full);
        assert_eq!(Scope::of(false), Scope::WithoutPeople);
        for table in ["users", "access_audit"] {
            assert!(left_out(table, Scope::Full).is_none(), "{table}");
            assert!(left_out(table, Scope::WithoutPeople).is_some(), "{table}");
        }
        assert!(left_out("customers", Scope::WithoutPeople).is_none());
        assert!(left_out("idempotency_keys", Scope::Full).is_some());
    }

    #[test]
    fn file_names_stay_inside_their_folder() {
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name("factuur 12.pdf"), "factuur_12.pdf");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name("..."), "file");
        assert!(!safe_name("a/b\\c").contains(['/', '\\']));
    }

    #[test]
    fn csv_values() {
        assert_eq!(csv_value(None), "");
        assert_eq!(csv_value(Some(&Value::Null)), "");
        assert_eq!(csv_value(Some(&json!("x"))), "x");
        assert_eq!(csv_value(Some(&json!(12.5))), "12.5");
        assert_eq!(csv_value(Some(&json!(["a"]))), r#"["a"]"#);
    }
}
