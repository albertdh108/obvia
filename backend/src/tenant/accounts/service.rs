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

use crate::common::AppStateInterface;
use crate::common::dto::PaginatorMeta;
use crate::common::error::RepositoryError;
use crate::common::i18n;
use crate::common::model::SelectOption;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::countries::middleware::UNAVAILABLE;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::accounts::dto::user_input::{AccountUserInput, LoadTemplateInput};
use crate::tenant::accounts::model::{Account, AccountResolved, LoadTemplateResult};
use crate::tenant::accounts::template::{TemplateAccount, accounts_for, template_known};
use crate::tenant::accounts::types::account::{AccountFilterBy, AccountOrderBy};
use uuid::Uuid;

const DUPLICATE_CODE: &str = "Ezzel a számlaszámmal már létezik főkönyvi számla";

pub trait AccountsService {
    fn insert(
        &self,
        payload: &AccountUserInput,
    ) -> impl Future<Output = AccountingServiceResult<Account>> + Send;
    fn get(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<Account>> + Send;
    fn get_resolved(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<AccountResolved>> + Send;
    fn update(
        &self,
        payload: &AccountUserInput,
    ) -> impl Future<Output = AccountingServiceResult<Account>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<AccountOrderBy, AccountFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<AccountResolved>)>> + Send;
    fn get_select_list_items(
        &self,
    ) -> impl Future<Output = AccountingServiceResult<Vec<SelectOption>>> + Send;
    fn load_template(
        &self,
        payload: &LoadTemplateInput,
    ) -> impl Future<Output = AccountingServiceResult<LoadTemplateResult>> + Send;
}

impl<'a, T> AccountsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn insert(&self, payload: &AccountUserInput) -> AccountingServiceResult<Account> {
        self.module()
            .accounts_repo(self.active_tenant()?)?
            .insert(payload.clone(), self.claims()?.sub())
            .await
            .map_err(AccountingServiceError::duplicate_or(DUPLICATE_CODE, "code"))
    }

    async fn get(&self, id: Uuid) -> AccountingServiceResult<Account> {
        Ok(self
            .module()
            .accounts_repo(self.active_tenant()?)?
            .get_by_id(id)
            .await?)
    }

    async fn get_resolved(&self, id: Uuid) -> AccountingServiceResult<AccountResolved> {
        Ok(self
            .module()
            .accounts_repo(self.active_tenant()?)?
            .get_resolved_by_id(id)
            .await?)
    }

    async fn update(&self, payload: &AccountUserInput) -> AccountingServiceResult<Account> {
        let Some(id) = payload.id.as_uuid() else {
            return Err(AccountingServiceError::UnprocessableEntry(
                "Az azonosító megadása kötelező!",
            ));
        };
        let repo = self.module().accounts_repo(self.active_tenant()?)?;
        let current = repo.get_by_id(id).await?;
        let new_code = payload.code.as_str().map_err(RepositoryError::from)?;
        if current.code != new_code && repo.is_used(id).await? {
            return Err(AccountingServiceError::Rule(
                "Egy már használt számla száma nem módosítható",
            ));
        }
        repo.update(payload.clone())
            .await
            .map_err(AccountingServiceError::duplicate_or(DUPLICATE_CODE, "code"))
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().accounts_repo(self.active_tenant()?)?;
        if repo.is_used(id).await? {
            return Err(AccountingServiceError::Rule(
                "Egy már használt számla nem törölhető, csak inaktiválható",
            ));
        }
        Ok(repo.delete_by_id(id).await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<AccountOrderBy, AccountFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<AccountResolved>)> {
        Ok(self
            .module()
            .accounts_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn get_select_list_items(&self) -> AccountingServiceResult<Vec<SelectOption>> {
        Ok(self
            .module()
            .accounts_repo(self.active_tenant()?)?
            .get_select_list_items()
            .await?)
    }

    async fn load_template(
        &self,
        payload: &LoadTemplateInput,
    ) -> AccountingServiceResult<LoadTemplateResult> {
        let tenant_id = self.active_tenant()?;
        let pack = crate::countries::company_pack(self.module(), tenant_id).await?;
        let source = pack
            .chart_template(&payload.template, crate::countries::eu::today())
            .ok_or(AccountingServiceError::Rule(
                if template_known(&payload.template) {
                    UNAVAILABLE
                } else {
                    "Ismeretlen számlatükör-sablon"
                },
            ))?;
        let template: Vec<TemplateAccount> = serde_json::from_str(source)
            .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        let accounts = accounts_for(&template, i18n::current());
        let added = self
            .module()
            .accounts_repo(tenant_id)?
            .insert_missing(accounts, self.claims()?.sub())
            .await?;
        Ok(LoadTemplateResult { added })
    }
}
