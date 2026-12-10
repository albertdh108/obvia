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
use crate::common::i18n::tr;
use crate::common::model::SelectOption;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::journals::dto::user_input::JournalUserInput;
use crate::tenant::journals::model::{CreateDefaultsResult, Journal, JournalResolved, NewJournal};
use crate::tenant::journals::types::journal::{JournalFilterBy, JournalOrderBy};
use serde_json::json;
use uuid::Uuid;

pub const ACCOUNT_UNUSABLE: &str = "Ez a számla nem könyvelhető vagy nem aktív";
pub const HAS_ENTRIES: &str = "Könyveléssel rendelkező napló nem törölhető";
pub const TYPE_FIXED: &str = "Könyveléssel rendelkező napló típusa nem módosítható";
pub const CODE_FIXED: &str = "Véglegesített könyvelésekkel rendelkező napló kódja nem módosítható";
const DUPLICATE_CODE: &str = "Ezzel a kóddal már létezik napló";
pub const DUPLICATE_IBAN: &str = "Ehhez az IBAN-hoz már tartozik napló";

/// A unique violation on the IBAN or, otherwise, on the code.
fn duplicate(error: crate::common::error::RepositoryError) -> AccountingServiceError {
    if error.is_unique_violation() && error.constraint() == Some("accounting_journals_iban_key") {
        AccountingServiceError::Duplicate {
            message: DUPLICATE_IBAN,
            field: "iban",
        }
    } else {
        AccountingServiceError::duplicate_or(DUPLICATE_CODE, "code")(error)
    }
}

/// The standard sale, purchase, miscellaneous and opening journals, with
/// codes and names in the language of the request (nl: VER, AAN, DIV, OPE;
/// fr: VEN, ACH, OD, OUV; en: SAL, PUR, MISC, OPE).
pub fn default_journals() -> Vec<NewJournal> {
    [
        ("ÉRT", "Értékesítés", "sale"),
        ("BESZ", "Beszerzés", "purchase"),
        ("VEGY", "Vegyes műveletek", "miscellaneous"),
        ("NYIT", "Nyitás", "opening"),
    ]
    .into_iter()
    .map(|(code, name, journal_type)| NewJournal {
        code: tr(code),
        name: tr(name),
        journal_type: journal_type.to_string(),
    })
    .collect()
}

pub trait JournalsService {
    fn insert(
        &self,
        payload: &JournalUserInput,
    ) -> impl Future<Output = AccountingServiceResult<Journal>> + Send;
    fn get_resolved(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<JournalResolved>> + Send;
    fn update(
        &self,
        payload: &JournalUserInput,
    ) -> impl Future<Output = AccountingServiceResult<Journal>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<JournalOrderBy, JournalFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<JournalResolved>)>> + Send;
    fn get_select_list_items(
        &self,
    ) -> impl Future<Output = AccountingServiceResult<Vec<SelectOption>>> + Send;
    fn create_defaults(
        &self,
    ) -> impl Future<Output = AccountingServiceResult<CreateDefaultsResult>> + Send;
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    /// The account of a financial journal must be active and allow posting.
    async fn check_journal_account(
        &self,
        payload: &JournalUserInput,
    ) -> AccountingServiceResult<()> {
        let Some(account_id) = payload.account_id.as_uuid() else {
            return Ok(());
        };
        let accounts = self
            .module()
            .accounts_repo(self.active_tenant()?)?
            .get_by_ids(vec![account_id])
            .await?;
        match accounts.first() {
            Some(account) if account.is_active && account.allows_posting => Ok(()),
            _ => Err(AccountingServiceError::Fields(
                json!({"account_id": ACCOUNT_UNUSABLE}),
            )),
        }
    }
}

