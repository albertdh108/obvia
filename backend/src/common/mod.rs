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

use derive_builder::UninitializedFieldError;
use sqlx::PgPool;
use std::{
    fmt::{Debug, Display},
    sync::Arc,
};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    common::{
        config::{AppConfig, BasicDatabaseConfig},
        database::{DatabaseMigrator, PoolManager},
        error::RepositoryResult,
    },
    countries::repository::CountriesRepository,
    manager::{
        auth::repository::AuthRepository,
        tenants::{model::Tenant, repository::TenantsRepository},
        users::repository::UsersRepository as ManagerUsersRepository,
    },
    tenant::{
        accounting_reports::repository::AccountingReportsRepository,
        accounts::repository::AccountsRepository,
        activity_feed::repository::ActivityFeedRepository, address::repository::AddressRepository,
        annual_accounts::repository::AnnualAccountsRepository,
        bank_statements::repository::BankStatementsRepository,
        comments::repository::CommentsRepository, currencies::repository::CurrenciesRepository,
        customers::repository::CustomersRepository,
        delivery_notes::repository::DeliveryNotesRepository,
        fiches_28150::repository::Fiches28150Repository,
        fiscal_years::repository::FiscalYearsRepository,
        handover_and_acceptance::Repository as HandoverAndAcceptanceRepository,
        inventory::repository::InventoryRepository,
        inventory_movements::repository::InventoryMovementsRepository,
        inventory_reservations::repository::InventoryReservationsRepository,
        invoices::repository::InvoicesRepository,
        invoicing_settings::repository::InvoicingSettingsRepository,
        journal_entries::repository::JournalEntriesRepository,
        journals::repository::JournalsRepository,
        opening_balances::repository::OpeningBalancesRepository,
        owner_profile::repository::OwnerProfileRepository, peppol::repository::PeppolRepository,
        products::repository::ProductsRepository,
        purchase_invoices::repository::PurchaseInvoicesRepository,
        quotes::repository::QuotesRepository, sales::repository::SalesRepository,
        sales_orders::repository::SalesOrdersRepository, services::repository::ServicesRepository,
        tasks::repository::TasksRepository, taxes::repository::TaxesRepository,
        users::repository::UsersRepository as TenantUsersRepository,
        vat_listings::repository::VatListingsRepository,
        vat_returns::repository::VatReturnsRepository,
        warehouses::repository::WarehousesRepository, worksheets::repository::WorksheetsRepository,
        year_end::repository::YearEndRepository,
    },
};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use lettre::{
    AsyncTransport, Message,
    message::header::{Subject, To},
    transport::smtp::{Error, response::Response},
};
use std::sync::LazyLock;
use tracing::{error, info};

pub mod api_docs;
pub mod config;
pub mod csv;
pub mod database;
pub mod dto;
pub mod error;
pub mod extractors;
#[cfg(test)]
pub mod golden;
pub mod handler;
pub mod i18n;
pub mod init;
pub mod macros;
pub mod model;
pub mod pdf;
pub mod peppol;
pub mod query_parser;
pub mod report_table;
pub mod scram;
pub mod service;
pub mod types;
pub mod utils;
pub mod value_object;

pub trait ConfigProvider {
    type Cfg;
    fn config(&self) -> &Self::Cfg;
}

pub trait MailTransporter {
    fn send(
        &self,
        message: Message,
    ) -> impl Future<Output = Result<Option<Response>, Error>> + Send;
}

pub trait ManagerRepositoryProvider: PoolManager {
    fn auth_repo(&self) -> Arc<dyn AuthRepository + Send + Sync> {
        self.get_main_pool()
    }
    fn tenants_repo(&self) -> Arc<dyn TenantsRepository + Send + Sync> {
        self.get_main_pool()
    }
    fn manager_users_repo(&self) -> Arc<dyn ManagerUsersRepository + Send + Sync> {
        self.get_main_pool()
    }
    fn two_factor_repo(
        &self,
    ) -> Arc<dyn crate::manager::two_factor::repository::TwoFactorRepository + Send + Sync> {
        self.get_main_pool()
    }
}

