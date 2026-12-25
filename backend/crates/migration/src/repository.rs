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

//! The jobs, their row report, the mapping templates and the audit log of
//! the data import.

use crate::mapping::{Mapping, Options};
use crate::messages::INTERRUPTED;
use crate::source::company_dir;
use crate::targets::Problem;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

/// A test or execution without a heartbeat for this long was cut off by a
/// restart: its transaction is gone, nothing changed.
pub const INTERRUPTED_AFTER_MINUTES: i32 = 5;
/// The most rows of the report kept per job.
pub const MAX_REPORTED: i64 = 10_000;

const JOB_COLUMNS: &str =
    "j.id, j.target, j.source, j.source_system, j.source_name, j.status, j.file_name,
    j.file_format, j.file_size, j.options, j.columns, j.preview, j.row_count, j.mapping,
    j.odoo_connection_id, j.odoo_model, j.summary, j.error_count, j.error,
    coalesce(u.last_name || ' ' || u.first_name, '') AS created_by,
    j.created_at, j.tested_at, j.started_at, j.finished_at,
    (j.file_deleted_at IS NOT NULL) AS file_deleted,
    coalesce(e.last_name || ' ' || e.first_name, '') AS executed_by";

/// A job as the screen shows it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct JobView {
    pub id: Uuid,
    pub target: String,
    /// file | odoo
    pub source: String,
    pub source_system: String,
    /// The source within the system: an Odoo database (`host/database`)
    /// or a label given with the file; external ids are kept per source.
    pub source_name: String,
    /// fetching | uploaded | testing | tested | invalid | running | done | failed
    pub status: String,
    pub file_name: String,
    pub file_format: String,
    pub file_size: i64,
    #[schema(value_type = Object)]
    pub options: Value,
    #[schema(value_type = Vec<String>)]
    pub columns: Value,
    #[schema(value_type = Vec<Vec<String>>)]
    pub preview: Value,
    pub row_count: Option<i32>,
    #[schema(value_type = Object)]
    pub mapping: Value,
    pub odoo_connection_id: Option<Uuid>,
    pub odoo_model: Option<String>,
    /// rows, created, updated, unchanged, errors, warnings, committed
    #[schema(value_type = Option<Object>)]
    pub summary: Option<Value>,
    pub error_count: i32,
    pub error: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub tested_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub file_deleted: bool,
    pub executed_by: String,
}

impl JobView {
    pub fn options(&self) -> Options {
        serde_json::from_value(self.options.clone()).unwrap_or_default()
    }

    pub fn mapping(&self) -> Mapping {
        serde_json::from_value(self.mapping.clone()).unwrap_or_default()
    }

    pub fn column_count(&self) -> usize {
        self.columns.as_array().map(Vec::len).unwrap_or(0)
    }
}

/// A line of the report.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct ErrorView {
    pub row_number: i32,
    /// error | warning
    pub level: String,
    pub field: Option<String>,
    pub message: String,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct TemplateView {
    pub id: Uuid,
    pub target: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub mapping: Value,
    #[schema(value_type = Object)]
    pub options: Value,
    pub created_at: DateTime<Utc>,
}

/// A new job, with what the upload (or the fetch) found in the file.
#[derive(Debug, Clone)]
pub struct NewJob {
    pub target: String,
    pub source: &'static str,
    pub source_system: String,
    pub source_name: String,
    pub status: &'static str,
    pub file_name: String,
    pub file_format: String,
    pub file_size: i64,
    pub file_sha256: Option<String>,
    pub options: Options,
    pub columns: Vec<String>,
    pub preview: Vec<Vec<String>>,
    pub row_count: Option<i64>,
    pub mapping: Mapping,
    pub odoo_connection_id: Option<Uuid>,
    pub odoo_model: Option<String>,
}

