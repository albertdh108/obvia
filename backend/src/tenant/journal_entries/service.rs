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
use crate::common::i18n::tr_format;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryLineError, JournalEntryUserInput, ReverseInput,
};
use crate::tenant::journal_entries::model::{JournalEntry, JournalEntryFull, JournalEntryResolved};
use crate::tenant::journal_entries::rules::check_postable;
use crate::tenant::journal_entries::types::journal_entry::{
    JournalEntryFilterBy, JournalEntryOrderBy,
};
use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
use chrono::NaiveDate;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub const JOURNAL_NOT_FOUND: &str = "A napló nem található";
pub const JOURNAL_INACTIVE: &str = "Ez a napló nem aktív";
pub const NO_FISCAL_YEAR: &str = "Ehhez a dátumhoz nincs üzleti év";
pub const CLOSED_FISCAL_YEAR: &str = "Lezárt üzleti évben nem lehet könyvelni";
pub const ACCOUNT_NOT_FOUND: &str = "A számla nem található";
pub const POSTED_IMMUTABLE: &str = "Véglegesített könyvelés nem módosítható és nem törölhető";
pub const ALREADY_POSTED: &str = "Ez a könyvelés már véglegesítve van";
pub const ONLY_POSTED_REVERSIBLE: &str = "Csak véglegesített könyvelés sztornózható";
pub const ALREADY_REVERSED: &str = "Ez a könyvelés már sztornózva van";
pub const UNUSABLE_ACCOUNT_ON_LINE: &str = "Egy sor nem könyvelhető vagy inaktív számlát használ";
pub const REVERSAL_DESCRIPTION: &str = "Sztornó: {0}";

pub trait JournalEntriesService {
    fn insert(
        &self,
        payload: &JournalEntryUserInput,
    ) -> impl Future<Output = AccountingServiceResult<JournalEntry>> + Send;
    fn get_full(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<JournalEntryFull>> + Send;
    fn update(
        &self,
        payload: &JournalEntryUserInput,
    ) -> impl Future<Output = AccountingServiceResult<JournalEntry>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn post(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<JournalEntry>> + Send;
    fn reverse(
        &self,
        payload: &ReverseInput,
    ) -> impl Future<Output = AccountingServiceResult<JournalEntry>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<JournalEntryOrderBy, JournalEntryFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<JournalEntryResolved>)>> + Send;
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    /// The open fiscal year that contains `date`, or the field error.
    async fn open_fiscal_year_for(&self, date: NaiveDate) -> AccountingServiceResult<Uuid> {
        match self
            .module()
            .fiscal_years_repo(self.active_tenant()?)?
            .find_containing(date)
            .await?
        {
            None => Err(AccountingServiceError::Fields(
                json!({"entry_date": NO_FISCAL_YEAR}),
            )),
            Some(year) if !year.is_open() => Err(AccountingServiceError::Fields(
                json!({"entry_date": CLOSED_FISCAL_YEAR}),
            )),
            Some(year) => Ok(year.id),
        }
    }

    /// Per line: none, or the reason its account cannot be used.
    async fn account_problems(
        &self,
        account_ids: &[Uuid],
    ) -> AccountingServiceResult<Vec<Option<&'static str>>> {
        let mut unique: Vec<Uuid> = account_ids.to_vec();
        unique.sort();
        unique.dedup();
        let accounts: HashMap<Uuid, (bool, bool)> = self
            .module()
            .accounts_repo(self.active_tenant()?)?
            .get_by_ids(unique)
            .await?
            .into_iter()
            .map(|a| (a.id, (a.is_active, a.allows_posting)))
            .collect();
        Ok(account_ids
            .iter()
            .map(|id| match accounts.get(id) {
                None => Some(ACCOUNT_NOT_FOUND),
                Some((true, true)) => None,
                Some(_) => Some(ACCOUNT_UNUSABLE),
            })
            .collect())
    }

