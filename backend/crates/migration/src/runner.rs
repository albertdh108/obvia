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
    AFTER_COMMIT, FILE_GONE, FILE_UNREADABLE, NOTHING_IMPORTED, TOO_MANY_ERRORS, ZIP_TOO_LARGE,
    ZIP_TOO_MANY, ZIP_WITHOUT_XML,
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

pub const HEARTBEAT: Duration = Duration::from_secs(30);
/// Report lines are written in batches.
const BATCH: usize = 500;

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

/// The most XML documents in one ZIP.
pub const MAX_ZIP_ENTRIES: usize = 1000;
/// The most bytes of one XML document.
pub const MAX_XML: u64 = 20 * 1024 * 1024;
/// The most bytes all XML documents of a ZIP may have once unpacked.
pub const MAX_ZIP_TOTAL: u64 = 200 * 1024 * 1024;

fn is_document(name: &str, file: bool) -> bool {
    file && name.to_ascii_lowercase().ends_with(".xml") && !name.starts_with("__MACOSX")
}

/// The XML documents of a UBL job, one by one: the file itself, or each
/// `.xml` of a ZIP. A ZIP bomb is refused, never cut: more than
/// `MAX_ZIP_ENTRIES` entries, a document over `MAX_XML` or all together
/// over `MAX_ZIP_TOTAL` (as the ZIP declares them, checked when it is
/// opened, at the upload and at the run; and as they unpack).
pub struct UblDocs {
    source: Docs,
    /// The number of documents.
    pub len: usize,
    total: u64,
}

enum Docs {
    Single(Option<PathBuf>),
    Zip(zip::ZipArchive<std::fs::File>, std::vec::IntoIter<usize>),
}

pub fn ubl_documents(path: &Path, format: Format) -> Result<UblDocs, &'static str> {
    match format {
        Format::Xml => {
            let size = std::fs::metadata(path).map_err(|_| FILE_GONE)?.len();
            if size > MAX_XML {
                return Err(ZIP_TOO_LARGE);
            }
            Ok(UblDocs {
                source: Docs::Single(Some(path.to_path_buf())),
                len: 1,
                total: 0,
            })
        }
        Format::Zip => {
            let file = std::fs::File::open(path).map_err(|_| FILE_GONE)?;
            let mut archive = zip::ZipArchive::new(file).map_err(|_| FILE_UNREADABLE)?;
            if archive.len() > MAX_ZIP_ENTRIES {
                return Err(ZIP_TOO_MANY);
            }
            let mut indexes = Vec::new();
            let mut declared = 0u64;
            for i in 0..archive.len() {
                let entry = archive.by_index_raw(i).map_err(|_| FILE_UNREADABLE)?;
                let name = entry.name().map(|n| n.to_string()).unwrap_or_default();
                if !is_document(&name, entry.is_file()) {
                    continue;
                }
                if entry.size() > MAX_XML {
                    return Err(ZIP_TOO_LARGE);
                }
                declared += entry.size();
                if declared > MAX_ZIP_TOTAL {
                    return Err(ZIP_TOO_LARGE);
                }
                indexes.push(i);
            }
            if indexes.is_empty() {
                return Err(ZIP_WITHOUT_XML);
            }
            Ok(UblDocs {
                len: indexes.len(),
                source: Docs::Zip(archive, indexes.into_iter()),
                total: 0,
            })
        }
        _ => Err(FILE_UNREADABLE),
    }
}

impl Iterator for UblDocs {
    type Item = Result<(String, String), &'static str>;

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.source {
            Docs::Single(path) => path.take().map(|path| {
                let bytes = std::fs::read(path).map_err(|_| FILE_GONE)?;
                Ok((String::new(), String::from_utf8_lossy(&bytes).into_owned()))
            }),
            Docs::Zip(archive, indexes) => {
                let i = indexes.next()?;
                let mut read = || -> Result<(String, String), &'static str> {
                    let entry = archive.by_index(i).map_err(|_| FILE_UNREADABLE)?;
                    let name = entry.name().map(|n| n.to_string()).unwrap_or_default();
                    // The declared size may lie: read one byte past the limit.
                    let mut bytes = Vec::new();
                    entry
                        .take(MAX_XML + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|_| FILE_UNREADABLE)?;
                    if bytes.len() as u64 > MAX_XML {
                        return Err(ZIP_TOO_LARGE);
                    }
                    self.total += bytes.len() as u64;
                    if self.total > MAX_ZIP_TOTAL {
                        return Err(ZIP_TOO_LARGE);
                    }
                    Ok((name, String::from_utf8_lossy(&bytes).into_owned()))
                };
                Some(read())
            }
        }
    }
}