pub trait TenantRepositoryProvider: PoolManager {
    fn countries_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn CountriesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn accounting_reports_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn AccountingReportsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn journal_entries_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn JournalEntriesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn invoicing_settings_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn InvoicingSettingsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn import_declarations_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<
        Arc<
            dyn crate::tenant::vat_regimes::imports::repository::ImportDeclarationsRepository
                + Send
                + Sync,
        >,
    > {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn vat_returns_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn VatReturnsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn vat_listings_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn VatListingsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn year_end_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn YearEndRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn fiches_28150_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn Fiches28150Repository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn annual_accounts_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn AnnualAccountsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn opening_balances_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn OpeningBalancesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn sales_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn SalesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn quotes_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn QuotesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn invoices_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn InvoicesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn sales_orders_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn SalesOrdersRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn delivery_notes_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn DeliveryNotesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn purchase_invoices_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn PurchaseInvoicesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn bank_statements_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn BankStatementsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn journals_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn JournalsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn fiscal_years_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn FiscalYearsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn accounts_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn AccountsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn activity_feed_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn ActivityFeedRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn address_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn AddressRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn comments_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn CommentsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn currencies_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn CurrenciesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn customers_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn CustomersRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn handover_and_acceptance_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn HandoverAndAcceptanceRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn inventory_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn InventoryRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn inventory_movements_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn InventoryMovementsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn inventory_reservations_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn InventoryReservationsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn owner_profile_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn OwnerProfileRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn peppol_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn PeppolRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn products_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn ProductsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn services_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn ServicesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn tasks_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn TasksRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn taxes_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn TaxesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn tenant_users_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn TenantUsersRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn warehouses_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn WarehousesRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn worksheets_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn WorksheetsRepository + Send + Sync>> {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
}

#[derive(Debug)]
pub struct AppState<P, T>
where
    P: Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    config: AppConfig,
    pool_manager: P,
    smtp_transport: T,
}

impl<P, T> AppState<P, T>
where
    P: Send + Sync,
    T: Send + Sync,
{
    pub async fn new(
        config: AppConfig,
        pool_manager: P,
        smtp_transport: T,
    ) -> anyhow::Result<Self> {
        // let pool_manager = Self::init_pool_manager(&config).await?;
        // let smtp_transport = Self::init_smpt_transport(&config)?;
        Ok(Self {
            config,
            pool_manager,
            smtp_transport,
        })
    }
    pub fn pool_manager(&self) -> &P {
        &self.pool_manager
    }
}

impl<P, T> ConfigProvider for AppState<P, T>
where
    P: Send + Sync,
    T: Send + Sync,
{
    type Cfg = AppConfig;
    fn config(&self) -> &Self::Cfg {
        &self.config
    }
}

impl<P, T> MailTransporter for AppState<P, T>
where
    T: AsyncTransport<Ok = Response, Error = Error> + Send + Sync,
    T::Error: Debug + Send + Sync,
    P: Send + Sync,
{
    async fn send(&self, message: Message) -> Result<Option<Response>, Error> {
        let subject = message.headers().get::<Subject>();
        let to = message.headers().get::<To>();
        if self.config.mail().mail_enabled() {
            match self.smtp_transport.send(message).await {
                Ok(r) => {
                    info!("Mail sent: subject={:?} to={:?}", subject, to);
                    Ok(Some(r))
                }
                Err(e) => {
                    error!(
                        "Mail transport error: subject={:?} to={:?} error={:?}",
                        subject, to, e
                    );
                    Err(e)
                }
            }
        } else {
            info!(
                "Mail sent (dry run; cfg:mail_enabled=false): subject={:?} to={:?}",
                subject, to
            );
            Ok(None)
        }
    }
}

impl<P, T> DatabaseMigrator for AppState<P, T>
where
    P: DatabaseMigrator + Send + Sync,
    T: Send + Sync,
{
    async fn migrate_main_db(&self) -> error::RepositoryResult<()> {
        self.pool_manager().migrate_main_db().await
    }
    async fn migrate_tenant_db(&self, tenant_id: uuid::Uuid) -> RepositoryResult<()> {
        self.pool_manager().migrate_tenant_db(tenant_id).await
    }
    async fn migrate_all_tenant_dbs(&self, tenants: &[Tenant]) -> error::RepositoryResult<()> {
        self.pool_manager().migrate_all_tenant_dbs(tenants).await
    }
}

impl<P, T> PoolManager for AppState<P, T>
where
    P: PoolManager + Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    fn get_main_pool(&self) -> Arc<PgPool> {
        self.pool_manager().get_main_pool()
    }
    fn get_tenant_pool(&self, tenant_id: Uuid) -> RepositoryResult<Arc<PgPool>> {
        self.pool_manager().get_tenant_pool(tenant_id)
    }
    async fn add_tenant_pool(
        &self,
        tenant_id: Uuid,
        config: &BasicDatabaseConfig,
    ) -> RepositoryResult<Uuid> {
        self.pool_manager().add_tenant_pool(tenant_id, config).await
    }
    async fn delete_tenant_pool(&self, tenant_id: Uuid) -> RepositoryResult<()> {
        self.pool_manager().delete_tenant_pool(tenant_id).await
    }
}

