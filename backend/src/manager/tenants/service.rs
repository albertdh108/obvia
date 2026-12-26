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

use crate::common::AppStateInterface;
use crate::common::config::database_config::BasicDatabaseConfig;
use crate::common::database::{DatabaseMigrator, PoolManager};
use crate::common::dto::PaginatorMeta;
use crate::common::error::RepositoryError;
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::query_parser::ResourceQuery;
use crate::common::service::{BaseService, BaseServiceError};
use crate::common::utils::generate_string_csprng;
use crate::common::value_object::ValueObjectError;
use crate::manager::tenants::dto::{CreateTenant, NewTokenResponse, PublicTenant, TenantIdRequest};
use crate::manager::tenants::model::Tenant;
use crate::manager::tenants::types::{TenantFilterBy, TenantOrderBy};
use axum::http::StatusCode;
use serde_json::json;
use thiserror::Error;
use tracing::Level;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum TenantsServiceError {
    #[error("Repository error: {0}")]
    Repository(#[from] RepositoryError),

    #[error("Config error: {0}")]
    Config(String),

    #[error("Hozzáférés megtagadva!")]
    Unauthorized,

    #[error("Token error: {0}")]
    Token(String),

    #[error("rng error")]
    RngError,

    /// Within the legal retention period; until this day (none: no
    /// period known).
    #[error("company kept until {0:?}")]
    Retained(Option<chrono::NaiveDate>),

    #[error("ValueObjectError {0}")]
    ValueObjectError(#[from] ValueObjectError),
}

impl From<BaseServiceError> for TenantsServiceError {
    fn from(value: BaseServiceError) -> Self {
        match value {
            BaseServiceError::Unauthorized => TenantsServiceError::Unauthorized,
        }
    }
}

impl From<TenantsServiceError> for AppError {
    fn from(value: TenantsServiceError) -> Self {
        match value {
            TenantsServiceError::Unauthorized => Self::new(
                Level::DEBUG,
                StatusCode::UNAUTHORIZED,
                AppErrorVisibility::UserFacing,
                json!({"message": value.to_string()}),
            ),
            TenantsServiceError::Retained(until) => Self::new(
                Level::DEBUG,
                StatusCode::CONFLICT,
                AppErrorVisibility::UserFacing,
                json!({
                    "message": crate::retention::COMPANY_KEPT,
                    "retained_until": until.map(|d| d.to_string()),
                }),
            ),
            TenantsServiceError::Repository(RepositoryError::Database(
                sqlx::Error::RowNotFound,
            )) => Self::new(
                Level::DEBUG,
                StatusCode::NOT_FOUND,
                AppErrorVisibility::UserFacing,
                json!({"message": "Nem található"}),
            ),
            _ => Self::new(
                Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": value.to_string()}),
            ),
        }
    }
}

type TenantsServiceResult<T> = Result<T, TenantsServiceError>;

pub trait TenantService {
    fn create_managed(
        &self,
        payload: &CreateTenant,
    ) -> impl Future<Output = TenantsServiceResult<Tenant>> + Send;
    fn get_paged(
        &self,
        get_query: &ResourceQuery<TenantOrderBy, TenantFilterBy>,
    ) -> impl Future<Output = TenantsServiceResult<(PaginatorMeta, Vec<PublicTenant>)>> + Send;
    fn get(&self, uuid: Uuid) -> impl Future<Output = TenantsServiceResult<PublicTenant>> + Send;
    fn activate(
        &self,
        payload: &TenantIdRequest,
    ) -> impl Future<Output = TenantsServiceResult<NewTokenResponse>> + Send;
    fn delete(
        &self,
        uuid: Uuid,
    ) -> impl Future<Output = TenantsServiceResult<NewTokenResponse>> + Send;
}

impl<'a, T> TenantService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn create_managed(&self, payload: &CreateTenant) -> TenantsServiceResult<Tenant> {
        let config = self.module().config();
        let uuid = Uuid::now_v7();
        let db_config = BasicDatabaseConfig {
            host: config.main_database().host.clone(),
            port: config.main_database().port,
            username: format!("tenant_{}", uuid.to_string().replace("-", "")),
            password: generate_string_csprng(40).map_err(|_| TenantsServiceError::RngError)?,
            database: format!("tenant_{}", uuid.to_string().replace("-", "")),
            max_pool_size: None,
            ssl_mode: Some(String::from("disable")),
        };

        let tenant = self
            .module()
            .tenants_repo()
            .setup_managed(
                uuid,
                payload.name.as_str()?,
                &db_config,
                self.claims()?,
                config,
            )
            .await?;

        PoolManager::add_tenant_pool(
            self.module(),
            tenant.id,
            &BasicDatabaseConfig::try_from(&tenant).map_err(TenantsServiceError::Config)?,
        )
        .await?;

        DatabaseMigrator::migrate_tenant_db(self.module(), tenant.id).await?;

        let manager_user = self
            .module()
            .manager_users_repo()
            .get_by_uuid(self.claims()?.sub())
            .await?;

        let member = crate::access::repository::Member {
            user_id: manager_user.id,
            role: "owner".into(),
            email: manager_user.email.clone(),
            first_name: manager_user.first_name.clone(),
            last_name: manager_user.last_name.clone(),
            phone: manager_user.phone.clone(),
            status: manager_user.status.clone(),
            locale: manager_user.locale.clone(),
            email_verified_at: manager_user.email_verified_at,
        };
        self.module()
            .tenant_users_repo(tenant.id)?
            .insert_from_manager(manager_user.into())
            .await?;

        // The creator becomes bedrijfsbeheerder (docs/access-control.md).
        // The company exists by now: a failure is logged, not returned, and
        // the next start sets the roles up (prepare is idempotent).
        let company = crate::access::repository::CompanyMembers {
            created_by: member.user_id,
            members: vec![member],
        };
        // The default set of modules of a new company (ADR 0017); a
        // failure leaves every module active, as for an existing company.
        if let Ok(repo) = self.module().access_repo(tenant.id)
            && let Err(e) = repo.new_company_modules().await
        {
            tracing::error!("modules of new company {} not set: {e}", tenant.id);
        }
        let prepared = match self.module().access_repo(tenant.id) {
            Ok(repo) => repo.prepare(&company).await,
            Err(e) => Err(e),
        };
        match prepared {
            Ok(report) if report.problems.is_empty() => {}
            Ok(report) => tracing::error!(
                "Roles of new company {} not set up: {:?}",
                tenant.id,
                report.problems
            ),
            Err(e) => tracing::error!("Roles of new company {} not set up: {e}", tenant.id),
        }

        Ok(tenant)
    }

    async fn get_paged(
        &self,
        get_query: &ResourceQuery<TenantOrderBy, TenantFilterBy>,
    ) -> TenantsServiceResult<(PaginatorMeta, Vec<PublicTenant>)> {
        let (meta, data) = self
            .module()
            .tenants_repo()
            .get_all_by_user_id(self.claims()?.sub(), get_query)
            .await?;
        let mut public_tenants = vec![];
        for tenant in data {
            public_tenants.push(PublicTenant::from(tenant))
        }
        Ok((meta, public_tenants))
    }

    /// One company of the user; the handler checks the membership first.
    async fn get(&self, uuid: Uuid) -> TenantsServiceResult<PublicTenant> {
        Ok(PublicTenant::from(
            self.module().tenants_repo().get_by_uuid(uuid).await?,
        ))
    }

    async fn activate(&self, payload: &TenantIdRequest) -> TenantsServiceResult<NewTokenResponse> {
        let user_tenant = self
            .module()
            .tenants_repo()
            .get_user_active_tenant_by_id(self.claims()?.sub(), payload.uuid)
            .await?
            .ok_or(TenantsServiceError::Unauthorized)?;
        let claims = self
            .claims()?
            .clone()
            .set_active_tenant(Some(user_tenant.tenant_id));

        Ok(NewTokenResponse {
            token: claims
                .to_token(self.module().config().auth())
                .map_err(TenantsServiceError::Token)?,
            claims,
        })
    }

    async fn delete(&self, uuid: Uuid) -> TenantsServiceResult<NewTokenResponse> {
        let claims = self.claims()?.clone();
        // Legal retention (crate::retention): read from the company's own
        // database before anything is changed; an error refuses too.
        let retention = self.module().retention_repo(uuid)?;
        let today = chrono::Utc::now().date_naive();
        if let crate::retention::Verdict::Kept(until) =
            crate::retention::check_company_delete(retention.as_ref(), today).await?
        {
            return Err(TenantsServiceError::Retained(until));
        }
        self.module()
            .tenants_repo()
            .delete(uuid, claims.sub())
            .await?;
        let claims = if let Some(active_tenant) = claims.active_tenant()
            && active_tenant == uuid
        {
            claims.set_active_tenant(None)
        } else {
            claims
        };

        self.module().delete_tenant_pool(uuid).await?;

        Ok(NewTokenResponse {
            token: claims
                .to_token(self.module().config().auth())
                .map_err(TenantsServiceError::Token)?,
            claims,
        })
    }
}
