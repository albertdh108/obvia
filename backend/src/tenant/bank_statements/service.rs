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
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::common::upload::FILE_EMPTY;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::bank_statements::coda;
use crate::tenant::bank_statements::dto::SuggestionChoice;
use crate::tenant::bank_statements::model::{
    BankStatementFull, BankStatementResolved, OpenDocument,
};
use crate::tenant::bank_statements::repository::{
    AllocateOutcome, AllocationRequest, AllocationTarget, DeleteOutcome, ImportOutcome,
    PostOutcome, UnallocateOutcome,
};
use crate::tenant::journal_entries::service::{
    ACCOUNT_NOT_FOUND, CLOSED_FISCAL_YEAR, JOURNAL_INACTIVE, NO_FISCAL_YEAR,
};
use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
use crate::tenant::sales::document::VersionInput;
use crate::tenant::sales::query::{BankStatementFilterBy, BankStatementOrderBy};
use serde_json::json;
use uuid::Uuid;

pub const UNKNOWN_ACCOUNT: &str = "Ehhez a bankszámlához nincs banki napló, előbb hozza létre: {0}";
pub const CURRENCY_MISMATCH: &str = "A kivonat pénzneme eltér a banki napló pénznemétől";
pub const STATEMENT_DUPLICATE: &str = "Ez a kivonat már be van olvasva: {0}";
pub const STATEMENT_CHANGED: &str = "A kivonat időközben módosult, töltse be újra";
pub const STATEMENT_POSTED: &str = "Könyvelt kivonat nem módosítható és nem törölhető";
pub const EARLIER_DRAFT: &str = "Előbb a napló korábbi kivonatát kell lekönyvelni";
pub const SUSPENSE_MISSING: &str = "Nincs beállítva függő tételek számlája (499)";
pub const NO_MOVEMENTS: &str = "A kivonaton nincs mozgás; törölje";
pub const EXCEEDS_LINE: &str = "Az összeg meghaladja a tétel még nem egyeztetett részét";
pub const EXCEEDS_OPEN: &str = "Az összeg meghaladja a dokumentum nyitott összegét";
pub const WRONG_DIRECTION: &str = "A tétel iránya nem illik ehhez a dokumentumhoz";
pub const DOCUMENT_NOT_FINAL: &str = "Csak végleges dokumentum egyeztethető";
pub const PAYMENT_AS_WHOLE: &str =
    "Egy fizetés egyeztetése egy könyvelt kivonaton nem vonható vissza tételenként";
pub const PART_OF_POSTING: &str = "Ez az egyeztetés a könyvelt kivonat része, nem vonható vissza";
pub const SUGGESTION_GONE: &str = "Ez a javaslat már nem érvényes, töltse be újra";
pub const FILE_TOO_LARGE: &str = "A fájl legfeljebb 5 MB lehet";
pub const STATEMENT_OLDER: &str =
    "A napló egy későbbi kivonata már le van könyvelve, ez nem olvasható be: {0}";
pub const FILE_NO_MOVEMENTS: &str = "A fájl kivonatain nincs mozgás, nincs mit beolvasni";

pub const MAX_CODA: usize = 5 * 1024 * 1024;

/// A CODA file to import.
#[derive(Clone, Debug, PartialEq)]
pub struct CodaUpload {
    pub file_name: String,
    pub data: Vec<u8>,
}

