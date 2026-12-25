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

//! The routes of the data import (`docs/migration.md`). Every route needs
//! `data_import` (decision 33, approved by the owner, 25 Dec 2026); uploading, testing, executing
//! and fetching also need the permissions of the target's records.

use crate::mapping::{self, Mapping, Options};
use crate::messages::*;
use crate::odoo::{self, client::OdooClient, fetch};
use crate::repository::{self, ErrorView, JobView, NewJob, Start, TemplateView};
use crate::runner::{self, RunSettings};
use crate::source::{self, Format};
use crate::targets::{Field, Target, fill};
use axum::body::Body;
use axum::extract::{Multipart, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use obvia::access::Permission;
use obvia::access::check::{Access, Refusal};
use obvia::common::AppStateInterface;
use obvia::common::dto::{EmptyType, SuccessResponseBuilder};
use obvia::common::error::v2::{AppError, AppErrorVisibility};
use obvia::common::handler::{HandlerResult, map_handler_err};
use obvia::common::i18n::tr;
use obvia::manager::auth::dto::claims::Claims;
use obvia::manager::auth::middleware::AuthenticatedUser;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

fn error(status: StatusCode, message: &str) -> AppError {
    AppError::new(
        tracing::Level::INFO,
        status,
        AppErrorVisibility::UserFacing,
        json!({ "message": message }),
    )
}

fn unprocessable(message: &str) -> AppError {
    error(StatusCode::UNPROCESSABLE_ENTITY, message)
}

fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::new(
        tracing::Level::ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        AppErrorVisibility::Internal,
        json!({ "message": e.to_string() }),
    )
}

async fn ok<A: AppStateInterface, D: Serialize + Send + Sync>(
    app: Arc<A>,
    status: StatusCode,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(status)
            .data(data)
            .build(),
        app,
    )
    .await?
    .into_response())
}

fn company(claims: &Claims) -> Result<Uuid, AppError> {
    claims
        .active_tenant()
        .ok_or_else(|| AppError::from(Refusal::NoCompany))
}

fn pool_of<A: AppStateInterface>(
    app: &Arc<A>,
    claims: &Claims,
) -> Result<(Uuid, Arc<PgPool>), AppError> {
    let tenant = company(claims)?;
    Ok((tenant, app.get_tenant_pool(tenant).map_err(internal)?))
}

/// The target, refused when this server is built without it, its module
/// is off, or the user may not make its records.
async fn usable(pool: &PgPool, access: &Access, key: &str) -> Result<Target, AppError> {
    let target = Target::parse(key).ok_or_else(|| unprocessable(UNKNOWN_TARGET))?;
    if !target.built() {
        return Err(unprocessable(TARGET_NOT_BUILT));
    }
    if let Some(module) = target.module()
        && !obvia::modules::repository::is_active(pool, module).await
    {
        return Err(unprocessable(&fill(TARGET_MODULE_INACTIVE, &[module])));
    }
    if let Some((module, action)) = target.needs().iter().find(|(m, a)| !access.allows(*m, *a)) {
        return Err(AppError::from(Refusal::Missing(Permission::Grant(
            *module, *action,
        ))));
    }
    Ok(target)
}

fn settings<A: AppStateInterface>(app: &Arc<A>, tenant: Uuid) -> RunSettings {
    RunSettings {
        upload_dir: app.config().migration().upload_dir.clone(),
        tenant,
    }
}

/// A job as shown, its messages in the reader's language.
fn shown(mut job: JobView) -> JobView {
    job.error = job.error.map(|e| tr(&e));
    job
}

fn shown_errors(errors: Vec<ErrorView>) -> Vec<ErrorView> {
    errors
        .into_iter()
        .map(|mut e| {
            e.message = tr(&e.message);
            e
        })
        .collect()
}

// --- Targets and example files ---

#[derive(Debug, Serialize, ToSchema)]
pub struct TargetInfo {
    pub key: String,
    pub fields: Vec<Field>,
    /// Built into this server and its module active.
    pub available: bool,
    /// The user may make its records.
    pub allowed: bool,
    pub tabular: bool,
    pub from_odoo: bool,
    /// The Odoo model of its external ids.
    pub source_model: String,
}

#[utoipa::path(
    get, path = "/api/data_import/targets", tag = "Data import",
    summary = "What can be imported, with the fields of each target",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Targets", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<TargetInfo>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view")
    )
)]
pub async fn targets<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let mut out = Vec::new();
    for target in Target::ALL {
        let active = match target.module() {
            Some(module) => obvia::modules::repository::is_active(&pool, module).await,
            None => true,
        };
        out.push(TargetInfo {
            key: target.key().into(),
            fields: target.fields().to_vec(),
            available: target.built() && active,
            allowed: target.needs().iter().all(|(m, a)| access.allows(*m, *a)),
            tabular: target.tabular(),
            from_odoo: target.from_odoo(),
            source_model: target.source_model().into(),
        });
    }
    ok(app, StatusCode::OK, out).await
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct TargetQuery {
    pub target: String,
}