impl<P, T> ManagerRepositoryProvider for AppState<P, T>
where
    P: PoolManager,
    T: Send + Sync,
{
}

impl<P, T> TenantRepositoryProvider for AppState<P, T>
where
    P: PoolManager,
    T: Send + Sync,
{
}

pub trait AppStateInterface:
    ConfigProvider<Cfg = AppConfig>
    + crate::access::repository::AccessRepositoryProvider
    + MailTransporter
    + DatabaseMigrator
    + PoolManager
    + ManagerRepositoryProvider
    + TenantRepositoryProvider
    + 'static
{
}

impl<P, T> crate::access::repository::AccessRepositoryProvider for AppState<P, T>
where
    P: PoolManager + Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    fn self_service_companies(&self) -> bool {
        self.config.instance().allow_self_service_company_creation
    }
    fn two_factor_policy(&self) -> crate::access::check::TwoFactorPolicy {
        crate::access::check::TwoFactorPolicy::with_grace_hours(
            self.config.auth().two_factor_grace_hours(),
        )
    }
}

impl<P, T> AppStateInterface for AppState<P, T>
where
    P: PoolManager + DatabaseMigrator,
    T: AsyncTransport<Ok = Response, Error = Error> + Send + Sync,
{
}

#[derive(Debug, Error)]
pub struct CommonBuilderError(String);

impl From<UninitializedFieldError> for CommonBuilderError {
    fn from(value: UninitializedFieldError) -> Self {
        Self(value.to_string())
    }
}

impl Display for CommonBuilderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub static TEST_TIME: LazyLock<DateTime<Utc>> =
    LazyLock::new(|| "2026-01-02T11:11:11Z".parse().unwrap());
