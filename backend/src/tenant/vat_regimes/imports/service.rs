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
use crate::common::error::RepositoryError;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::invoices::service::ALREADY_FINAL;
use crate::tenant::journal_entries::service::{
    CLOSED_FISCAL_YEAR, JOURNAL_INACTIVE, NO_FISCAL_YEAR,
};
use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
use crate::tenant::sales::document::{ONLY_DRAFT, VersionInput};
use crate::tenant::vat_regimes::imports::dto::ImportDeclarationInput;
use crate::tenant::vat_regimes::imports::model::ImportDeclarationView;
use crate::tenant::vat_regimes::imports::repository::{
    DraftOutcome, ImportFinalizeOutcome, LinkCheck, UNMAPPED_IMPORT,
};
use serde_json::{Value, json};
use uuid::Uuid;

pub const IMPORT_CHANGED: &str = "A vámáru-nyilatkozat időközben módosult, töltse be újra";
pub const IMPORT_ZERO_VAT: &str = "A vámáru-nyilatkozaton nincs áfa";
pub const IMPORT_PAID_TO_MISSING: &str =
    "Adja meg, ki fizette meg az áfát a vámhatóságnak (szállítmányozó vagy vámügynök)";
pub const IMPORT_SETTINGS_INCOMPLETE: &str = "A számlázási beállítások hiányosak (beszerzési napló, szállítók számlája, levonható áfa, fizetendő áfa)";
pub const IMPORT_CONTACT_NOT_FOUND: &str = "A partner nem található";
pub const IMPORT_PURCHASE_NOT_FOUND: &str =
    "Csak végleges beszerzési számla csatolható (jóváíró számla nem)";
pub const IMPORT_PURCHASE_OTHER_SUPPLIER: &str =
    "Csak a nyilatkozat szállítójának számlái csatolhatók";
pub const IMPORT_PURCHASE_LINKED: &str =
    "A beszerzési számla már egy másik vámáru-nyilatkozathoz tartozik";
pub const IMPORT_NUMBER_TAKEN: &str = "Ilyen számú vámáru-nyilatkozat már létezik";
pub const IMPORT_DELETED: &str = "A vámáru-nyilatkozat törölve";

fn not_found() -> AccountingServiceError {
    AccountingServiceError::Repository(RepositoryError::Database(sqlx::Error::RowNotFound))
}

pub trait ImportDeclarationsService {
    fn list(
        &self,
        purchase_invoice_id: Option<Uuid>,
    ) -> impl Future<Output = AccountingServiceResult<Vec<ImportDeclarationView>>> + Send;
    fn get(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<ImportDeclarationView>> + Send;
    fn save(
        &self,
        input: &ImportDeclarationInput,
    ) -> impl Future<Output = AccountingServiceResult<ImportDeclarationView>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn finalize(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<ImportDeclarationView>> + Send;
}

impl<'a, T> ImportDeclarationsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn list(
        &self,
        purchase_invoice_id: Option<Uuid>,
    ) -> AccountingServiceResult<Vec<ImportDeclarationView>> {
        Ok(self
            .module()
            .import_declarations_repo(self.active_tenant()?)?
            .list(purchase_invoice_id)
            .await?)
    }

    async fn get(&self, id: Uuid) -> AccountingServiceResult<ImportDeclarationView> {
        self.module()
            .import_declarations_repo(self.active_tenant()?)?
            .get(id)
            .await?
            .ok_or_else(not_found)
    }