/// The example file of a target: its fields as columns, one made-up row.
pub fn example_csv(target: Target) -> String {
    let quote = |v: &str| {
        if v.contains([';', '"', '\n']) {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.to_string()
        }
    };
    // The Odoo database id comes with a fetch, not with a file of one's own.
    let fields: Vec<_> = target
        .fields()
        .iter()
        .filter(|f| f.key != "odoo_id")
        .collect();
    let header: Vec<String> = fields.iter().map(|f| f.key.to_string()).collect();
    let row: Vec<String> = fields.iter().map(|f| quote(f.example)).collect();
    format!("{}\r\n{}\r\n", header.join(";"), row.join(";"))
}

fn download(content_type: &'static str, name: &str, body: Vec<u8>) -> HandlerResult {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if let Ok(value) = HeaderValue::from_str(&format!(r#"attachment; filename="{safe}""#)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok((StatusCode::OK, headers, Body::from(body)).into_response())
}

#[utoipa::path(
    get, path = "/api/data_import/example", tag = "Data import",
    summary = "An example CSV file of a target (semicolons, made-up values)",
    params(TargetQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The CSV file", content_type = "text/csv"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view"),
        (status = 422, description = "Unknown target or not a CSV target")
    )
)]
pub async fn example<A: AppStateInterface>(
    AuthenticatedUser(_claims): AuthenticatedUser,
    Query(query): Query<TargetQuery>,
) -> HandlerResult {
    let target = Target::parse(&query.target)
        .filter(|t| t.tabular())
        .ok_or_else(|| unprocessable(UNKNOWN_TARGET))?;
    download(
        "text/csv; charset=utf-8",
        &format!("obvia-import-{}.csv", target.key()),
        example_csv(target).into_bytes(),
    )
}

// --- Jobs ---

#[utoipa::path(
    get, path = "/api/data_import/list", tag = "Data import",
    summary = "The job history: the last 200 imports of the company",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Jobs", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<JobView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view")
    )
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let (tenant, pool) = pool_of(&app, &claims)?;
    let config = app.config().migration().clone();
    repository::clean_up(&pool, &config.upload_dir, tenant, config.keep_days)
        .await
        .map_err(internal)?;
    let jobs: Vec<JobView> = repository::list(&pool)
        .await
        .map_err(internal)?
        .into_iter()
        .map(shown)
        .collect();
    ok(app, StatusCode::OK, jobs).await
}

#[derive(Debug, Deserialize, IntoParams, ToSchema)]
pub struct JobQuery {
    pub uuid: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct JobDetail {
    pub job: JobView,
    /// The first 500 lines of the report.
    pub errors: Vec<ErrorView>,
    pub fields: Vec<Field>,
}

#[utoipa::path(
    get, path = "/api/data_import/get", tag = "Data import",
    summary = "A job with the start of its report",
    params(JobQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The job", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, JobDetail>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view"),
        (status = 404, description = "Unknown job")
    )
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Query(query): Query<JobQuery>,
) -> HandlerResult {
    let (tenant, pool) = pool_of(&app, &claims)?;
    let config = app.config().migration().clone();
    repository::clean_up(&pool, &config.upload_dir, tenant, config.keep_days)
        .await
        .map_err(internal)?;
    let job = repository::get(&pool, query.uuid)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, JOB_NOT_FOUND))?;
    let errors = shown_errors(
        repository::errors(&pool, job.id, 500)
            .await
            .map_err(internal)?,
    );
    let fields = Target::parse(&job.target)
        .map(|t| t.fields().to_vec())
        .unwrap_or_default();
    ok(
        app,
        StatusCode::OK,
        JobDetail {
            job: shown(job),
            errors,
            fields,
        },
    )
    .await
}

#[utoipa::path(
    get, path = "/api/data_import/errors_csv", tag = "Data import",
    summary = "The whole report of the last test or execution as CSV",
    params(JobQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The CSV file", content_type = "text/csv"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view"),
        (status = 404, description = "Unknown job")
    )
)]
pub async fn errors_csv<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Query(query): Query<JobQuery>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let job = repository::get(&pool, query.uuid)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, JOB_NOT_FOUND))?;
    let errors = shown_errors(
        repository::errors(&pool, job.id, repository::MAX_REPORTED + 1)
            .await
            .map_err(internal)?,
    );
    let mut out = ::csv::WriterBuilder::new()
        .delimiter(b';')
        .from_writer(Vec::new());
    let head = [
        tr("Sor"),
        tr("Szint"),
        tr("Mező"),
        tr("Üzenet"),
        tr("Érték"),
    ];
    out.write_record(&head).map_err(internal)?;
    for e in errors {
        let level = if e.level == "warning" {
            tr("Figyelmeztetés")
        } else {
            tr("Hiba")
        };
        out.write_record([
            e.row_number.to_string(),
            level,
            spreadsheet_safe(&e.field.unwrap_or_default()),
            spreadsheet_safe(&e.message),
            spreadsheet_safe(&e.value.unwrap_or_default()),
        ])
        .map_err(internal)?;
    }
    let mut body = "\u{feff}".as_bytes().to_vec();
    body.extend(out.into_inner().map_err(internal)?);
    download(
        "text/csv; charset=utf-8",
        &format!("import-{}-errors.csv", job.target),
        body,
    )
}

