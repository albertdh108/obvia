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

//! A test or an execution of a job, in the background (Odoo: the Test and
//! Import buttons of base_import). The whole job runs in one transaction;
//! each row in a savepoint, so a bad row is reported and the next rows
//! are still checked. A test always rolls back. An execution commits only
//! when no row failed: all or nothing.

use crate::mapping;
use crate::messages::{
    FILE_GONE, FILE_UNREADABLE, NOTHING_IMPORTED, TOO_MANY_ERRORS, ZIP_WITHOUT_XML,
};
use crate::repository::{self, JobView, MAX_REPORTED};
use crate::source::{self, Format};
use crate::targets::{self, Ctx, Outcome, Problem, Row, Target, fill};
use serde_json::json;
use sqlx::PgPool;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const HEARTBEAT: Duration = Duration::from_secs(30);
/// Report lines are written in batches.
const BATCH: usize = 500;
/// The largest XML file read from a ZIP.
const MAX_XML: u64 = 20 * 1024 * 1024;

/// The counts of a run.
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize)]
pub struct Summary {
    pub rows: u64,
    pub created: u64,
    pub updated: u64,
    pub unchanged: u64,
    /// Rows with an error, plus 1 for an error of the file as a whole.
    pub errors: u64,
    pub warnings: u64,
    /// Whether the changes were kept.
    pub committed: bool,
}

/// The XML documents of a UBL job: the file itself, or each `.xml` of a
/// ZIP, with their names.
pub fn ubl_documents(path: &Path, format: Format) -> Result<Vec<(String, String)>, &'static str> {
    match format {
        Format::Xml => {
            let bytes = std::fs::read(path).map_err(|_| FILE_GONE)?;
            Ok(vec![(
                String::new(),
                String::from_utf8_lossy(&bytes).into_owned(),
            )])
        }
        Format::Zip => {
            let file = std::fs::File::open(path).map_err(|_| FILE_GONE)?;
            let mut archive = zip::ZipArchive::new(file).map_err(|_| FILE_UNREADABLE)?;
            let mut out = Vec::new();
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(|_| FILE_UNREADABLE)?;
                let name = entry.name().map(|n| n.to_string()).unwrap_or_default();
                if !entry.is_file()
                    || !name.to_ascii_lowercase().ends_with(".xml")
                    || name.starts_with("__MACOSX")
                {
                    continue;
                }
                let mut text = String::new();
                (&mut entry)
                    .take(MAX_XML)
                    .read_to_string(&mut text)
                    .map_err(|_| FILE_UNREADABLE)?;
                out.push((name, text));
            }
            if out.is_empty() {
                return Err(ZIP_WITHOUT_XML);
            }
            Ok(out)
        }
        _ => Err(FILE_UNREADABLE),
    }
}

/// The rows of a job's file, one by one.
enum Feed {
    Csv(Target, mapping::Mapping, source::csv::Rows),
    Ubl(std::vec::IntoIter<(String, String)>, usize),
}

impl Feed {
    fn open(job: &JobView, target: Target, path: &Path) -> Result<Self, Problem> {
        let format = Format::parse(&job.file_format).unwrap_or(Format::Csv);
        if target.tabular() {
            let options = job.options();
            let separator = if format == Format::Xlsx {
                b','
            } else {
                options.separator_byte()?
            };
            let rows = source::csv::rows(path, separator, options.header)
                .map_err(|_| Problem::error(None, FILE_GONE))?;
            Ok(Feed::Csv(target, job.mapping(), rows))
        } else {
            let docs = ubl_documents(path, format).map_err(|m| Problem::error(None, m))?;
            Ok(Feed::Ubl(docs.into_iter(), 0))
        }
    }

    fn next(&mut self) -> Option<Result<Row, Problem>> {
        match self {
            Feed::Csv(target, mapping, rows) => rows.next().map(|r| {
                r.map(|(number, record)| mapping::apply(*target, mapping, number, &record))
                    .map_err(|m| Problem::error(None, m))
            }),
            Feed::Ubl(docs, number) => docs.next().map(|(name, xml)| {
                *number += 1;
                let mut row = Row {
                    number: *number,
                    ..Row::default()
                };
                row.values.insert("file", name);
                row.values.insert("xml", xml);
                Ok(row)
            }),
        }
    }
}