    /// Creates a draft (no `id`) or updates one (`id` and `updated_at`).
    async fn save(
        &self,
        input: &ImportDeclarationInput,
    ) -> AccountingServiceResult<ImportDeclarationView> {
        let repo = self
            .module()
            .import_declarations_repo(self.active_tenant()?)?;
        let draft = input
            .parse()
            .map_err(|fields| AccountingServiceError::Fields(Value::Object(fields)))?;
        let contacts: Vec<Uuid> = [draft.supplier_id, draft.paid_to_id]
            .into_iter()
            .flatten()
            .collect();
        if !repo.contacts_exist(&contacts).await? {
            return Err(AccountingServiceError::Rule(IMPORT_CONTACT_NOT_FOUND));
        }
        if repo
            .document_number_taken(&draft.document_number, input.id)
            .await?
        {
            return Err(AccountingServiceError::Fields(
                json!({"document_number": IMPORT_NUMBER_TAKEN}),
            ));
        }
        let link_error = match repo
            .purchase_invoices_linkable(&draft.purchase_invoice_ids, draft.supplier_id, input.id)
            .await?
        {
            LinkCheck::Ok => None,
            LinkCheck::NotFinalInvoice => Some(IMPORT_PURCHASE_NOT_FOUND),
            LinkCheck::OtherSupplier => Some(IMPORT_PURCHASE_OTHER_SUPPLIER),
            LinkCheck::OnOtherDeclaration => Some(IMPORT_PURCHASE_LINKED),
        };
        if let Some(message) = link_error {
            return Err(AccountingServiceError::Fields(
                json!({"purchase_invoice_ids": message}),
            ));
        }
        let deferred = match draft.deferred {
            Some(deferred) => deferred,
            None => repo.deferral_default().await?,
        };
        let id = match (input.id, input.updated_at) {
            (None, _) => {
                repo.insert_draft(&draft, deferred, self.claims()?.sub())
                    .await?
            }
            (Some(_), None) => {
                return Err(AccountingServiceError::Fields(
                    json!({"updated_at": crate::tenant::sales::lines::REQUIRED}),
                ));
            }
            (Some(id), Some(at)) => match repo.update_draft(id, at, &draft, deferred).await? {
                DraftOutcome::Done => id,
                DraftOutcome::NotFound => return Err(not_found()),
                DraftOutcome::NotDraft => return Err(AccountingServiceError::Rule(ONLY_DRAFT)),
                DraftOutcome::Changed => {
                    return Err(AccountingServiceError::Conflict(IMPORT_CHANGED));
                }
            },
        };
        repo.get(id).await?.ok_or_else(not_found)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self
            .module()
            .import_declarations_repo(self.active_tenant()?)?;
        match repo.delete_draft(id).await? {
            DraftOutcome::Done => Ok(()),
            DraftOutcome::NotFound => Err(not_found()),
            DraftOutcome::NotDraft | DraftOutcome::Changed => {
                Err(AccountingServiceError::Rule(ONLY_DRAFT))
            }
        }
    }

    async fn finalize(
        &self,
        input: &VersionInput,
    ) -> AccountingServiceResult<ImportDeclarationView> {
        use ImportFinalizeOutcome as O;
        let repo = self
            .module()
            .import_declarations_repo(self.active_tenant()?)?;
        if repo.get(input.id).await?.is_none() {
            return Err(not_found());
        }
        let outcome = repo
            .finalize(input.id, input.updated_at, self.claims()?.sub())
            .await?;
        let rule = |message| Err(AccountingServiceError::Rule(message));
        match outcome {
            O::Finalized => repo.get(input.id).await?.ok_or_else(not_found),
            O::AlreadyFinal => rule(ALREADY_FINAL),
            O::Changed => Err(AccountingServiceError::Conflict(IMPORT_CHANGED)),
            O::ZeroVat => rule(IMPORT_ZERO_VAT),
            O::PaidToMissing => rule(IMPORT_PAID_TO_MISSING),
            O::SettingsIncomplete => rule(IMPORT_SETTINGS_INCOMPLETE),
            O::NotInPack => rule(UNMAPPED_IMPORT),
            O::JournalInactive => rule(JOURNAL_INACTIVE),
            O::NoFiscalYear => rule(NO_FISCAL_YEAR),
            O::NoFiscalYearForLateBooking => {
                rule(crate::tenant::vat_return::lock::LATE_BOOKING_NO_FISCAL_YEAR)
            }
            O::ClosedFiscalYear => rule(CLOSED_FISCAL_YEAR),
            O::UnusableAccount => rule(ACCOUNT_UNUSABLE),
        }
    }
}
