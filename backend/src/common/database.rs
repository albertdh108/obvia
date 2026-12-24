/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use crate::common::config::{
    BasicDatabaseConfig, database_config::DatabasePoolSizeProvider,
    database_config::DatabaseUrlProvider,
};
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::manager::tenants::model::Tenant;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tracing::{error, info, warn};
use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
pub trait PoolManager: Send + Sync {
    fn get_main_pool(&self) -> Arc<PgPool>;
    fn get_tenant_pool(&self, tenant_id: Uuid) -> Result<Arc<PgPool>, RepositoryError>;
    fn add_tenant_pool(
        &self,
        tenant_id: Uuid,
        config: &BasicDatabaseConfig,
    ) -> impl Future<Output = Result<Uuid, RepositoryError>> + Send;
    fn delete_tenant_pool(
        &self,
        tenant_id: Uuid,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

#[derive(Debug)]
pub struct PgPoolManager {
    main_pool: Arc<PgPool>,
    tenant_pools: Arc<RwLock<HashMap<Uuid, Arc<PgPool>>>>,
}

impl PgPoolManager {
    pub async fn new(
        main_database_config: &BasicDatabaseConfig,
    ) -> Result<PgPoolManager, RepositoryError> {
        let main_pool = PgPoolOptions::new()
            .max_connections(main_database_config.max_pool_size())
            .connect(&main_database_config.url())
            .await?;
        Ok(Self {
            main_pool: Arc::new(main_pool),
            tenant_pools: Arc::new(RwLock::new(HashMap::new())),
        })
    }
    pub async fn init_tenant_pools(&self, tenants: &[Tenant]) -> anyhow::Result<()> {
        for tenant in tenants {
            match BasicDatabaseConfig::try_from(tenant) {
                Ok(db_config) => {
                    match self.add_tenant_pool(tenant.id, &db_config).await {
                        Ok(tenant_id) => {
                            info!("Tenant pool initialization is successful: {}", &tenant_id)
                        }
                        // TODO: Notify the administrator about the failed tenant pool initialization
                        Err(e) => error!("Tenant pool initialization failed: {}", e),
                    }
                }
                Err(e) => error!("Error parsing tenant: {}", e),
            }
        }
        Ok(())
    }
}

impl PoolManager for PgPoolManager {
    fn get_main_pool(&self) -> Arc<PgPool> {
        self.main_pool.clone()
    }
    fn get_tenant_pool(&self, tenant_id: Uuid) -> Result<Arc<PgPool>, RepositoryError> {
        let guard = self
            .tenant_pools
            .read()
            .map_err(|e| RepositoryError::RwLockReadGuard(e.to_string()))?;
        Ok(guard
            .get(&tenant_id)
            .ok_or(RepositoryError::TenantPoolNotFound)?
            .clone())
    }
    async fn add_tenant_pool(
        &self,
        tenant_id: Uuid,
        config: &BasicDatabaseConfig,
    ) -> Result<Uuid, RepositoryError> {
        let pool = PgPoolOptions::new()
            .max_connections(config.max_pool_size())
            .connect(&config.url())
            .await?;

        {
            let mut pools = self
                .tenant_pools
                .write()
                .map_err(|e| RepositoryError::RwLockWriteGuard(e.to_string()))?;
            pools.insert(tenant_id, Arc::new(pool));
        }
        Ok(tenant_id)
    }
    async fn delete_tenant_pool(&self, tenant_id: Uuid) -> Result<(), RepositoryError> {
        let mut pools = self
            .tenant_pools
            .write()
            .map_err(|e| RepositoryError::RwLockWriteGuard(e.to_string()))?;
        pools.remove(&tenant_id);
        Ok(())
    }
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
pub trait DatabaseMigrator: Send + Sync {
    fn migrate_main_db(&self) -> impl Future<Output = RepositoryResult<()>> + Send;
    fn migrate_tenant_db(
        &self,
        tenant_id: Uuid,
    ) -> impl Future<Output = RepositoryResult<()>> + Send;
    fn migrate_all_tenant_dbs(
        &self,
        tenants: &[Tenant],
    ) -> impl Future<Output = RepositoryResult<()>> + Send;
}

/// The migrations of the main database, for every crate of the workspace
/// (one folder, ADR 0017).
pub static MAIN_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations/main");

/// The migrations of a company database, for every crate of the workspace
/// (one folder, ADR 0017).
pub static TENANT_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations/tenant");

impl DatabaseMigrator for PgPoolManager {
    async fn migrate_main_db(&self) -> RepositoryResult<()> {
        Ok(sqlx::migrate!("./migrations/main")
            .run(&*self.get_main_pool())
            .await?)
    }
    async fn migrate_tenant_db(&self, tenant_id: Uuid) -> RepositoryResult<()> {
        Ok(sqlx::migrate!("./migrations/tenant")
            .run(&*self.get_tenant_pool(tenant_id)?)
            .await?)
    }
    async fn migrate_all_tenant_dbs(&self, tenants: &[Tenant]) -> RepositoryResult<()> {
        for tenant in tenants {
            match self.migrate_tenant_db(tenant.id).await {
                Ok(_) => {
                    info!("Tenant database migration successful: {}", tenant.id);
                    // VAT grids of entries posted before the VAT return
                    // existed (docs/vat-return.md); a no-op once done.
                    let pool = self.get_tenant_pool(tenant.id)?;
                    match crate::tenant::vat_return::record::backfill(&pool).await {
                        Ok(0) => {}
                        Ok(n) => info!("VAT grids filled in for {n} entries: {}", tenant.id),
                        Err(e) => error!("VAT grids not filled in for {}: {e}", tenant.id),
                    }
                    // Standard roles and the roles of members who have
                    // none yet (docs/access-control.md, R1); a no-op once done.
                    match crate::access::repository::prepare_company(
                        &self.get_main_pool(),
                        &pool,
                        tenant.id,
                    )
                    .await
                    {
                        Ok(report) => {
                            if report.changed() {
                                info!(
                                    "Roles prepared for {}: {} created, {} changed, {} granted",
                                    tenant.id,
                                    report.roles_created,
                                    report.roles_changed,
                                    report.grants.len()
                                );
                            }
                            for warning in report.warnings {
                                warn!("Roles of {}: {warning}", tenant.id);
                            }
                            if !report.problems.is_empty() {
                                error!(
                                    "Roles of {} not set up (R2 will refuse its users until \
                                     fixed): {:?}",
                                    tenant.id, report.problems
                                );
                            }
                        }
                        Err(e) => error!("Roles not prepared for {}: {e}", tenant.id),
                    }
                }
                Err(e) => error!("Tenant database migration failed: {}", e),
            }
        }
        Ok(())
    }
}

/// Every migration of a directory has its own version. Two files with the
/// same version (say one from `main` and one from a country branch, as
/// 20261218100000 once was) make sqlx refuse or skip one of them on a real
/// database, while a scratch database built file by file looks fine.
#[cfg(test)]
mod migration_versions {
    use std::collections::BTreeMap;

    /// The names per version in `migrations/<dir>`.
    fn names(dir: &str) -> BTreeMap<String, Vec<String>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("migrations")
            .join(dir);
        let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for entry in std::fs::read_dir(&path).unwrap() {
            let file = entry.unwrap().file_name().into_string().unwrap();
            let Some(stem) = file.strip_suffix(".sql") else {
                continue;
            };
            let stem = stem.trim_end_matches(".up").trim_end_matches(".down");
            let (version, name) = stem.split_once('_').unwrap_or((stem, ""));
            let list = names.entry(version.to_string()).or_default();
            if !list.iter().any(|n| n == name) {
                list.push(name.to_string());
            }
        }
        names
    }

    #[test]
    fn every_migration_has_its_own_version() {
        for dir in ["main", "tenant"] {
            let names = names(dir);
            assert!(!names.is_empty(), "migrations/{dir} is empty");
            let twice: Vec<_> = names.iter().filter(|(_, n)| n.len() > 1).collect();
            assert!(
                twice.is_empty(),
                "migrations/{dir}: a version used twice: {twice:?}"
            );
        }
    }

    /// The migrations as sqlx embeds them: each version once.
    #[test]
    fn sqlx_embeds_each_version_once() {
        for (dir, migrator) in [
            ("main", sqlx::migrate!("./migrations/main")),
            ("tenant", sqlx::migrate!("./migrations/tenant")),
        ] {
            let mut seen = std::collections::BTreeSet::new();
            for m in migrator.iter() {
                if m.migration_type.is_down_migration() {
                    continue;
                }
                assert!(
                    seen.insert(m.version),
                    "migrations/{dir}: version {} used twice",
                    m.version
                );
            }
            assert_eq!(seen.len(), names(dir).len(), "migrations/{dir}");
        }
    }

    /// The tenant migrations through sqlx, as the server runs them, on an
    /// empty scratch database: the way to build the database the other
    /// `*_on_a_database` tests need (building it file by file with psql
    /// does not see a version used twice).
    ///
    ///   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
    ///     cargo test tenant_migrations_on_a_database -- --ignored
    #[tokio::test]
    #[ignore]
    async fn tenant_migrations_on_a_database() {
        let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let migrator = sqlx::migrate!("./migrations/tenant");
        migrator.run(&pool).await.unwrap();
        let applied: i64 =
            sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(applied as usize, names("tenant").len());
    }

    /// The same for the main migrations, on another empty scratch database:
    /// the main database the `*_on_databases` tests need.
    ///
    ///   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_main \
    ///     cargo test main_migrations_on_a_database -- --ignored
    #[tokio::test]
    #[ignore]
    async fn main_migrations_on_a_database() {
        let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let migrator = sqlx::migrate!("./migrations/main");
        migrator.run(&pool).await.unwrap();
        let applied: i64 =
            sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(applied as usize, names("main").len());
    }

    /// The migrations of an older release, read from a directory at run
    /// time (`git archive <tag> backend/migrations`), through sqlx, so the
    /// server of this version later sees them as applied: the start of the
    /// upgrade test (docs/ci.md, "Migration"). Not in db_tests.sh, which
    /// has no older release at hand.
    ///
    ///   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_mig_main \
    ///   OBVIA_TEST_OLD_MIGRATIONS=/tmp/old/backend/migrations/main \
    ///     cargo test old_release_migrations_on_a_database -- --ignored
    #[tokio::test]
    #[ignore]
    async fn old_release_migrations_on_a_database() {
        let (Ok(url), Ok(dir)) = (
            std::env::var("OBVIA_TEST_DATABASE_URL"),
            std::env::var("OBVIA_TEST_OLD_MIGRATIONS"),
        ) else {
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let migrator = sqlx::migrate::Migrator::new(std::path::Path::new(&dir))
            .await
            .unwrap();
        migrator.run(&pool).await.unwrap();
        let applied: i64 =
            sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(applied > 0, "no migrations in {dir}");
    }
}