/// What a run needs from the server.
#[derive(Debug, Clone)]
pub struct RunSettings {
    pub upload_dir: String,
    pub tenant: Uuid,
}

/// Runs a test or an execution that `repository::start` marked, and
/// records its outcome; also when it panics.
pub async fn run(pool: Arc<PgPool>, settings: RunSettings, job: Uuid, execute: bool, actor: Uuid) {
    let beat = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut timer = tokio::time::interval(HEARTBEAT);
            loop {
                timer.tick().await;
                if let Err(e) = repository::heartbeat(&pool, job).await {
                    tracing::warn!(%job, "import heartbeat not written: {e}");
                }
            }
        })
    };
    let work = tokio::spawn(run_inner(
        pool.clone(),
        settings.clone(),
        job,
        execute,
        actor,
    ));
    let result = work.await;
    beat.abort();
    let failure = match result {
        Ok(Ok(())) => return,
        Ok(Err(e)) => e,
        Err(e) => format!("{e}"),
    };
    tracing::error!(tenant = %settings.tenant, %job, "data import failed: {failure}");
    let status = if execute { "failed" } else { "invalid" };
    let summary = json!(Summary::default());
    if let Err(e) = repository::finish(
        &pool,
        job,
        status,
        &summary,
        1,
        Some(&failure.chars().take(1000).collect::<String>()),
    )
    .await
    {
        tracing::error!(%job, "import outcome not written: {e}");
    }
    if execute {
        let _ = repository::audit(
            &pool,
            actor,
            json!({ "job": job, "action": "rolled_back", "error": failure }),
        )
        .await;
    }
}