pub async fn audit(pool: &PgPool, actor: Uuid, detail: Value) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, detail)
         VALUES ($1, 'user', 'data_import', $2)",
    )
    .bind(actor)
    .bind(detail)
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn insert(pool: &PgPool, id: Uuid, job: &NewJob, actor: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO import_jobs (id, target, source, source_system, status, file_name,
             file_format, file_size, file_sha256, options, columns, preview, row_count,
             mapping, odoo_connection_id, odoo_model, created_by_id, source_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(id)
    .bind(&job.target)
    .bind(job.source)
    .bind(&job.source_system)
    .bind(job.status)
    .bind(&job.file_name)
    .bind(&job.file_format)
    .bind(job.file_size)
    .bind(&job.file_sha256)
    .bind(json!(job.options))
    .bind(json!(job.columns))
    .bind(json!(job.preview))
    .bind(job.row_count.map(|r| r.min(i32::MAX as i64) as i32))
    .bind(json!(job.mapping))
    .bind(job.odoo_connection_id)
    .bind(&job.odoo_model)
    .bind(actor)
    .bind(&job.source_name)
    .execute(pool)
    .await?;
    audit(
        pool,
        actor,
        json!({ "job": id, "action": "started", "target": job.target, "source": job.source,
                "file": job.file_name, "rows": job.row_count }),
    )
    .await
}

/// The file of a fetch from Odoo, once written.
pub async fn fetched(
    pool: &PgPool,
    id: Uuid,
    columns: &[String],
    preview: &[Vec<String>],
    rows: i64,
    size: i64,
) -> sqlx::Result<bool> {
    let mapping: Mapping = columns
        .iter()
        .enumerate()
        .map(|(i, c)| (c.clone(), i))
        .collect();
    sqlx::query(
        "UPDATE import_jobs SET status = 'uploaded', columns = $2, preview = $3, row_count = $4,
             file_size = $5, mapping = $6, updated_at = now()
         WHERE id = $1 AND status = 'fetching'",
    )
    .bind(id)
    .bind(json!(columns))
    .bind(json!(preview))
    .bind(rows.min(i32::MAX as i64) as i32)
    .bind(size)
    .bind(json!(mapping))
    .execute(pool)
    .await
    .map(|r| r.rows_affected() == 1)
}

pub async fn fetch_failed(pool: &PgPool, id: Uuid, error: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE import_jobs SET status = 'failed', error = $2, finished_at = now(), updated_at = now()
         WHERE id = $1 AND status = 'fetching'",
    )
    .bind(id)
    .bind(error.chars().take(2000).collect::<String>())
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn get(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<JobView>> {
    sqlx::query_as::<_, JobView>(sqlx::AssertSqlSafe(format!(
        "SELECT {JOB_COLUMNS} FROM import_jobs j
         LEFT JOIN users u ON u.id = j.created_by_id
         LEFT JOIN users e ON e.id = j.executed_by_id
         WHERE j.id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// The job history: the last 200 jobs.
pub async fn list(pool: &PgPool) -> sqlx::Result<Vec<JobView>> {
    sqlx::query_as::<_, JobView>(sqlx::AssertSqlSafe(format!(
        "SELECT {JOB_COLUMNS} FROM import_jobs j
         LEFT JOIN users u ON u.id = j.created_by_id
         LEFT JOIN users e ON e.id = j.executed_by_id
         ORDER BY j.created_at DESC LIMIT 200"
    )))
    .fetch_all(pool)
    .await
}

/// A new mapping (and reading options): the job must be tested again.
pub async fn set_mapping(
    pool: &PgPool,
    id: Uuid,
    mapping: &Mapping,
    options: &Options,
) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE import_jobs SET mapping = $2, options = $3, status = 'uploaded', summary = NULL,
             error_count = 0, error = NULL, tested_at = NULL, updated_at = now()
         WHERE id = $1 AND status IN ('uploaded', 'tested', 'invalid', 'failed')
           AND file_deleted_at IS NULL",
    )
    .bind(id)
    .bind(json!(mapping))
    .bind(json!(options))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Why a job cannot start.
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    Started,
    /// Another test or execution runs.
    Busy,
    /// Not in a state for this.
    WrongState,
}

/// Marks a job as testing (from any state but done or running) or running
/// (only from tested). One at a time per company (a unique index).
pub async fn start(pool: &PgPool, id: Uuid, execute: bool, actor: Uuid) -> sqlx::Result<Start> {
    let query = if execute {
        "UPDATE import_jobs SET status = 'running', executed_by_id = $2, started_at = now(),
             heartbeat_at = now(), finished_at = NULL, error = NULL, updated_at = now()
         WHERE id = $1 AND status = 'tested' AND file_deleted_at IS NULL"
    } else {
        "UPDATE import_jobs SET status = 'testing', started_at = now(), heartbeat_at = now(),
             finished_at = NULL, error = NULL, summary = NULL, updated_at = now()
         WHERE id = $1 AND status IN ('uploaded', 'tested', 'invalid', 'failed')
           AND file_deleted_at IS NULL AND $2 = $2"
    };
    match sqlx::query(query).bind(id).bind(actor).execute(pool).await {
        Ok(done) if done.rows_affected() == 1 => Ok(Start::Started),
        Ok(_) => Ok(Start::WrongState),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(Start::Busy),
        Err(e) => Err(e),
    }
}

pub async fn heartbeat(pool: &PgPool, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE import_jobs SET heartbeat_at = now() WHERE id = $1 AND status IN ('testing', 'running', 'fetching')")
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn clear_errors(pool: &PgPool, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM import_job_errors WHERE job_id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Adds lines to the report (outside the job's transaction, so they stay
/// when it is rolled back).
pub async fn add_errors(
    pool: &PgPool,
    id: Uuid,
    problems: &[(usize, Problem)],
) -> sqlx::Result<()> {
    if problems.is_empty() {
        return Ok(());
    }
    let rows: Vec<i32> = problems
        .iter()
        .map(|(r, _)| (*r).min(i32::MAX as usize) as i32)
        .collect();
    let levels: Vec<&str> = problems
        .iter()
        .map(|(_, p)| if p.warning { "warning" } else { "error" })
        .collect();
    let fields: Vec<Option<String>> = problems
        .iter()
        .map(|(_, p)| p.field.clone().map(|f| f.chars().take(64).collect()))
        .collect();
    let messages: Vec<String> = problems
        .iter()
        .map(|(_, p)| p.message.chars().take(2000).collect())
        .collect();
    let values: Vec<Option<String>> = problems.iter().map(|(_, p)| p.value.clone()).collect();
    sqlx::query(
        "INSERT INTO import_job_errors (job_id, row_number, level, field, message, value)
         SELECT $1, * FROM unnest($2::int[], $3::text[], $4::text[], $5::text[], $6::text[])",
    )
    .bind(id)
    .bind(&rows)
    .bind(&levels)
    .bind(&fields)
    .bind(&messages)
    .bind(&values)
    .execute(pool)
    .await
    .map(|_| ())
}

/// The end of a test or an execution.
pub async fn finish(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    summary: &Value,
    errors: i64,
    error: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE import_jobs SET status = $2, summary = $3, error_count = $4, error = $5,
             finished_at = now(), heartbeat_at = NULL, updated_at = now(),
             tested_at = CASE WHEN $2 IN ('tested', 'invalid') THEN now() ELSE tested_at END
         WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(summary)
    .bind(errors.min(i32::MAX as i64) as i32)
    .bind(error)
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn errors(pool: &PgPool, id: Uuid, limit: i64) -> sqlx::Result<Vec<ErrorView>> {
    sqlx::query_as::<_, ErrorView>(
        "SELECT row_number, level, field, message, value FROM import_job_errors
         WHERE job_id = $1 ORDER BY row_number, id LIMIT $2",
    )
    .bind(id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Deletes a job that does not run, with its file and report; the records
/// it made stay (Odoo keeps them too), their external ids lose the job.
pub async fn delete(
    pool: &PgPool,
    upload_dir: &str,
    tenant: Uuid,
    id: Uuid,
    actor: Uuid,
) -> sqlx::Result<bool> {
    let row: Option<(String, String)> = sqlx::query_as(
        "DELETE FROM import_jobs WHERE id = $1 AND status NOT IN ('testing', 'running', 'fetching')
         RETURNING target, file_name",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((target, file)) = row else {
        return Ok(false);
    };
    remove_files(upload_dir, tenant, id);
    audit(
        pool,
        actor,
        json!({ "job": id, "action": "deleted", "target": target, "file": file }),
    )
    .await?;
    Ok(true)
}

fn remove_files(upload_dir: &str, tenant: Uuid, id: Uuid) {
    for ext in ["csv", "xml", "zip", "part", "xlsx"] {
        let path = crate::source::job_path(upload_dir, tenant, id, ext);
        if path.exists()
            && let Err(e) = std::fs::remove_file(&path)
        {
            tracing::warn!(%tenant, job = %id, "import file not deleted: {e}");
        }
    }
}

pub async fn file_done(
    pool: &PgPool,
    upload_dir: &str,
    tenant: Uuid,
    id: Uuid,
) -> sqlx::Result<()> {
    remove_files(upload_dir, tenant, id);
    sqlx::query(
        "UPDATE import_jobs SET file_deleted_at = now() WHERE id = $1 AND file_deleted_at IS NULL",
    )
    .bind(id)
    .execute(pool)
    .await
    .map(|_| ())
}

/// A file of no job is deleted once it has not been written to for this
/// long (an upload in progress writes to its file all along).
pub const STRAY_AFTER: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Marks interrupted jobs failed; deletes the files of finished jobs, of
/// jobs older than `keep_days` and files of no job left alone for
/// `STRAY_AFTER`.
pub async fn clean_up(
    pool: &PgPool,
    upload_dir: &str,
    tenant: Uuid,
    keep_days: u32,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE import_jobs SET status = CASE WHEN status = 'running' THEN 'failed'
                                              WHEN status = 'fetching' THEN 'failed'
                                              ELSE 'invalid' END,
             error = $2, finished_at = now(), heartbeat_at = NULL, updated_at = now()
         WHERE status IN ('testing', 'running', 'fetching')
           AND coalesce(heartbeat_at, updated_at) < now() - make_interval(mins => $1)",
    )
    .bind(INTERRUPTED_AFTER_MINUTES)
    .bind(INTERRUPTED)
    .execute(pool)
    .await?;
    let old: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE import_jobs SET file_deleted_at = now()
         WHERE file_deleted_at IS NULL AND status NOT IN ('testing', 'running', 'fetching')
           AND (status = 'done' OR created_at < now() - make_interval(days => $1))
         RETURNING id",
    )
    .bind(keep_days.max(1) as i32)
    .fetch_all(pool)
    .await?;
    for id in old {
        remove_files(upload_dir, tenant, id);
    }
    let live: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM import_jobs WHERE file_deleted_at IS NULL")
            .fetch_all(pool)
            .await?;
    let Ok(entries) = std::fs::read_dir(company_dir(upload_dir, tenant)) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let id = name.split('.').next().and_then(|s| Uuid::parse_str(s).ok());
        // A file of no job yet: an upload in progress (`.part`, or its
        // file being read before the job row is written). It is written
        // to all along, so only a file left alone this long is stray.
        let young = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|age| age < STRAY_AFTER);
        if !young
            && !id.is_some_and(|id| live.contains(&id))
            && let Err(e) = std::fs::remove_file(entry.path())
        {
            tracing::warn!(%tenant, file = %name, "import file not deleted: {e}");
        }
    }
    Ok(())
}

pub async fn templates(pool: &PgPool, target: &str) -> sqlx::Result<Vec<TemplateView>> {
    sqlx::query_as::<_, TemplateView>(
        "SELECT id, target, name, mapping, options, created_at FROM import_mapping_templates
         WHERE target = $1 ORDER BY lower(name)",
    )
    .bind(target)
    .fetch_all(pool)
    .await
}

pub async fn template(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<TemplateView>> {
    sqlx::query_as::<_, TemplateView>(
        "SELECT id, target, name, mapping, options, created_at FROM import_mapping_templates WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Saves a template by name: the same name (case ignored) replaces it.
pub async fn save_template(
    pool: &PgPool,
    target: &str,
    name: &str,
    mapping: &Mapping,
    options: &Options,
    actor: Uuid,
) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO import_mapping_templates (target, name, mapping, options, created_by_id)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (target, lower(name)) DO UPDATE
             SET mapping = EXCLUDED.mapping, options = EXCLUDED.options, updated_at = now()
         RETURNING id",
    )
    .bind(target)
    .bind(name.trim())
    .bind(json!(mapping))
    .bind(json!(options))
    .bind(actor)
    .fetch_one(pool)
    .await
}

pub async fn delete_template(pool: &PgPool, id: Uuid) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("DELETE FROM import_mapping_templates WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected()
            == 1,
    )
}
