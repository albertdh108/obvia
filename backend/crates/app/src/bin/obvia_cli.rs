/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use anyhow::anyhow;
use chrono::{Duration, Utc};
use chrono_tz::Tz;
use clap::{Parser, Subcommand};
use obvia::{
    common::{config::AppConfig, init::init_default_app_state, service::BaseService},
    manager::auth::dto::claims::Claims,
    tenant::{
        Modules, customers::service::CustomerService,
        handover_and_acceptance::Service as HandoverAndAcceptanceService,
        inventory::service::InventoryService,
        inventory_movements::service::InventoryMovementService,
        inventory_reservations::service::InventoryReservationService,
        products::service::ProductService, services::service::ServiceService,
        tasks::service::TaskService, taxes::service::TaxService,
        warehouses::service::WarehouseService, worksheets::service::WorksheetService,
    },
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

#[derive(Parser, Debug)]
struct Cli {
    #[command(subcommand)]
    command: CliCommands,
}

#[derive(Subcommand, Debug)]
enum CliCommands {
    /// Development utilities
    Dev {
        #[command(subcommand)]
        command: DevCommands,
    },
    /// Access control: the systeembeheerder and recovery
    /// (docs/access-control.md)
    Access {
        #[command(subcommand)]
        command: AccessCommands,
    },
    /// Backup, restore and verify of the whole instance (docs/backup.md)
    Backup {
        #[command(subcommand)]
        command: BackupCommands,
    },
    /// Keys and secrets: new keys, sealing the company database passwords
    /// (docs/security.md, "Rotating secrets")
    Secrets {
        #[command(subcommand)]
        command: SecretsCommands,
    },
}

#[derive(Subcommand, Debug)]
enum SecretsCommands {
    /// Print a new random 32-byte key (base64) for `[secrets] key` or
    /// `auth.two_factor_key`. It is shown once; put it in the configuration
    /// and the safe copy of it, nowhere else
    NewKey,
    /// Print a new random secret for `auth.jwt_secret`, with the lines to
    /// keep the current one accepted for a grace period
    NewJwtSecret {
        /// The id of the new key (e.g. the date, `2027-01`)
        #[arg(long)]
        key_id: String,
        /// Hours the current key stays accepted (at least the refresh token
        /// lifetime)
        #[arg(long, default_value_t = 24)]
        grace_hours: i64,
    },
    /// How the company database passwords are stored: plain, sealed with
    /// the current key, sealed with an earlier key (no values shown)
    Status,
    /// Seal every company database password with the current `[secrets]
    /// key` (plain ones and those of an earlier key), in one transaction
    Rotate,
}

#[derive(Subcommand, Debug)]
enum BackupCommands {
    /// Dump the main database and every company database into a new
    /// directory obvia-backup-<UTC time> under --dir, with a manifest
    Create {
        /// The directory that receives the backup directory
        #[arg(long)]
        dir: PathBuf,
    },
    /// Prove a backup: check its files, restore every dump into a scratch
    /// database on the configured server, compare with the manifest, drop
    Verify {
        /// The backup directory (obvia-backup-...)
        path: PathBuf,
        /// Only check the files (size and sha256), restore nothing
        #[arg(long)]
        files_only: bool,
        /// Names of the scratch databases: <prefix>_0, <prefix>_1, ...
        #[arg(long)]
        scratch_prefix: Option<String>,
        /// The database to connect to for CREATE DATABASE
        #[arg(long, default_value = "postgres")]
        maintenance_db: String,
        /// The sha256 of manifest.json recorded apart from the backup
        #[arg(long)]
        manifest_sha256: Option<String>,
    },
    /// Restore a backup onto the configured server: the main database under
    /// the configured name, the company databases and their login roles;
    /// refuses when a database exists, unless --overwrite
    Restore {
        /// The backup directory (obvia-backup-...)
        path: PathBuf,
        /// Replace databases that exist already: everything is restored and
        /// checked under temporary names first, then swapped in. Stop the
        /// server before.
        #[arg(long)]
        overwrite: bool,
        /// With --overwrite: disconnect sessions still connected to the
        /// databases that are replaced (else the restore refuses)
        #[arg(long)]
        force: bool,
        /// Point the managed companies at the configured database host and
        /// port (when the new server is reached at another address)
        #[arg(long)]
        repoint_tenants: bool,
        /// The database to connect to for CREATE DATABASE
        #[arg(long, default_value = "postgres")]
        maintenance_db: String,
        /// The sha256 of manifest.json recorded apart from the backup
        #[arg(long)]
        manifest_sha256: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum AccessCommands {
    /// Make a registered user systeembeheerder of the instance
    GrantInstanceAdmin { email: String },
    /// Take the systeembeheerder flag away
    RevokeInstanceAdmin { email: String },
    /// List the systeembeheerders
    ListInstanceAdmins,
    /// Break glass: make a member bedrijfsbeheerder of a company that has
    /// none left (logged in the company and in the instance audit)
    Recover {
        /// The company (tenant id)
        #[arg(long)]
        tenant: Uuid,
        /// E-mail address of a member of that company
        #[arg(long)]
        email: String,
    },
    /// Break glass: turn a user's two-factor login off (secret and recovery
    /// codes removed, sessions ended); a role that requires it makes him
    /// set it up again at his next login. Logged in the instance audit.
    #[command(name = "reset-2fa")]
    Reset2fa {
        /// E-mail address of the user
        #[arg(long)]
        email: String,
    },
    /// Break glass: delete a company whose database does not exist (a
    /// failed creation), which the ordinary delete refuses because it
    /// cannot check the legal retention. Refused when the database exists.
    /// Logged in the instance audit (docs/integrity.md, "Retention")
    DeleteCompanyWithoutDatabase {
        /// The company (tenant id)
        #[arg(long)]
        tenant: Uuid,
    },
}

#[derive(Subcommand, Debug)]
enum DevCommands {
    PdfTestSnapshot {
        #[arg(value_enum)]
        module: Modules,

        #[arg(default_value = "testing/pdf/snapshots/")]
        folder: String,
    },
}

fn gen_exp(expiration_mins: u64) -> anyhow::Result<usize> {
    (Utc::now()
        + Duration::minutes(
            expiration_mins.try_into().map_err(|_| {
                anyhow!("refresh_token_expiration_mins can not be converted to i64")
            })?,
        ))
    .timestamp()
    .try_into()
    .map_err(|_| anyhow!("exp can not be converted to usize"))
}

fn init_dev_claims(config: &AppConfig) -> anyhow::Result<Claims> {
    let now = Utc::now();
    let tz: Tz = "Europe/Budapest".parse()?;
    Ok(Claims::new(
        Uuid::now_v7(),
        gen_exp(config.auth().access_token_expiration_mins())?,
        now.timestamp() as usize,
        now.timestamp() as usize,
        "obvia".to_string(),
        "obvia".to_string(),
        Uuid::now_v7(),
        "hu-HU".to_string(),
        tz,
        None,
        None,
    ))
}

async fn gen_pdf_test_snapshot(module: &Modules, folder: &str) -> anyhow::Result<()> {
    // Quotes and invoices print fixed data; they need no database.
    if let Modules::Quotes | Modules::Invoices = module {
        let kind = if *module == Modules::Quotes {
            "quote"
        } else {
            "invoice"
        };
        let path = format!("{folder}/{module}_test.pdf");
        return Ok(obvia::tenant::sales::print::write_snapshot(kind, Path::new(&path)).await?);
    }
    let config = AppConfig::from_env()?;
    let claims = init_dev_claims(&config)?;
    let app_state = init_default_app_state(config).await?;
    let service = BaseService::new(Some(&claims), Arc::new(app_state));
    let path = format!("{folder}/{module}_test.pdf");
    let path = Path::new(&path);
    match module {
        Modules::Customers => Ok(CustomerService::print_snapshot(&service, path).await?),
        Modules::Warehouses => Ok(WarehouseService::print_snapshot(&service, path).await?),
        Modules::Taxes => Ok(TaxService::print_snapshot(&service, path).await?),
        Modules::Products => Ok(ProductService::print_snapshot(&service, path).await?),
        Modules::Inventory => Ok(InventoryService::print_snapshot(&service, path).await?),
        Modules::InventoryMovements => {
            Ok(InventoryMovementService::print_snapshot(&service, path).await?)
        }
        Modules::InventoryReservations => {
            Ok(InventoryReservationService::print_snapshot(&service, path).await?)
        }
        Modules::Services => Ok(ServiceService::print_snapshot(&service, path).await?),
        Modules::Tasks => Ok(TaskService::print_snapshot(&service, path).await?),
        Modules::Worksheets => Ok(WorksheetService::print_snapshot(&service, path).await?),
        Modules::HandoverAndAcceptance => {
            Ok(HandoverAndAcceptanceService::print_snapshot(&service, path).await?)
        }
        Modules::Quotes | Modules::Invoices => Ok(()),
    }
}

/// The OS user running the command, recorded as the operator.
fn operator() -> Option<String> {
    ["SUDO_USER", "USER", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
}

/// Refuses when the database has migrations this binary would apply: the
/// command does not migrate; the server does at start.
async fn refuse_pending(
    pool: &sqlx::PgPool,
    migrator: &sqlx::migrate::Migrator,
    what: &str,
) -> anyhow::Result<()> {
    let pending = obvia::access::repository::pending_migrations(pool, migrator).await?;
    if pending.is_empty() {
        Ok(())
    } else {
        Err(anyhow!(
            "the {what} database has {} pending migration(s) ({:?}); start the server of this \
             version once (it migrates), then run the command again",
            pending.len(),
            pending
        ))
    }
}

/// Access commands connect without migrating and without setting up roles.
async fn access(command: &AccessCommands) -> anyhow::Result<()> {
    use obvia::access::repository::{
        FlagOutcome, RecoveryOutcome, ResetOutcome, instance_admins, open_company, recover,
        reset_two_factor, set_instance_admin,
    };
    use obvia::common::database::{PgPoolManager, PoolManager};
    let config = load_config()?;
    let pools = PgPoolManager::new(config.main_database()).await?;
    let main = pools.get_main_pool();
    refuse_pending(&main, &obvia::common::database::MAIN_MIGRATOR, "main").await?;
    let operator = operator();
    let flag = |outcome: FlagOutcome, email: &str| match outcome {
        FlagOutcome::Changed => println!("{email}: changed"),
        FlagOutcome::Unchanged => println!("{email}: already so, nothing changed"),
        FlagOutcome::UnknownUser => println!("{email}: no such user"),
        FlagOutcome::Ambiguous(emails) => println!(
            "{email}: several users match ({}); give the exact address",
            emails.join(", ")
        ),
    };
    match command {
        AccessCommands::GrantInstanceAdmin { email } => flag(
            set_instance_admin(&main, email, true, operator.as_deref()).await?,
            email,
        ),
        AccessCommands::RevokeInstanceAdmin { email } => flag(
            set_instance_admin(&main, email, false, operator.as_deref()).await?,
            email,
        ),
        AccessCommands::ListInstanceAdmins => {
            for email in instance_admins(&main).await? {
                println!("{email}");
            }
        }
        AccessCommands::Recover { tenant, email } => {
            let company = open_company(&pools, *tenant).await?;
            refuse_pending(
                &company,
                &obvia::common::database::TENANT_MIGRATOR,
                "company",
            )
            .await?;
            match recover(&main, &company, *tenant, email, operator.as_deref()).await? {
                RecoveryOutcome::Granted => println!("{email} is now bedrijfsbeheerder"),
                RecoveryOutcome::HasAdmins(admins) => println!(
                    "nothing changed: active members are still bedrijfsbeheerder: {}",
                    admins.join(", ")
                ),
                RecoveryOutcome::NotAMember => {
                    println!("nothing changed: {email} is not an active member of {tenant}")
                }
                RecoveryOutcome::Ambiguous(emails) => println!(
                    "nothing changed: several members match ({}); give the exact address",
                    emails.join(", ")
                ),
                RecoveryOutcome::Refused(problem) => println!("nothing changed: {problem}"),
            }
        }
        AccessCommands::DeleteCompanyWithoutDatabase { tenant } => {
            use obvia::retention::{MissingDatabaseDelete, delete_company_without_database};
            match delete_company_without_database(&main, *tenant, operator.as_deref()).await? {
                MissingDatabaseDelete::Deleted => {
                    println!("{tenant}: marked deleted, logged in the instance audit")
                }
                MissingDatabaseDelete::NotFound => println!("{tenant}: no such company"),
                MissingDatabaseDelete::DatabaseExists => anyhow::bail!(
                    "{tenant}: its database exists; delete it in the screens (the legal retention period applies)"
                ),
                MissingDatabaseDelete::SelfHosted => anyhow::bail!(
                    "{tenant}: a company on its own database server; check and remove it there"
                ),
            }
        }
        AccessCommands::Reset2fa { email } => {
            match reset_two_factor(&main, email, operator.as_deref()).await? {
                ResetOutcome::Reset => println!(
                    "{email}: two-factor login reset; sessions ended; set up again at the next login"
                ),
                ResetOutcome::UnknownUser => println!("{email}: no such user"),
                ResetOutcome::Ambiguous(emails) => println!(
                    "{email}: several users match ({}); give the exact address",
                    emails.join(", ")
                ),
            }
        }
    }
    Ok(())
}

/// The configuration file, with its keys installed (the company database
/// passwords open with `[secrets]`).
fn load_config() -> anyhow::Result<AppConfig> {
    let config = AppConfig::from_env()?;
    obvia::common::secrets::install(config.secrets())?;
    Ok(config)
}

async fn secrets(command: &SecretsCommands) -> anyhow::Result<()> {
    use obvia::common::database::{PgPoolManager, PoolManager};
    use obvia::common::secrets::{
        companies_sealed, installed, new_jwt_secret, new_key, reseal_tenant_passwords,
        sealed_columns, tenant_password_counts,
    };
    match command {
        SecretsCommands::NewKey => {
            println!("{}", new_key());
            return Ok(());
        }
        SecretsCommands::NewJwtSecret {
            key_id,
            grace_hours,
        } => {
            let config = AppConfig::from_env()?;
            let until = chrono::Utc::now() + chrono::Duration::hours(*grace_hours);
            let current_id = config.auth().jwt_key_id().unwrap_or("previous");
            if config.auth().two_factor_key().is_none() {
                eprintln!(
                    "warning: auth.two_factor_key is not set, so the two-factor key is derived \
                     from jwt_secret; set two_factor_key to `obvia_cli secrets new-key` before \
                     changing jwt_secret, or every second factor stops working"
                );
            }
            println!("# In [auth]: the new key signs, the current one is accepted until {until}.");
            println!("jwt_key_id = \"{key_id}\"");
            println!("jwt_secret = \"{}\"", new_jwt_secret());
            println!();
            println!("[[auth.jwt_previous_keys]]");
            println!("key_id = \"{current_id}\"");
            println!("secret = \"<the current jwt_secret>\"");
            println!("accept_until = \"{}\"", until.to_rfc3339());
            return Ok(());
        }
        SecretsCommands::Status | SecretsCommands::Rotate => {}
    }
    let config = load_config()?;
    let pools = PgPoolManager::new(config.main_database()).await?;
    let main = pools.get_main_pool();
    let secret_box = installed();
    if let SecretsCommands::Rotate = command {
        let changed = reseal_tenant_passwords(&main, secret_box).await?;
        println!(
            "{changed} company database password(s) sealed with key {}",
            secret_box.current_key_id().unwrap_or("-")
        );
    }
    let counts = tenant_password_counts(&main, secret_box).await?;
    println!(
        "company database passwords: {} plain, {} sealed with the current key ({}), {} with an \
         earlier key",
        counts.plain,
        counts.current,
        secret_box.current_key_id().unwrap_or("none set"),
        counts.earlier
    );
    // Backlog 21: the values sealed inside the company databases (webhook
    // secrets, Odoo API keys: the columns the crates of this build
    // register), one transaction per company.
    let columns: Vec<String> = sealed_columns()
        .iter()
        .map(|c| format!("{}.{}", c.table, c.column))
        .collect();
    let report = companies_sealed(
        &main,
        secret_box,
        matches!(command, SecretsCommands::Rotate),
    )
    .await?;
    for (tenant, changed) in &report.changed {
        println!("company {tenant}: {changed} value(s) sealed again");
    }
    let (total, failed) = (report.counts, report.failed);
    println!(
        "values in the company databases ({}): {} plain, {} sealed with the current key, {} with \
         an earlier key",
        if columns.is_empty() {
            "none in this build".to_string()
        } else {
            columns.join(", ")
        },
        total.plain,
        total.current,
        total.earlier
    );
    if !failed.is_empty() {
        for f in &failed {
            eprintln!("{f}");
        }
        return Err(anyhow!(
            "{} company database(s) not done: keep the previous key until they are",
            failed.len()
        ));
    }
    Ok(())
}

/// Backup commands use the main database of the configuration; they do not
/// migrate and need pg_dump/pg_restore (docs/backup.md).
async fn backup(command: &BackupCommands) -> anyhow::Result<()> {
    use obvia::backup;
    let config = load_config()?;
    match command {
        BackupCommands::Create { dir } => {
            let outcome = backup::backup(config.main_database(), dir).await?;
            let m = &outcome.manifest;
            let size: u64 = m.files.iter().map(|f| f.size).sum();
            println!("backup: {}", outcome.dir.display());
            println!(
                "main database and {} company database(s), {size} bytes, {} to {}",
                m.tenants.len(),
                m.started_at.format("%Y-%m-%d %H:%M:%S UTC"),
                m.finished_at.format("%H:%M:%S UTC")
            );
            println!(
                "manifest sha256: {} (record it apart from the backup; verify and restore \
                 take it as --manifest-sha256)",
                outcome.manifest_sha256
            );
            for dir in &outcome.removed_partials {
                println!(
                    "removed an unfinished backup of an earlier run: {}",
                    dir.display()
                );
            }
            for s in &m.skipped {
                println!(
                    "not in the backup: company {} ({}): {}",
                    s.id, s.name, s.reason
                );
            }
            println!(
                "keep the configuration secrets (auth.two_factor_key, auth.jwt_secret) apart \
                 from the backup; see docs/backup.md"
            );
        }
        BackupCommands::Verify {
            path,
            files_only,
            scratch_prefix,
            maintenance_db,
            manifest_sha256,
        } => {
            let options = backup::VerifyOptions {
                manifest_sha256: manifest_sha256.clone(),
                files_only: *files_only,
                scratch_prefix: scratch_prefix
                    .clone()
                    .unwrap_or_else(|| format!("obvia_verify_{}", std::process::id())),
                maintenance_db: maintenance_db.clone(),
            };
            let outcome = backup::verify(config.main_database(), path, &options).await?;
            for problem in &outcome.problems {
                println!("PROBLEM: {problem}");
            }
            if !outcome.is_good() {
                return Err(anyhow!(
                    "the backup is NOT good: {} problem(s)",
                    outcome.problems.len()
                ));
            }
            if *files_only {
                println!(
                    "files good: {} file(s) match the manifest",
                    outcome.files_checked
                );
            } else {
                println!(
                    "backup good: {} file(s) match, {} database(s) restored and equal to the manifest",
                    outcome.files_checked, outcome.databases_checked
                );
            }
        }
        BackupCommands::Restore {
            path,
            overwrite,
            force,
            repoint_tenants,
            maintenance_db,
            manifest_sha256,
        } => {
            let options = backup::RestoreOptions {
                overwrite: *overwrite,
                force: *force,
                repoint_tenants: *repoint_tenants,
                maintenance_db: maintenance_db.clone(),
                manifest_sha256: manifest_sha256.clone(),
                ..backup::RestoreOptions::default()
            };
            let outcome = backup::restore(config.main_database(), path, &options).await?;
            println!(
                "restored and equal to the manifest: {}",
                outcome.databases.join(", ")
            );
            if !outcome.replaced.is_empty() {
                println!("replaced: {}", outcome.replaced.join(", "));
            }
            if outcome.disconnected > 0 {
                println!("sessions disconnected: {}", outcome.disconnected);
            }
            if !outcome.roles_created.is_empty() {
                println!("roles created: {}", outcome.roles_created.join(", "));
            }
            if !outcome.roles_updated.is_empty() {
                println!(
                    "roles that existed, password set from the backup: {}",
                    outcome.roles_updated.join(", ")
                );
            }
            if outcome.repointed > 0 {
                println!(
                    "companies pointed at the configured host: {}",
                    outcome.repointed
                );
            }
            for company in &outcome.elsewhere {
                println!(
                    "note: company {company} is stored with another host/port than the \
                     configured one; use --repoint-tenants if the server cannot reach it there"
                );
            }
            println!("start the server of this version once: it applies newer migrations, if any");
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    obvia_app::register_hooks();
    let cli = Cli::parse();

    match &cli.command {
        CliCommands::Dev { command } => match &command {
            DevCommands::PdfTestSnapshot { module, folder } => {
                gen_pdf_test_snapshot(module, folder).await?;
            }
        },
        CliCommands::Access { command } => access(command).await?,
        CliCommands::Backup { command } => backup(command).await?,
        CliCommands::Secrets { command } => secrets(command).await?,
    }
    Ok(())
}