/// `multipart/form-data`: `file`, `target`; optional `source_system`
/// (`import` or `odoo`), `source_name` (a label of the source: external
/// ids are kept per source), `template_id`, `separator`, `header`, `decimal`,
/// `dates`, `match_existing`, `create_accounts`.
#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct UploadForm {
    #[schema(format = Binary, value_type = String)]
    file: Vec<u8>,
    target: String,
    source_system: Option<String>,
    source_name: Option<String>,
    template_id: Option<Uuid>,
    separator: Option<String>,
    header: Option<bool>,
    decimal: Option<String>,
    dates: Option<String>,
    match_existing: Option<bool>,
    create_accounts: Option<bool>,
}

/// A cell of the report as a spreadsheet will not run it: a value from
/// the uploaded file that starts like a formula (`=`, `+`, `-`, `@`, a tab
/// or a carriage return) gets a leading `'` (OWASP, CSV injection).
pub fn spreadsheet_safe(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_string()
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn yes(text: &str) -> bool {
    matches!(text.trim(), "true" | "1" | "on" | "yes")
}

#[utoipa::path(
    post, path = "/api/data_import/upload", tag = "Data import",
    summary = "Upload a file for a target: read, previewed and mapped (not yet imported)",
    description = "CSV (UTF-8 or Windows-1252, `;` `,` tab or `|`), XLSX (the first sheet) or, for the target `ubl`, a UBL XML file or a ZIP of them. The mapping is suggested from the column names, or taken from a template. Nothing is imported until a test without errors and an execution.",
    request_body(content = UploadForm, content_type = "multipart/form-data"),
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "The new job", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, JobView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:create and the target's create and update"),
        (status = 413, description = "Larger than the limit"),
        (status = 422, description = "Unknown target, wrong or unreadable file, too many rows")
    )
)]
pub async fn upload<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    mut multipart: Multipart,
) -> HandlerResult {
    let (tenant, pool) = pool_of(&app, &claims)?;
    let config = app.config().migration().clone();
    let max_bytes = config.max_file_mb.max(1) * 1024 * 1024;
    let too_large = || {
        error(
            StatusCode::PAYLOAD_TOO_LARGE,
            &fill(FILE_TOO_LARGE, &[&config.max_file_mb.to_string()]),
        )
    };
    let id = Uuid::now_v7();
    let dir = source::company_dir(&config.upload_dir, tenant);
    tokio::fs::create_dir_all(&dir).await.map_err(internal)?;
    let part = source::job_path(&config.upload_dir, tenant, id, "part");
    let mut fields: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut file: Option<(String, u64, String, Vec<u8>)> = None;
    let result: Result<(), AppError> = async {
        while let Some(mut field) = multipart.next_field().await.map_err(|e| {
            if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                too_large()
            } else {
                unprocessable(FILE_UNREADABLE)
            }
        })? {
            let name = field.name().unwrap_or_default().to_string();
            if name == "file" {
                let file_name = obvia::tenant::purchase_invoices::service::clean_file_name(
                    field.file_name().unwrap_or("import"),
                );
                let mut out = tokio::fs::File::create(&part).await.map_err(internal)?;
                let mut size = 0u64;
                let mut hash = Sha256::new();
                let mut head = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|e| {
                    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                        too_large()
                    } else {
                        unprocessable(FILE_UNREADABLE)
                    }
                })? {
                    size += chunk.len() as u64;
                    if size > max_bytes {
                        return Err(too_large());
                    }
                    if head.len() < 512 {
                        head.extend_from_slice(&chunk[..chunk.len().min(512 - head.len())]);
                    }
                    hash.update(&chunk);
                    out.write_all(&chunk).await.map_err(internal)?;
                }
                out.flush().await.map_err(internal)?;
                file = Some((file_name, size, hex(&hash.finalize()), head));
            } else {
                let value = field
                    .text()
                    .await
                    .map_err(|_| unprocessable(FILE_UNREADABLE))?;
                fields.insert(name, value.chars().take(200).collect());
            }
        }
        Ok(())
    }
    .await;
    let cleanup = |path: &std::path::Path| {
        let _ = std::fs::remove_file(path);
    };
    if let Err(e) = result {
        cleanup(&part);
        return Err(e);
    }
    let Some((file_name, size, sha, head)) = file else {
        cleanup(&part);
        return Err(unprocessable(NO_FILE));
    };
    let outcome = prepare(
        &pool, &access, &config, tenant, id, &part, &fields, file_name, size, sha, &head,
    )
    .await;
    cleanup(&part);
    let job = match outcome {
        Ok(job) => job,
        Err(e) => {
            for ext in ["csv", "xml", "zip"] {
                cleanup(&source::job_path(&config.upload_dir, tenant, id, ext));
            }
            return Err(e);
        }
    };
    repository::insert(&pool, id, &job, claims.sub())
        .await
        .map_err(internal)?;
    let view = repository::get(&pool, id)
        .await
        .map_err(internal)?
        .ok_or_else(|| internal("job gone"))?;
    ok(app, StatusCode::CREATED, shown(view)).await
}