impl<'a, T> JournalsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn insert(&self, payload: &JournalUserInput) -> AccountingServiceResult<Journal> {
        self.check_journal_account(payload).await?;
        self.module()
            .journals_repo(self.active_tenant()?)?
            .insert(payload.clone(), self.claims()?.sub())
            .await
            .map_err(duplicate)
    }

    async fn get_resolved(&self, id: Uuid) -> AccountingServiceResult<JournalResolved> {
        Ok(self
            .module()
            .journals_repo(self.active_tenant()?)?
            .get_resolved_by_id(id)
            .await?)
    }

    async fn update(&self, payload: &JournalUserInput) -> AccountingServiceResult<Journal> {
        let Some(id) = payload.id.as_uuid() else {
            return Err(AccountingServiceError::UnprocessableEntry(
                "Az azonosító megadása kötelező!",
            ));
        };
        self.check_journal_account(payload).await?;
        let repo = self.module().journals_repo(self.active_tenant()?)?;
        let current = repo.get_by_id(id).await?;
        let new_type = payload
            .journal_type
            .as_str()
            .map_err(crate::common::error::RepositoryError::from)?;
        if current.journal_type != new_type && repo.has_entries(id).await? {
            return Err(AccountingServiceError::Rule(TYPE_FIXED));
        }
        // The code is part of every posted entry's number.
        let new_code = payload
            .code
            .as_str()
            .map_err(crate::common::error::RepositoryError::from)?;
        if current.code != new_code && repo.has_posted_entries(id).await? {
            return Err(AccountingServiceError::Rule(CODE_FIXED));
        }
        repo.update(payload.clone()).await.map_err(duplicate)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().journals_repo(self.active_tenant()?)?;
        if repo.has_entries(id).await? {
            return Err(AccountingServiceError::Rule(HAS_ENTRIES));
        }
        Ok(repo.delete_by_id(id).await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<JournalOrderBy, JournalFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<JournalResolved>)> {
        Ok(self
            .module()
            .journals_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn get_select_list_items(&self) -> AccountingServiceResult<Vec<SelectOption>> {
        Ok(self
            .module()
            .journals_repo(self.active_tenant()?)?
            .get_select_list_items()
            .await?)
    }

    async fn create_defaults(&self) -> AccountingServiceResult<CreateDefaultsResult> {
        let added = self
            .module()
            .journals_repo(self.active_tenant()?)?
            .insert_defaults(default_journals(), self.claims()?.sub())
            .await?;
        Ok(CreateDefaultsResult { added })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::i18n::{Lang, scope};
    use pretty_assertions::assert_eq;

    async fn codes_and_names(lang: Lang) -> Vec<(String, String)> {
        scope(lang, async {
            default_journals()
                .into_iter()
                .map(|j| (j.code, j.name))
                .collect()
        })
        .await
    }

    #[tokio::test]
    async fn test_default_journals_follow_the_language() {
        let pairs = |items: &[(&str, &str)]| -> Vec<(String, String)> {
            items
                .iter()
                .map(|(c, n)| (c.to_string(), n.to_string()))
                .collect()
        };
        assert_eq!(
            codes_and_names(Lang::Nl).await,
            pairs(&[
                ("VER", "Verkopen"),
                ("AAN", "Aankopen"),
                ("DIV", "Diverse verrichtingen"),
                ("OPE", "Opening")
            ])
        );
        assert_eq!(
            codes_and_names(Lang::Fr).await,
            pairs(&[
                ("VEN", "Ventes"),
                ("ACH", "Achats"),
                ("OD", "Opérations diverses"),
                ("OUV", "Ouverture")
            ])
        );
        assert_eq!(
            codes_and_names(Lang::En).await,
            pairs(&[
                ("SAL", "Sales"),
                ("PUR", "Purchases"),
                ("MISC", "Miscellaneous"),
                ("OPE", "Opening")
            ])
        );
        assert_eq!(
            codes_and_names(Lang::Hu).await,
            pairs(&[
                ("ÉRT", "Értékesítés"),
                ("BESZ", "Beszerzés"),
                ("VEGY", "Vegyes műveletek"),
                ("NYIT", "Nyitás")
            ])
        );
    }
}