async fn run_inner(
    pool: Arc<PgPool>,
    settings: RunSettings,
    id: Uuid,
    execute: bool,
    actor: Uuid,
) -> Result<(), String> {
    let job = repository::get(&pool, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("job gone")?;
    let target = Target::parse(&job.target).ok_or("unknown target")?;
    repository::clear_errors(&pool, id)
        .await
        .map_err(|e| e.to_string())?;
    if execute {
        repository::audit(
            &pool,
            actor,
            json!({ "job": id, "action": "execute", "target": job.target, "file": job.file_name }),
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    let format = Format::parse(&job.file_format).unwrap_or(Format::Csv);
    let path: PathBuf =
        source::job_path(&settings.upload_dir, settings.tenant, id, format.stored());
    let mut summary = Summary::default();
    let mut report: Vec<(usize, Problem)> = Vec::new();
    let mut reported: i64 = 0;
    let mut failed_rows: u64 = 0;

    let flush = |report: &mut Vec<(usize, Problem)>, reported: &mut i64| {
        let batch: Vec<(usize, Problem)> = std::mem::take(report);
        let keep = (MAX_REPORTED - *reported).max(0) as usize;
        *reported += batch.len() as i64;
        let pool = pool.clone();
        async move {
            let batch: Vec<_> = batch.into_iter().take(keep).collect();
            repository::add_errors(&pool, id, &batch).await
        }
    };

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("SELECT set_config('obvia.actor_user_id', $1, true)")
        .bind(actor.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let options = job.options();
    let country = obvia::countries::company_country(&mut tx)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| "BE".into());
    let ctx = Ctx {
        job: id,
        user: actor,
        source_system: job.source_system.clone(),
        target,
        decimal: if job.source == "odoo" {
            '.'
        } else {
            options.decimal_char()
        },
        dates: if job.source == "odoo" {
            crate::values::DateOrder::Ymd
        } else {
            options.dates
        },
        excel_dates: format == Format::Xlsx,
        match_existing: options.match_existing,
        create_accounts: options.create_accounts,
        country,
    };

    let mut file_problem: Option<Problem> = None;
    if !path.exists() {
        file_problem = Some(Problem::error(None, FILE_GONE));
    } else if target.tabular() {
        let problems = mapping::check(target, job.column_count(), &job.mapping());
        if !problems.is_empty() {
            report.extend(problems.into_iter().map(|p| (0, p)));
            summary.errors += 1;
        }
    }
    if file_problem.is_none() && summary.errors == 0 {
        match (
            Feed::open(&job, target, &path),
            targets::importer(&mut tx, &ctx).await,
        ) {
            (Err(p), _) | (_, Err(p)) => file_problem = Some(p),
            (Ok(mut feed), Ok(mut importer)) => {
                while let Some(next) = feed.next() {
                    let row = match next {
                        Ok(row) => row,
                        Err(p) => {
                            file_problem = Some(p);
                            break;
                        }
                    };
                    summary.rows += 1;
                    sqlx::query("SAVEPOINT import_row")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                    match importer.row(&mut tx, &ctx, &row).await {
                        Ok(done) => {
                            sqlx::query("RELEASE SAVEPOINT import_row")
                                .execute(&mut *tx)
                                .await
                                .map_err(|e| e.to_string())?;
                            match done.outcome {
                                Outcome::Created => summary.created += 1,
                                Outcome::Updated => summary.updated += 1,
                                Outcome::Unchanged => summary.unchanged += 1,
                            }
                            summary.warnings += done.warnings.len() as u64;
                            report.extend(done.warnings.into_iter().map(|p| (row.number, p)));
                        }
                        Err(problems) => {
                            sqlx::query("ROLLBACK TO SAVEPOINT import_row")
                                .execute(&mut *tx)
                                .await
                                .map_err(|e| e.to_string())?;
                            failed_rows += 1;
                            report.extend(problems.into_iter().map(|p| (row.number, p)));
                        }
                    }
                    if report.len() >= BATCH {
                        flush(&mut report, &mut reported)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                }
                if file_problem.is_none() {
                    match importer.finish(&mut tx, &ctx).await {
                        Ok(warnings) => {
                            summary.warnings += warnings.len() as u64;
                            report.extend(warnings.into_iter().map(|p| (0, p)));
                        }
                        Err(problems) => {
                            summary.errors += 1;
                            report.extend(problems.into_iter().map(|p| (0, p)));
                        }
                    }
                }
            }
        }
    }
    if let Some(p) = file_problem {
        summary.errors += 1;
        report.push((0, p));
    }
    summary.errors += failed_rows;
    let errors = summary.errors;
    if reported + report.len() as i64 > MAX_REPORTED {
        report.truncate((MAX_REPORTED - reported).max(0) as usize);
        report.push((
            0,
            Problem::warning(None, fill(TOO_MANY_ERRORS, &[&MAX_REPORTED.to_string()])),
        ));
    }
    // The last lines of the report, kept also when the transaction goes.
    let last: Vec<(usize, Problem)> = std::mem::take(&mut report);
    repository::add_errors(&pool, id, &last)
        .await
        .map_err(|e| e.to_string())?;

    if execute && errors == 0 {
        tx.commit().await.map_err(|e| e.to_string())?;
        summary.committed = true;
        repository::finish(&pool, id, "done", &json!(summary), 0, None)
            .await
            .map_err(|e| e.to_string())?;
        repository::audit(
            &pool,
            actor,
            json!({ "job": id, "action": "done", "target": job.target, "summary": summary }),
        )
        .await
        .map_err(|e| e.to_string())?;
        repository::file_done(&pool, &settings.upload_dir, settings.tenant, id)
            .await
            .map_err(|e| e.to_string())?;
    } else {
        tx.rollback().await.map_err(|e| e.to_string())?;
        let (status, error) = match (execute, errors) {
            (true, _) => ("failed", Some(NOTHING_IMPORTED)),
            (false, 0) => ("tested", None),
            (false, _) => ("invalid", None),
        };
        repository::finish(&pool, id, status, &json!(summary), errors as i64, error)
            .await
            .map_err(|e| e.to_string())?;
        if execute {
            repository::audit(&pool, actor, json!({ "job": id, "action": "rolled_back", "target": job.target, "summary": summary }))
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