/// What reading a file found: the options (the separator detected), the
/// columns, the preview and the number of rows.
type ReadFile = (Options, Vec<String>, Vec<Vec<String>>, u64);

/// What a fetch from Odoo wrote: columns, preview, rows and file size.
type Written = (Vec<String>, Vec<Vec<String>>, i64, i64);

/// Reads the uploaded file into a new job: checks the target, stores the
/// file in its final form and suggests the mapping.
#[allow(clippy::too_many_arguments)]
async fn prepare(
    pool: &PgPool,
    access: &Access,
    config: &obvia::common::config::MigrationConfig,
    tenant: Uuid,
    id: Uuid,
    part: &std::path::Path,
    fields: &std::collections::HashMap<String, String>,
    file_name: String,
    size: u64,
    sha: String,
    head: &[u8],
) -> Result<NewJob, AppError> {
    let target = usable(
        pool,
        access,
        fields.get("target").map(String::as_str).unwrap_or_default(),
    )
    .await?;
    let source_system = fields
        .get("source_system")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "import".into());
    if source_system != "import" && source_system != "odoo" {
        return Err(unprocessable(UNKNOWN_SOURCE_SYSTEM));
    }
    // A label of the source: files of different sources never update
    // each other's records (an Odoo export: its `host/database`, as the
    // connection names it, to match a fetch of the same database).
    let source_name: String = fields
        .get("source_name")
        .map(|s| s.trim().to_lowercase().chars().take(100).collect())
        .unwrap_or_default();
    if size == 0 {
        return Err(unprocessable(FILE_EMPTY));
    }
    let format = Format::sniff(&file_name, head);
    match (target.tabular(), format) {
        (true, Format::Csv | Format::Xlsx) | (false, Format::Xml | Format::Zip) => {}
        (true, _) => return Err(unprocessable(WRONG_FORMAT)),
        (false, _) => return Err(unprocessable(UBL_FORMAT)),
    }
    let stored = source::job_path(&config.upload_dir, tenant, id, format.stored());
    let template = match fields
        .get("template_id")
        .and_then(|t| Uuid::parse_str(t.trim()).ok())
    {
        Some(tid) => Some(
            repository::template(pool, tid)
                .await
                .map_err(internal)?
                .filter(|t| t.target == target.key())
                .ok_or_else(|| unprocessable(TEMPLATE_NOT_FOUND))?,
        ),
        None => None,
    };
    let mut options: Options = template
        .as_ref()
        .and_then(|t| serde_json::from_value(t.options.clone()).ok())
        .unwrap_or_default();
    if let Some(v) = fields.get("separator").filter(|v| !v.is_empty()) {
        options.separator = v.clone();
    }
    if let Some(v) = fields.get("header") {
        options.header = yes(v);
    }
    if let Some(v) = fields.get("decimal").filter(|v| !v.is_empty()) {
        options.decimal = v.clone();
    }
    if let Some(v) = fields.get("dates") {
        options.dates =
            serde_json::from_value(json!(v)).map_err(|_| unprocessable(DATE_INVALID))?;
    }
    if let Some(v) = fields.get("match_existing") {
        options.match_existing = yes(v);
    }
    if let Some(v) = fields.get("create_accounts") {
        options.create_accounts = yes(v);
    }
    if source_system == "odoo" && !fields.contains_key("decimal") {
        // An Odoo CSV export: decimal point, ISO dates, comma.
        options.decimal = ".".into();
        options.dates = crate::values::DateOrder::Ymd;
    }
    let max_rows = config.max_rows;
    let max_bytes = config.max_file_mb.max(1) * 1024 * 1024;
    let part = part.to_path_buf();
    let job_stored = stored.clone();
    let separator_given =
        fields.get("separator").is_some_and(|s| !s.is_empty()) || template.is_some();
    let read = tokio::task::spawn_blocking(move || -> Result<ReadFile, &'static str> {
        match format {
            Format::Xml | Format::Zip => {
                std::fs::rename(&part, &job_stored).map_err(|_| FILE_UNREADABLE)?;
                let docs = runner::ubl_documents(&job_stored, format)?;
                Ok((options, Vec::new(), Vec::new(), docs.len as u64))
            }
            Format::Xlsx => {
                source::xlsx::to_csv(&part, &job_stored, max_rows + 1, max_bytes)?;
                options.separator = ",".into();
                let scan = source::csv::scan(&job_stored, b',', options.header, 5, max_rows)?;
                Ok((options, scan.columns, scan.preview, scan.rows))
            }
            Format::Csv => {
                std::fs::rename(&part, &job_stored).map_err(|_| FILE_UNREADABLE)?;
                if !separator_given {
                    let first =
                        source::csv::first_line(&job_stored).map_err(|_| FILE_UNREADABLE)?;
                    options.separator = (source::csv::detect_separator(&first) as char).to_string();
                }
                let separator = options.separator_byte().map_err(|_| SEPARATOR_INVALID)?;
                let scan = source::csv::scan(&job_stored, separator, options.header, 5, max_rows)?;
                Ok((options, scan.columns, scan.preview, scan.rows))
            }
        }
    })
    .await
    .map_err(internal)?;
    let (options, columns, preview, rows) = read.map_err(unprocessable)?;
    if rows > max_rows {
        return Err(unprocessable(TOO_MANY_ROWS));
    }
    let mapping: Mapping = match &template {
        Some(t) => {
            let saved: Mapping = serde_json::from_value(t.mapping.clone()).unwrap_or_default();
            saved
                .into_iter()
                .filter(|(_, c)| *c < columns.len())
                .collect()
        }
        None if target.tabular() => mapping::suggest(target, &columns),
        None => Mapping::new(),
    };
    Ok(NewJob {
        target: target.key().into(),
        source: "file",
        source_system,
        source_name,
        status: "uploaded",
        file_name,
        file_format: format.key().into(),
        file_size: size as i64,
        file_sha256: Some(sha),
        options,
        columns,
        preview,
        row_count: Some(rows as i64),
        mapping,
        odoo_connection_id: None,
        odoo_model: None,
    })
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MappingInput {
    pub uuid: Uuid,
    /// Field key to column index.
    #[schema(value_type = Object)]
    pub mapping: Mapping,
    pub options: Option<Options>,
}