/// The rows of a job's file, one by one.
enum Feed {
    Csv(Target, mapping::Mapping, source::csv::Rows),
    Ubl(UblDocs, usize),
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
            Ok(Feed::Ubl(docs, 0))
        }
    }

    fn next(&mut self) -> Option<Result<Row, Problem>> {
        match self {
            Feed::Csv(target, mapping, rows) => rows.next().map(|r| {
                r.map(|(number, record)| mapping::apply(*target, mapping, number, &record))
                    .map_err(|m| Problem::error(None, m))
            }),
            Feed::Ubl(docs, number) => docs.next().map(|doc| {
                let (name, xml) = doc.map_err(|m| Problem::error(None, m))?;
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

/// What one pass over the file found, its transaction still open.
struct Pass<'c> {
    tx: sqlx::Transaction<'c, sqlx::Postgres>,
    summary: Summary,
    /// The report lines not yet written.
    report: Vec<(usize, Problem)>,
    reported: i64,
    /// A row failed in a pass without savepoints: run it again with them.
    again: bool,
}

/// One pass over the file in a new transaction. Without `savepoints` the
/// rows run straight in the transaction and the pass stops at the first
/// row that fails (`again`); with them, each row runs in its own
/// savepoint, so a bad row is rolled back and the next rows are still
/// checked.
#[allow(clippy::too_many_arguments)]
async fn pass<'c>(
    pool: &'c PgPool,
    job: &JobView,
    target: Target,
    path: &Path,
    format: Format,
    actor: Uuid,
    savepoints: bool,
) -> Result<Pass<'c>, String> {
    let id = job.id;
    repository::clear_errors(pool, id)
        .await
        .map_err(|e| e.to_string())?;
    let mut summary = Summary::default();
    let mut report: Vec<(usize, Problem)> = Vec::new();
    let mut reported: i64 = 0;
    let mut failed_rows: u64 = 0;

    let flush = |report: &mut Vec<(usize, Problem)>, reported: &mut i64| {
        let batch: Vec<(usize, Problem)> = std::mem::take(report);
        let keep = (MAX_REPORTED - *reported).max(0) as usize;
        *reported += batch.len() as i64;
        async move {
            let batch: Vec<_> = batch.into_iter().take(keep).collect();
            repository::add_errors(pool, id, &batch).await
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
        source: targets::lookup::Source::new(&job.source_system, &job.source_name),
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
            Feed::open(job, target, path),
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
                    if savepoints {
                        sqlx::query("SAVEPOINT import_row")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    match importer.row(&mut tx, &ctx, &row).await {
                        Ok(done) => {
                            if savepoints {
                                sqlx::query("RELEASE SAVEPOINT import_row")
                                    .execute(&mut *tx)
                                    .await
                                    .map_err(|e| e.to_string())?;
                            }
                            match done.outcome {
                                Outcome::Created => summary.created += 1,
                                Outcome::Updated => summary.updated += 1,
                                Outcome::Unchanged => summary.unchanged += 1,
                            }
                            summary.warnings += done.warnings.len() as u64;
                            report.extend(done.warnings.into_iter().map(|p| (row.number, p)));
                        }
                        Err(_) if !savepoints => {
                            return Ok(Pass {
                                tx,
                                summary,
                                report,
                                reported,
                                again: true,
                            });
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
    Ok(Pass {
        tx,
        summary,
        report,
        reported,
        again: false,
    })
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

    // First straight through, without a savepoint per row: an import
    // runs after a test without errors, so this is the usual path, and it
    // keeps a large file from opening a subtransaction per row
    // (docs/migration.md, "Transactions"). A row that fails: everything
    // again, each row in its savepoint, for the full report.
    let mut done = pass(&pool, &job, target, &path, format, actor, false).await?;
    if done.again {
        done.tx.rollback().await.map_err(|e| e.to_string())?;
        done = pass(&pool, &job, target, &path, format, actor, true).await?;
    }
    let Pass {
        tx,
        mut summary,
        mut report,
        reported,
        ..
    } = done;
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
        after_commit(&pool, &settings, &job, &summary, actor).await;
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

/// After the commit the data are in: whatever fails now, the job is done
/// (never failed or rolled back); a step that fails is logged and shown
/// as a warning of the job.
async fn after_commit(
    pool: &PgPool,
    settings: &RunSettings,
    job: &JobView,
    summary: &Summary,
    actor: Uuid,
) {
    let id = job.id;
    let mut trouble: Vec<String> = Vec::new();
    let mut finished = false;
    for attempt in 0..3 {
        match repository::finish(pool, id, "done", &json!(summary), 0, None).await {
            Ok(()) => {
                finished = true;
                break;
            }
            Err(e) => {
                tracing::error!(%id, attempt, "import done but not recorded: {e}");
                tokio::time::sleep(Duration::from_secs(1 + attempt)).await;
            }
        }
    }
    if !finished {
        trouble.push("status".into());
    }
    if let Err(e) = repository::audit(
        pool,
        actor,
        json!({ "job": id, "action": "done", "target": job.target, "summary": summary }),
    )
    .await
    {
        tracing::error!(%id, "import done, audit entry not written: {e}");
        trouble.push("audit".into());
    }
    if let Err(e) = repository::file_done(pool, &settings.upload_dir, settings.tenant, id).await {
        tracing::error!(%id, "import done, file not removed: {e}");
        trouble.push("file".into());
    }
    if !trouble.is_empty() {
        let warning = Problem::warning(None, fill(AFTER_COMMIT, &[&trouble.join(", ")]));
        if let Err(e) = repository::add_errors(pool, id, &[(0, warning)]).await {
            tracing::error!(%id, "import warning not written: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, body) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("obvia-ubl-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_documents_of_a_zip_come_one_by_one() {
        let dir = folder();
        let path = dir.join("u.zip");
        zip(
            &path,
            &[
                ("a.xml", b"<Invoice/>"),
                ("notes.txt", b"x"),
                ("__MACOSX/a.xml", b"x"),
                ("b.XML", b"<CreditNote/>"),
            ],
        );
        let docs = ubl_documents(&path, Format::Zip).unwrap();
        assert_eq!(docs.len, 2);
        let read: Vec<_> = docs.map(Result::unwrap).collect();
        assert_eq!(
            read,
            [
                ("a.xml".to_string(), "<Invoice/>".to_string()),
                ("b.XML".to_string(), "<CreditNote/>".to_string())
            ]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_zip_bomb_is_refused_before_it_is_unpacked() {
        let dir = folder();
        let path = dir.join("bomb.zip");
        // One document over the limit: zeros pack to almost nothing.
        let big = vec![0u8; MAX_XML as usize + 1];
        zip(&path, &[("big.xml", &big)]);
        assert_eq!(ubl_documents(&path, Format::Zip).err(), Some(ZIP_TOO_LARGE));
        // Too many entries.
        let names: Vec<String> = (0..=MAX_ZIP_ENTRIES).map(|i| format!("{i}.xml")).collect();
        let entries: Vec<(&str, &[u8])> =
            names.iter().map(|n| (n.as_str(), &b"<a/>"[..])).collect();
        zip(&path, &entries);
        assert_eq!(ubl_documents(&path, Format::Zip).err(), Some(ZIP_TOO_MANY));
        // A single XML over the limit.
        let xml = dir.join("big.xml");
        std::fs::write(&xml, &big).unwrap();
        assert_eq!(ubl_documents(&xml, Format::Xml).err(), Some(ZIP_TOO_LARGE));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