pub static TEST_TZ: LazyLock<Tz> = LazyLock::new(|| "Europe/Budapest".parse().unwrap());
pub static TEST_TIME_TZ: LazyLock<String> = LazyLock::new(|| {
    TEST_TIME
        .with_timezone(&*TEST_TZ)
        .format(&format!("%Y. %m. %d. %H:%M:%S ({})", *TEST_TZ))
        .to_string()
});

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::*;
    use error::RepositoryError;
    use mockall::mock;

    /// Handler tests run as a user with every permission (report mode logs
    /// nothing); the access tests use their own state.
    impl crate::access::repository::AccessRepositoryProvider for MockAppState {
        fn access_repo(
            &self,
            _tenant_id: Uuid,
        ) -> RepositoryResult<Arc<dyn crate::access::repository::AccessRepository + Send + Sync>>
        {
            Ok(Arc::new(crate::access::repository::AllowAll))
        }
        fn membership_repo(
            &self,
        ) -> Arc<dyn crate::access::repository::MembershipRepository + Send + Sync> {
            Arc::new(crate::access::repository::AllowAll)
        }
        fn two_factor_policy(&self) -> crate::access::check::TwoFactorPolicy {
            crate::access::check::TwoFactorPolicy::off()
        }
    }

    mock!(
        pub AppState {}
        impl Debug for AppState {
            fn fmt<'a>(&self, f: &mut std::fmt::Formatter<'a> ) -> std::fmt::Result;
        }
        impl ConfigProvider for AppState {
            type Cfg = AppConfig;
            fn config(&self) -> &<Self as ConfigProvider>::Cfg;
        }
        impl MailTransporter for AppState {
            async fn send(&self, message: Message) -> Result<Option<Response>, Error>;
        }
        impl PoolManager for AppState {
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
        impl DatabaseMigrator for AppState {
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
        impl ManagerRepositoryProvider for AppState {
            fn auth_repo(
                &self,
            ) -> Arc<dyn AuthRepository + Send + Sync>;
            fn tenants_repo(
                &self,
            ) -> Arc<dyn TenantsRepository + Send + Sync>;
            fn manager_users_repo(
                &self,
            ) -> Arc<dyn ManagerUsersRepository + Send + Sync>;
            fn two_factor_repo(
                &self,
            ) -> Arc<dyn crate::manager::two_factor::repository::TwoFactorRepository + Send + Sync>;
        }
        impl TenantRepositoryProvider for AppState {
            fn countries_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn CountriesRepository + Send + Sync>>;
            fn accounting_reports_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn AccountingReportsRepository + Send + Sync>>;
            fn journal_entries_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn JournalEntriesRepository + Send + Sync>>;
            fn invoicing_settings_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn InvoicingSettingsRepository + Send + Sync>>;
            fn vat_returns_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn VatReturnsRepository + Send + Sync>>;
            fn vat_listings_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn VatListingsRepository + Send + Sync>>;
            fn year_end_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn YearEndRepository + Send + Sync>>;
            fn fiches_28150_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn Fiches28150Repository + Send + Sync>>;
            fn annual_accounts_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn AnnualAccountsRepository + Send + Sync>>;
            fn opening_balances_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn OpeningBalancesRepository + Send + Sync>>;
            fn sales_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn SalesRepository + Send + Sync>>;
            fn quotes_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn QuotesRepository + Send + Sync>>;
            fn invoices_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn InvoicesRepository + Send + Sync>>;
            fn sales_orders_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn SalesOrdersRepository + Send + Sync>>;
            fn delivery_notes_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn DeliveryNotesRepository + Send + Sync>>;
            fn purchase_invoices_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn PurchaseInvoicesRepository + Send + Sync>>;
            fn bank_statements_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn BankStatementsRepository + Send + Sync>>;
            fn journals_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn JournalsRepository + Send + Sync>>;
            fn fiscal_years_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn FiscalYearsRepository + Send + Sync>>;
            fn accounts_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn AccountsRepository + Send + Sync>>;
            fn activity_feed_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn ActivityFeedRepository + Send + Sync>>;
            fn address_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn AddressRepository + Send + Sync>>;
            fn comments_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn CommentsRepository + Send + Sync>>;
            fn currencies_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn CurrenciesRepository + Send + Sync>>;
            fn customers_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn CustomersRepository + Send + Sync>>;
            fn handover_and_acceptance_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn HandoverAndAcceptanceRepository + Send + Sync>>;
            fn inventory_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn InventoryRepository + Send + Sync>>;
            fn inventory_movements_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn InventoryMovementsRepository + Send + Sync>>;
            fn inventory_reservations_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn InventoryReservationsRepository + Send + Sync>>;
            fn owner_profile_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn OwnerProfileRepository + Send + Sync>>;
            fn peppol_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn PeppolRepository + Send + Sync>>;
            fn products_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn ProductsRepository + Send + Sync>>;
            fn services_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn ServicesRepository + Send + Sync>>;
            fn tasks_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn TasksRepository + Send + Sync>>;
            fn taxes_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn TaxesRepository + Send + Sync>>;
            fn tenant_users_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn TenantUsersRepository + Send + Sync>>;
            fn warehouses_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn WarehousesRepository + Send + Sync>>;
            fn worksheets_repo(
                &self,
                tenant_id: Uuid,
            ) -> RepositoryResult<Arc<dyn WorksheetsRepository + Send + Sync>>;
        }
        impl AppStateInterface for AppState {}
    );
}
