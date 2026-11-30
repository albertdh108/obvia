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
use crate::common::model::SelectOption;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::fiscal_years::dto::user_input::FiscalYearUserInput;
use crate::tenant::fiscal_years::model::{FiscalYear, FiscalYearResolved};
use crate::tenant::fiscal_years::types::fiscal_year::{FiscalYearFilterBy, FiscalYearOrderBy};
use serde_json::json;
use uuid::Uuid;

pub const OVERLAP: &str = "Az üzleti év átfedésben van egy másik üzleti évvel";
pub const CLOSED: &str = "Lezárt üzleti év nem módosítható";
pub const DATES_FIXED: &str = "Az üzleti év dátumai nem módosíthatók, mert már vannak könyvelései";
pub const HAS_ENTRIES: &str = "Könyveléssel rendelkező üzleti év nem törölhető";
pub const ALREADY_CLOSED: &str = "Az üzleti év már le van zárva";
pub const NAME_FIXED: &str =
    "Véglegesített könyvelésekkel rendelkező üzleti év neve nem módosítható";
pub const HAS_DRAFTS: &str = "Az üzleti év nem zárható le, amíg vázlat könyvelések vannak benne";
const DUPLICATE_NAME: &str = "Ezzel a névvel már létezik üzleti év";

pub trait FiscalYearsService {
    fn insert(
        &self,
        payload: &FiscalYearUserInput,
    ) -> impl Future<Output = AccountingServiceResult<FiscalYear>> + Send;
    fn get_resolved(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<FiscalYearResolved>> + Send;
    fn update(
        &self,
        payload: &FiscalYearUserInput,
    ) -> impl Future<Output = AccountingServiceResult<FiscalYear>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn close(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<FiscalYear>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<FiscalYearOrderBy, FiscalYearFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<FiscalYearResolved>)>> + Send;
    fn get_select_list_items(
        &self,
    ) -> impl Future<Output = AccountingServiceResult<Vec<SelectOption>>> + Send;
}

impl<'a, T> FiscalYearsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn insert(&self, payload: &FiscalYearUserInput) -> AccountingServiceResult<FiscalYear> {
        let repo = self.module().fiscal_years_repo(self.active_tenant()?)?;
        if repo
            .overlaps(payload.start_date, payload.end_date, None)
            .await?
        {
            return Err(AccountingServiceError::Fields(
                json!({"start_date": OVERLAP, "end_date": OVERLAP}),
            ));
        }
        repo.insert(payload.clone(), self.claims()?.sub())
            .await
            .map_err(AccountingServiceError::duplicate_or(DUPLICATE_NAME, "name"))
    }

    async fn get_resolved(&self, id: Uuid) -> AccountingServiceResult<FiscalYearResolved> {
        Ok(self
            .module()
            .fiscal_years_repo(self.active_tenant()?)?
            .get_resolved_by_id(id)
            .await?)
    }

    async fn update(&self, payload: &FiscalYearUserInput) -> AccountingServiceResult<FiscalYear> {
        let Some(id) = payload.id.as_uuid() else {
            return Err(AccountingServiceError::UnprocessableEntry(
                "Az azonosító megadása kötelező!",
            ));
        };
        let repo = self.module().fiscal_years_repo(self.active_tenant()?)?;
        let current = repo.get_by_id(id).await?;
        if !current.is_open() {
            return Err(AccountingServiceError::Rule(CLOSED));
        }
        // The name is part of every posted entry's number.
        let new_name = payload
            .name
            .as_str()
            .map_err(crate::common::error::RepositoryError::from)?;
        if current.name != new_name && repo.has_posted_entries(id).await? {
            return Err(AccountingServiceError::Rule(NAME_FIXED));
        }
        let dates_changed =
            current.start_date != payload.start_date || current.end_date != payload.end_date;
        if dates_changed && repo.has_entries(id).await? {
            return Err(AccountingServiceError::Rule(DATES_FIXED));
        }
        if dates_changed
            && repo
                .overlaps(payload.start_date, payload.end_date, Some(id))
                .await?
        {
            return Err(AccountingServiceError::Fields(
                json!({"start_date": OVERLAP, "end_date": OVERLAP}),
            ));
        }
        repo.update(payload.clone())
            .await
            .map_err(AccountingServiceError::duplicate_or(DUPLICATE_NAME, "name"))
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().fiscal_years_repo(self.active_tenant()?)?;
        let current = repo.get_by_id(id).await?;
        if !current.is_open() {
            return Err(AccountingServiceError::Rule(CLOSED));
        }
        if repo.has_entries(id).await? {
            return Err(AccountingServiceError::Rule(HAS_ENTRIES));
        }
        Ok(repo.delete_by_id(id).await?)
    }

    async fn close(&self, id: Uuid) -> AccountingServiceResult<FiscalYear> {
        let repo = self.module().fiscal_years_repo(self.active_tenant()?)?;
        let current = repo.get_by_id(id).await?;
        if !current.is_open() {
            return Err(AccountingServiceError::Rule(ALREADY_CLOSED));
        }
        if repo.has_drafts(id).await? {
            return Err(AccountingServiceError::Rule(HAS_DRAFTS));
        }
        Ok(repo.close(id, self.claims()?.sub()).await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<FiscalYearOrderBy, FiscalYearFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<FiscalYearResolved>)> {
        Ok(self
            .module()
            .fiscal_years_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn get_select_list_items(&self) -> AccountingServiceResult<Vec<SelectOption>> {
        Ok(self
            .module()
            .fiscal_years_repo(self.active_tenant()?)?
            .get_select_list_items()
            .await?)
    }
}