    /// Checks a draft against the journals, fiscal years and accounts and
    /// returns the fiscal year it belongs to.
    async fn check_draft(&self, payload: &JournalEntryUserInput) -> AccountingServiceResult<Uuid> {
        let mut fields = Map::new();
        match self
            .module()
            .journals_repo(self.active_tenant()?)?
            .get_by_id(payload.journal_id)
            .await
        {
            Ok(journal) if !journal.is_active => {
                fields.insert("journal_id".into(), JOURNAL_INACTIVE.into());
            }
            Ok(_) => {}
            Err(RepositoryError::Database(sqlx::Error::RowNotFound)) => {
                fields.insert("journal_id".into(), JOURNAL_NOT_FOUND.into());
            }
            Err(e) => return Err(e.into()),
        }
        let fiscal_year = match self.open_fiscal_year_for(payload.entry_date).await {
            Ok(id) => Some(id),
            Err(AccountingServiceError::Fields(Value::Object(year_fields))) => {
                fields.extend(year_fields);
                None
            }
            Err(e) => return Err(e),
        };
        let account_ids: Vec<Uuid> = payload.lines.iter().map(|l| l.account_id).collect();
        let problems = self.account_problems(&account_ids).await?;
        if problems.iter().any(Option::is_some) {
            let line_errors: Vec<Option<JournalEntryLineError>> = problems
                .into_iter()
                .map(|problem| {
                    problem.map(|message| JournalEntryLineError {
                        account_id: Some(message.to_string()),
                        ..Default::default()
                    })
                })
                .collect();
            fields.insert("line_errors".into(), json!(line_errors));
        }
        match fiscal_year {
            Some(id) if fields.is_empty() => Ok(id),
            _ => Err(AccountingServiceError::Fields(Value::Object(fields))),
        }
    }
}

impl<'a, T> JournalEntriesService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn insert(
        &self,
        payload: &JournalEntryUserInput,
    ) -> AccountingServiceResult<JournalEntry> {
        let fiscal_year_id = self.check_draft(payload).await?;
        Ok(self
            .module()
            .journal_entries_repo(self.active_tenant()?)?
            .insert_draft(payload.clone(), fiscal_year_id, self.claims()?.sub())
            .await?)
    }

    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<JournalEntryFull> {
        Ok(self
            .module()
            .journal_entries_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn update(
        &self,
        payload: &JournalEntryUserInput,
    ) -> AccountingServiceResult<JournalEntry> {
        let Some(id) = payload.id else {
            return Err(AccountingServiceError::UnprocessableEntry(
                "Az azonosító megadása kötelező!",
            ));
        };
        let repo = self.module().journal_entries_repo(self.active_tenant()?)?;
        if repo.get_by_id(id).await?.is_posted() {
            return Err(AccountingServiceError::Rule(POSTED_IMMUTABLE));
        }
        let fiscal_year_id = self.check_draft(payload).await?;
        Ok(repo.update_draft(payload.clone(), fiscal_year_id).await?)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().journal_entries_repo(self.active_tenant()?)?;
        if repo.get_by_id(id).await?.is_posted() {
            return Err(AccountingServiceError::Rule(POSTED_IMMUTABLE));
        }
        Ok(repo.delete_draft(id).await?)
    }

    async fn post(&self, id: Uuid) -> AccountingServiceResult<JournalEntry> {
        let repo = self.module().journal_entries_repo(self.active_tenant()?)?;
        let full = repo.get_full(id).await?;
        if full.entry.status == "posted" {
            return Err(AccountingServiceError::Rule(ALREADY_POSTED));
        }
        if let Err(message) = check_postable(full.lines.iter().map(|l| (&l.debit, &l.credit))) {
            return Err(AccountingServiceError::Fields(json!({"lines": message})));
        }
        let account_ids: Vec<Uuid> = full.lines.iter().map(|l| l.account_id).collect();
        if self
            .account_problems(&account_ids)
            .await?
            .iter()
            .any(Option::is_some)
        {
            return Err(AccountingServiceError::Fields(
                json!({"lines": UNUSABLE_ACCOUNT_ON_LINE}),
            ));
        }
        let year = self
            .module()
            .fiscal_years_repo(self.active_tenant()?)?
            .get_by_id(full.entry.fiscal_year_id)
            .await?;
        if !year.is_open() || !year.contains(full.entry.entry_date) {
            return Err(AccountingServiceError::Rule(CLOSED_FISCAL_YEAR));
        }
        Ok(repo.post(id, self.claims()?.sub()).await?)
    }

    async fn reverse(&self, payload: &ReverseInput) -> AccountingServiceResult<JournalEntry> {
        let repo = self.module().journal_entries_repo(self.active_tenant()?)?;
        let original = repo.get_full(payload.id).await?;
        if original.entry.status != "posted" {
            return Err(AccountingServiceError::Rule(ONLY_POSTED_REVERSIBLE));
        }
        if original.entry.reversed_by_id.is_some() {
            return Err(AccountingServiceError::Rule(ALREADY_REVERSED));
        }
        let fiscal_year_id = self.open_fiscal_year_for(payload.entry_date).await?;
        let description = tr_format(
            REVERSAL_DESCRIPTION,
            original.entry.display_number.clone().unwrap_or_default(),
        );
        Ok(repo
            .reverse(
                payload.id,
                payload.entry_date,
                fiscal_year_id,
                description,
                self.claims()?.sub(),
            )
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<JournalEntryOrderBy, JournalEntryFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<JournalEntryResolved>)> {
        Ok(self
            .module()
            .journal_entries_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }
}