#[utoipa::path(
    put, path = "/api/data_import/mapping", tag = "Data import",
    summary = "Change the mapping (and reading options) of a job; it must be tested again",
    request_body = MappingInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The job", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, JobView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:create"),
        (status = 404, description = "Unknown job"),
        (status = 409, description = "The job runs or is done"),
        (status = 422, description = "Unknown field or column")
    )
)]
pub async fn set_mapping<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<MappingInput>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let job = repository::get(&pool, input.uuid)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, JOB_NOT_FOUND))?;
    let target = Target::parse(&job.target).ok_or_else(|| unprocessable(UNKNOWN_TARGET))?;
    let problems = mapping::check(target, job.column_count(), &input.mapping);
    if let Some(p) = problems.iter().find(|p| {
        p.message.starts_with(&UNKNOWN_FIELD[..10]) || p.message.starts_with(&UNKNOWN_COLUMN[..10])
    }) {
        return Err(unprocessable(&p.message));
    }
    let mut options = input.options.unwrap_or_else(|| job.options());
    if job.file_format == "xlsx" {
        options.separator = ",".into();
    }
    options
        .separator_byte()
        .map_err(|p| unprocessable(&p.message))?;
    if !repository::set_mapping(&pool, job.id, &input.mapping, &options)
        .await
        .map_err(internal)?
    {
        return Err(error(StatusCode::CONFLICT, JOB_STATE));
    }
    let view = repository::get(&pool, job.id)
        .await
        .map_err(internal)?
        .ok_or_else(|| internal("job gone"))?;
    ok(app, StatusCode::OK, shown(view)).await
}

async fn start_run<A: AppStateInterface>(
    app: Arc<A>,
    claims: Claims,
    access: Access,
    id: Uuid,
    execute: bool,
) -> HandlerResult {
    let (tenant, pool) = pool_of(&app, &claims)?;
    let config = app.config().migration().clone();
    repository::clean_up(&pool, &config.upload_dir, tenant, config.keep_days)
        .await
        .map_err(internal)?;
    let job = repository::get(&pool, id)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, JOB_NOT_FOUND))?;
    usable(&pool, &access, &job.target).await?;
    match repository::start(&pool, id, execute, claims.sub())
        .await
        .map_err(internal)?
    {
        Start::Started => {}
        Start::Busy => return Err(error(StatusCode::CONFLICT, JOB_RUNNING)),
        Start::WrongState if execute => return Err(error(StatusCode::CONFLICT, NOT_TESTED)),
        Start::WrongState => return Err(error(StatusCode::CONFLICT, JOB_STATE)),
    }
    tokio::spawn(runner::run(
        pool.clone(),
        settings(&app, tenant),
        id,
        execute,
        claims.sub(),
    ));
    let view = repository::get(&pool, id)
        .await
        .map_err(internal)?
        .ok_or_else(|| internal("job gone"))?;
    ok(app, StatusCode::ACCEPTED, shown(view)).await
}