pub trait BankStatementsService {
    fn get_full(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<BankStatementFull>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<BankStatementOrderBy, BankStatementFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<BankStatementResolved>)>> + Send;
    /// The ids of the statements created.
    fn import(
        &self,
        upload: CodaUpload,
    ) -> impl Future<Output = AccountingServiceResult<Vec<Uuid>>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn post(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<BankStatementFull>> + Send;
    fn allocate(
        &self,
        request: AllocationRequest,
    ) -> impl Future<Output = AccountingServiceResult<BankStatementFull>> + Send;
    fn unallocate(
        &self,
        allocation_id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<BankStatementFull>> + Send;
    fn accept_suggestion(
        &self,
        choice: SuggestionChoice,
    ) -> impl Future<Output = AccountingServiceResult<BankStatementFull>> + Send;
    fn open_documents(
        &self,
        incoming: bool,
        customer_id: Option<Uuid>,
        search: Option<String>,
    ) -> impl Future<Output = AccountingServiceResult<Vec<OpenDocument>>> + Send;
}

fn file_error(message: String) -> AccountingServiceError {
    AccountingServiceError::Fields(json!({ "file": message }))
}

impl<'a, T> BankStatementsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<BankStatementFull> {
        Ok(self
            .module()
            .bank_statements_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<BankStatementOrderBy, BankStatementFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<BankStatementResolved>)> {
        Ok(self
            .module()
            .bank_statements_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn import(&self, upload: CodaUpload) -> AccountingServiceResult<Vec<Uuid>> {
        if upload.data.is_empty() {
            return Err(file_error(FILE_EMPTY.into()));
        }
        if upload.data.len() > MAX_CODA {
            return Err(file_error(FILE_TOO_LARGE.into()));
        }
        let statements = coda::parse(&upload.data).map_err(|e| file_error(e.message()))?;
        let repo = self.module().bank_statements_repo(self.active_tenant()?)?;
        match repo
            .import(upload.file_name, statements, self.claims()?.sub())
            .await?
        {
            ImportOutcome::Imported(result) => {
                Ok(result.statements.into_iter().map(|s| s.id).collect())
            }
            ImportOutcome::UnknownAccount(account) => {
                Err(file_error(UNKNOWN_ACCOUNT.replace("{0}", &account)))
            }
            ImportOutcome::Currency => Err(file_error(CURRENCY_MISMATCH.into())),
            ImportOutcome::CurrencyRule(message) => Err(file_error(message.into())),
            ImportOutcome::Duplicate(number) => {
                Err(file_error(STATEMENT_DUPLICATE.replace("{0}", &number)))
            }
            ImportOutcome::OlderThanPosted(number) => {
                Err(file_error(STATEMENT_OLDER.replace("{0}", &number)))
            }
            ImportOutcome::NoMovements => Err(file_error(FILE_NO_MOVEMENTS.into())),
        }
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        match self
            .module()
            .bank_statements_repo(self.active_tenant()?)?
            .delete_draft(id)
            .await?
        {
            DeleteOutcome::Deleted => Ok(()),
            DeleteOutcome::NotDraft => Err(AccountingServiceError::Rule(STATEMENT_POSTED)),
        }
    }

    async fn post(&self, input: &VersionInput) -> AccountingServiceResult<BankStatementFull> {
        let repo = self.module().bank_statements_repo(self.active_tenant()?)?;
        let rule = |message| Err(AccountingServiceError::Rule(message));
        match repo
            .post(input.id, input.updated_at, self.claims()?.sub())
            .await?
        {
            PostOutcome::Posted => Ok(repo.get_full(input.id).await?),
            PostOutcome::NotDraft => rule(STATEMENT_POSTED),
            PostOutcome::Changed => Err(AccountingServiceError::Conflict(STATEMENT_CHANGED)),
            PostOutcome::EarlierDraft => rule(EARLIER_DRAFT),
            PostOutcome::JournalInactive => rule(JOURNAL_INACTIVE),
            PostOutcome::NoFiscalYear => rule(NO_FISCAL_YEAR),
            PostOutcome::ClosedFiscalYear => rule(CLOSED_FISCAL_YEAR),
            PostOutcome::SuspenseMissing => rule(SUSPENSE_MISSING),
            PostOutcome::UnusableAccount => rule(ACCOUNT_UNUSABLE),
            PostOutcome::NoLines => rule(NO_MOVEMENTS),
            PostOutcome::Currency(message) => rule(message),
        }
    }

    async fn allocate(
        &self,
        request: AllocationRequest,
    ) -> AccountingServiceResult<BankStatementFull> {
        let repo = self.module().bank_statements_repo(self.active_tenant()?)?;
        let rule = |message| Err(AccountingServiceError::Rule(message));
        match repo.allocate(request, self.claims()?.sub()).await? {
            AllocateOutcome::Allocated(statement_id) => Ok(repo.get_full(statement_id).await?),
            AllocateOutcome::ExceedsLine => Err(AccountingServiceError::Fields(
                json!({ "amount": EXCEEDS_LINE }),
            )),
            AllocateOutcome::ExceedsOpen => Err(AccountingServiceError::Fields(
                json!({ "amount": EXCEEDS_OPEN }),
            )),
            AllocateOutcome::WrongDirection => rule(WRONG_DIRECTION),
            AllocateOutcome::DocumentNotFinal => rule(DOCUMENT_NOT_FINAL),
            AllocateOutcome::UnusableAccount => rule(ACCOUNT_UNUSABLE),
            AllocateOutcome::AccountNotFound => rule(ACCOUNT_NOT_FOUND),
            AllocateOutcome::JournalInactive => rule(JOURNAL_INACTIVE),
            AllocateOutcome::NoFiscalYear => rule(NO_FISCAL_YEAR),
            AllocateOutcome::ClosedFiscalYear => rule(CLOSED_FISCAL_YEAR),
            AllocateOutcome::SuspenseMissing => rule(SUSPENSE_MISSING),
            AllocateOutcome::Currency(message) => rule(message),
        }
    }

    async fn unallocate(&self, allocation_id: Uuid) -> AccountingServiceResult<BankStatementFull> {
        let repo = self.module().bank_statements_repo(self.active_tenant()?)?;
        match repo.unallocate(allocation_id, self.claims()?.sub()).await? {
            UnallocateOutcome::Removed(statement_id) => Ok(repo.get_full(statement_id).await?),
            UnallocateOutcome::PartOfPosting => Err(AccountingServiceError::Rule(PART_OF_POSTING)),
            UnallocateOutcome::JournalInactive => {
                Err(AccountingServiceError::Rule(JOURNAL_INACTIVE))
            }
            UnallocateOutcome::ClosedFiscalYear => {
                Err(AccountingServiceError::Rule(CLOSED_FISCAL_YEAR))
            }
            UnallocateOutcome::PaymentAsWhole => {
                Err(AccountingServiceError::Rule(PAYMENT_AS_WHOLE))
            }
        }
    }

    async fn accept_suggestion(
        &self,
        choice: SuggestionChoice,
    ) -> AccountingServiceResult<BankStatementFull> {
        let line_id = choice.line_id;
        let repo = self.module().bank_statements_repo(self.active_tenant()?)?;
        let statement_id = repo.statement_of_line(line_id).await?;
        let full = repo.get_full(statement_id).await?;
        // Only the suggestion the client saw: same place, target and amount.
        let suggestion = full
            .lines
            .iter()
            .find(|l| l.line.id == line_id)
            .and_then(|l| l.suggestions.get(choice.index))
            .filter(|s| {
                s.target == choice.target
                    && s.target_id == choice.target_id
                    && s.amount == choice.amount
            })
            .ok_or(AccountingServiceError::Conflict(SUGGESTION_GONE))?;
        if matches!(
            suggestion.target.as_str(),
            "batch_payment" | "supplier_payment"
        ) {
            let payments = crate::modules::hooks::bank_matching()
                .ok_or(AccountingServiceError::Conflict(SUGGESTION_GONE))?;
            let pool = self.module().get_tenant_pool(self.active_tenant()?)?;
            let mut tx = pool.begin().await.map_err(RepositoryError::from)?;
            payments
                .accept(&mut tx, line_id, suggestion, false, self.claims()?.sub())
                .await?;
            tx.commit().await.map_err(RepositoryError::from)?;
            return Ok(repo.get_full(statement_id).await?);
        }
        let target = match suggestion.target.as_str() {
            "invoice" => AllocationTarget::Invoice(suggestion.target_id),
            "purchase_invoice" => AllocationTarget::PurchaseInvoice(suggestion.target_id),
            "opening_item" => AllocationTarget::OpeningItem(suggestion.target_id),
            _ => AllocationTarget::Account {
                account_id: suggestion.target_id,
                customer_id: suggestion.customer_id,
            },
        };
        self.allocate(AllocationRequest {
            line_id,
            target,
            amount: suggestion.amount.clone(),
        })
        .await
    }

    async fn open_documents(
        &self,
        incoming: bool,
        customer_id: Option<Uuid>,
        search: Option<String>,
    ) -> AccountingServiceResult<Vec<OpenDocument>> {
        Ok(self
            .module()
            .bank_statements_repo(self.active_tenant()?)?
            .open_documents(incoming, customer_id, search)
            .await?)
    }
}