#[utoipa::path(
    post, path = "/api/data_import/test", tag = "Data import",
    summary = "Test a job in the background: every row is checked and imported in a transaction that is rolled back",
    request_body = JobQuery,
    security(("bearer_auth" = [])),
    responses(
        (status = 202, description = "Started; follow it with get", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, JobView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:create and the target's create and update"),
        (status = 404, description = "Unknown job"),
        (status = 409, description = "Another import runs, or the job is done")
    )
)]
pub async fn test<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    axum::Json(input): axum::Json<JobQuery>,
) -> HandlerResult {
    start_run(app, claims, access, input.uuid, false).await
}

#[utoipa::path(
    post, path = "/api/data_import/execute", tag = "Data import",
    summary = "Execute a tested job in the background: all rows or none",
    request_body = JobQuery,
    security(("bearer_auth" = [])),
    responses(
        (status = 202, description = "Started; follow it with get", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, JobView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:post and the target's create and update"),
        (status = 404, description = "Unknown job"),
        (status = 409, description = "Not tested without errors, or another import runs")
    )
)]
pub async fn execute<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    axum::Json(input): axum::Json<JobQuery>,
) -> HandlerResult {
    start_run(app, claims, access, input.uuid, true).await
}

#[utoipa::path(
    post, path = "/api/data_import/delete", tag = "Data import",
    summary = "Delete a job with its file and report (the imported records stay)",
    request_body = JobQuery,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Deleted>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:delete"),
        (status = 409, description = "Unknown, or it runs")
    )
)]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<JobQuery>,
) -> HandlerResult {
    let (tenant, pool) = pool_of(&app, &claims)?;
    let dir = app.config().migration().upload_dir.clone();
    if !repository::delete(&pool, &dir, tenant, input.uuid, claims.sub())
        .await
        .map_err(internal)?
    {
        return Err(error(StatusCode::CONFLICT, JOB_STATE));
    }
    ok(app, StatusCode::OK, Deleted { id: input.uuid }).await
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Deleted {
    pub id: Uuid,
}

// --- Templates ---

#[utoipa::path(
    get, path = "/api/data_import/templates", tag = "Data import",
    summary = "The saved mappings of a target",
    params(TargetQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Templates", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<TemplateView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view")
    )
)]
pub async fn templates<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Query(query): Query<TargetQuery>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let list = repository::templates(&pool, &query.target)
        .await
        .map_err(internal)?;
    ok(app, StatusCode::OK, list).await
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TemplateInput {
    /// Takes the mapping and options of this job.
    pub job_id: Uuid,
    pub name: String,
}

#[utoipa::path(
    post, path = "/api/data_import/templates/save", tag = "Data import",
    summary = "Save the mapping of a job as a template (the same name replaces it)",
    request_body = TemplateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Saved", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, TemplateView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:create"),
        (status = 404, description = "Unknown job"),
        (status = 422, description = "No name")
    )
)]
pub async fn save_template<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<TemplateInput>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(unprocessable(NAME_REQUIRED));
    }
    let job = repository::get(&pool, input.job_id)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, JOB_NOT_FOUND))?;
    let id = repository::save_template(
        &pool,
        &job.target,
        name,
        &job.mapping(),
        &job.options(),
        claims.sub(),
    )
    .await
    .map_err(internal)?;
    let saved = repository::template(&pool, id)
        .await
        .map_err(internal)?
        .ok_or_else(|| internal("template gone"))?;
    ok(app, StatusCode::CREATED, saved).await
}

#[utoipa::path(
    post, path = "/api/data_import/templates/delete", tag = "Data import",
    summary = "Delete a template",
    request_body = JobQuery,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Deleted>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:delete"),
        (status = 404, description = "Unknown template")
    )
)]
pub async fn delete_template<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<JobQuery>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    if !repository::delete_template(&pool, input.uuid)
        .await
        .map_err(internal)?
    {
        return Err(error(StatusCode::NOT_FOUND, TEMPLATE_NOT_FOUND));
    }
    ok(app, StatusCode::OK, Deleted { id: input.uuid }).await
}

// --- Odoo ---

#[utoipa::path(
    get, path = "/api/data_import/odoo/connections", tag = "Data import",
    summary = "The Odoo connections (never their API keys)",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Connections", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<odoo::ConnectionView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:view")
    )
)]
pub async fn connections<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let list = odoo::list(&pool).await.map_err(internal)?;
    ok(app, StatusCode::OK, list).await
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ConnectionInput {
    pub id: Option<Uuid>,
    pub name: String,
    /// `https://example.odoo.com`
    pub url: String,
    pub database: String,
    pub login: String,
    /// Required for a new connection; empty keeps the key.
    #[serde(default)]
    pub api_key: String,
}

#[utoipa::path(
    post, path = "/api/data_import/odoo/connections/save", tag = "Data import",
    summary = "Save an Odoo connection; the API key is sealed and never shown again",
    request_body = ConnectionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Saved", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, odoo::ConnectionView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:administer"),
        (status = 422, description = "Missing value, URL refused or name taken")
    )
)]
pub async fn save_connection<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<ConnectionInput>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let allow_local = app.config().migration().allow_local_odoo;
    for (field, value) in [
        ("name", &input.name),
        ("url", &input.url),
        ("database", &input.database),
        ("login", &input.login),
    ] {
        if value.trim().is_empty() || value.chars().count() > 500 {
            return Err(AppError::new(
                tracing::Level::INFO,
                StatusCode::UNPROCESSABLE_ENTITY,
                AppErrorVisibility::UserFacing,
                json!({ "message": REQUIRED, "fields": { field: REQUIRED } }),
            ));
        }
    }
    if input.id.is_none() && input.api_key.trim().is_empty() {
        return Err(unprocessable(API_KEY_REQUIRED));
    }
    let url = input.url.trim().trim_end_matches('/');
    if obvia::common::net_guard::check_url(url, allow_local).is_err() {
        return Err(unprocessable(&fill(ODOO_URL_REFUSED, &[url])));
    }
    let saved = odoo::save(
        &pool,
        &odoo::SaveConnection {
            id: input.id,
            name: input.name.clone(),
            url: url.to_string(),
            database: input.database.clone(),
            login: input.login.clone(),
            api_key: input.api_key.clone(),
        },
        claims.sub(),
    )
    .await
    .map_err(internal)?;
    let id = match saved {
        Ok(id) => id,
        Err(CONNECTION_NOT_FOUND) => {
            return Err(error(StatusCode::NOT_FOUND, CONNECTION_NOT_FOUND));
        }
        Err(message) => return Err(unprocessable(message)),
    };
    repository::audit(
        &pool,
        claims.sub(),
        json!({ "connection": id, "action": if input.id.is_some() { "connection_changed" } else { "connection_created" },
                "url": url, "database": input.database.trim(), "key_changed": !input.api_key.trim().is_empty() }),
    )
    .await
    .map_err(internal)?;
    let view = odoo::list(&pool)
        .await
        .map_err(internal)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| internal("connection gone"))?;
    ok(app, StatusCode::OK, view).await
}

#[utoipa::path(
    post, path = "/api/data_import/odoo/connections/delete", tag = "Data import",
    summary = "Delete an Odoo connection (its key is wiped)",
    request_body = JobQuery,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Deleted>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:administer"),
        (status = 404, description = "Unknown connection")
    )
)]
pub async fn delete_connection<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<JobQuery>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    if !odoo::delete(&pool, input.uuid).await.map_err(internal)? {
        return Err(error(StatusCode::NOT_FOUND, CONNECTION_NOT_FOUND));
    }
    repository::audit(
        &pool,
        claims.sub(),
        json!({ "connection": input.uuid, "action": "connection_deleted" }),
    )
    .await
    .map_err(internal)?;
    ok(app, StatusCode::OK, Deleted { id: input.uuid }).await
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CheckResult {
    pub ok: bool,
    /// The Odoo version, or why not.
    pub message: String,
}

#[utoipa::path(
    post, path = "/api/data_import/odoo/connections/check", tag = "Data import",
    summary = "Log in to Odoo with a connection and read its version",
    request_body = JobQuery,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The outcome", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, CheckResult>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:administer"),
        (status = 404, description = "Unknown connection")
    )
)]
pub async fn check_connection<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Json(input): axum::Json<JobQuery>,
) -> HandlerResult {
    let (_, pool) = pool_of(&app, &claims)?;
    let config = app.config().migration().clone();
    let connection = odoo::open(&pool, input.uuid)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, CONNECTION_NOT_FOUND))?;
    let result = match OdooClient::connect(
        &connection.url,
        &connection.database,
        &connection.login,
        &connection.api_key,
        config.odoo_timeout_secs,
        config.allow_local_odoo,
    )
    .await
    {
        Ok(client) => CheckResult {
            ok: true,
            message: format!("Odoo {}", client.version),
        },
        Err(e) => CheckResult {
            ok: false,
            message: e,
        },
    };
    odoo::checked(&pool, connection.id, &result.message)
        .await
        .map_err(internal)?;
    ok(
        app,
        StatusCode::OK,
        CheckResult {
            ok: result.ok,
            message: tr(&result.message),
        },
    )
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FetchInput {
    pub connection_id: Uuid,
    pub target: String,
}

#[utoipa::path(
    post, path = "/api/data_import/odoo/fetch", tag = "Data import",
    summary = "Read a target from Odoo in the background into a new job (then test and execute it as a file)",
    request_body = FetchInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 202, description = "Started; follow it with get", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, JobView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_import:create and the target's create and update"),
        (status = 404, description = "Unknown connection"),
        (status = 422, description = "The target cannot come from Odoo")
    )
)]
pub async fn fetch_odoo<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<Access>,
    axum::Json(input): axum::Json<FetchInput>,
) -> HandlerResult {
    let (tenant, pool) = pool_of(&app, &claims)?;
    let config = app.config().migration().clone();
    let target = usable(&pool, &access, &input.target).await?;
    if !target.from_odoo() {
        return Err(unprocessable(NOT_FROM_ODOO));
    }
    let connection = odoo::open(&pool, input.connection_id)
        .await
        .map_err(internal)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, CONNECTION_NOT_FOUND))?;
    let id = Uuid::now_v7();
    let job = NewJob {
        target: target.key().into(),
        source: "odoo",
        source_system: "odoo".into(),
        source_name: odoo::source_name(&connection.url, &connection.database),
        status: "fetching",
        file_name: format!("odoo-{}.csv", target.source_model()),
        file_format: "csv".into(),
        file_size: 0,
        file_sha256: None,
        options: Options {
            separator: ",".into(),
            decimal: ".".into(),
            dates: crate::values::DateOrder::Ymd,
            ..Options::default()
        },
        columns: Vec::new(),
        preview: Vec::new(),
        row_count: None,
        mapping: Mapping::new(),
        odoo_connection_id: Some(connection.id),
        odoo_model: Some(target.source_model().into()),
    };
    repository::insert(&pool, id, &job, claims.sub())
        .await
        .map_err(internal)?;
    let opening_date: Option<chrono::NaiveDate> =
        sqlx::query_scalar("SELECT min(start_date) FROM accounting_fiscal_years")
            .fetch_one(&*pool)
            .await
            .map_err(internal)?;
    tokio::spawn(fetch_into_job(
        pool.clone(),
        config,
        tenant,
        id,
        connection,
        target,
        opening_date,
    ));
    let view = repository::get(&pool, id)
        .await
        .map_err(internal)?
        .ok_or_else(|| internal("job gone"))?;
    ok(app, StatusCode::ACCEPTED, shown(view)).await
}

/// Reads a target from Odoo into the file of a `fetching` job, then marks
/// it uploaded (mapped one to one) or failed.
pub async fn fetch_into_job(
    pool: Arc<PgPool>,
    config: obvia::common::config::MigrationConfig,
    tenant: Uuid,
    id: Uuid,
    connection: odoo::Connection,
    target: Target,
    opening_date: Option<chrono::NaiveDate>,
) {
    // A fetch of a large database takes a while: the heartbeat keeps the
    // hourly clean-up from taking it for interrupted.
    let beat = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut timer = tokio::time::interval(runner::HEARTBEAT);
            loop {
                timer.tick().await;
                if let Err(e) = repository::heartbeat(&pool, id).await {
                    tracing::warn!(job = %id, "fetch heartbeat not written: {e}");
                }
            }
        })
    };
    let outcome: Result<Written, String> = async {
        let client = OdooClient::connect(
            &connection.url,
            &connection.database,
            &connection.login,
            &connection.api_key,
            config.odoo_timeout_secs,
            config.allow_local_odoo,
        )
        .await?;
        let fetched = fetch::fetch(&client, target, config.max_rows, opening_date).await?;
        if fetched.rows.len() as u64 > config.max_rows {
            return Err(TOO_MANY_ROWS.to_string());
        }
        let path = source::job_path(&config.upload_dir, tenant, id, "csv");
        let columns = fetched.columns.clone();
        let rows = fetched.rows.len() as i64;
        let preview: Vec<Vec<String>> = fetched.rows.iter().take(5).cloned().collect();
        let size = tokio::task::spawn_blocking(move || -> std::io::Result<u64> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut writer = source::csv::Writer::create(&path)?;
            writer.row(fetched.columns.iter())?;
            for row in &fetched.rows {
                writer.row(row.iter())?;
            }
            writer.finish()?;
            Ok(std::fs::metadata(&path)?.len())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        Ok((columns, preview, rows, size as i64))
    }
    .await;
    beat.abort();
    let written = match outcome {
        Ok((columns, preview, rows, size)) => {
            match repository::fetched(&pool, id, &columns, &preview, rows, size).await {
                // The job was given up meanwhile (or deleted): its file
                // is an orphan.
                Ok(false) => {
                    let _ = std::fs::remove_file(source::job_path(
                        &config.upload_dir,
                        tenant,
                        id,
                        "csv",
                    ));
                    Ok(())
                }
                other => other.map(|_| ()),
            }
        }
        Err(e) => repository::fetch_failed(&pool, id, &e).await,
    };
    if let Err(e) = written {
        tracing::error!(%tenant, job = %id, "odoo fetch outcome not written: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_cells_never_start_a_formula() {
        assert_eq!(spreadsheet_safe("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(spreadsheet_safe("+32 9"), "'+32 9");
        assert_eq!(spreadsheet_safe("-1"), "'-1");
        assert_eq!(spreadsheet_safe("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(spreadsheet_safe("\tx"), "'\tx");
        assert_eq!(spreadsheet_safe("\rx"), "'\rx");
        assert_eq!(spreadsheet_safe("Proef BV"), "Proef BV");
        assert_eq!(spreadsheet_safe(""), "");
    }
}
