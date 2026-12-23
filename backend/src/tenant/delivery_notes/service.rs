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
use crate::common::i18n;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::delivery_notes::dto::DeliveryNoteInput;
use crate::tenant::delivery_notes::model::{DeliveryNoteFull, DeliveryNoteResolved};
use crate::tenant::delivery_notes::print::{print_delivery, render};
use crate::tenant::delivery_notes::repository::{CancelOutcome, UpdateOutcome, ValidateOutcome};
use crate::tenant::sales::document::{IdInput, ONLY_DRAFT, VersionInput};
use crate::tenant::sales::print::{document_lang, file_name};
use crate::tenant::sales::query::{DeliveryNoteFilterBy, DeliveryNoteOrderBy};
use crate::tenant::sales_orders::service::NOT_CONFIRMED;
use serde_json::json;
use uuid::Uuid;

pub const DELIVERY_CHANGED: &str = "A szállítólevél időközben módosult, töltse be újra";
pub const NO_WAREHOUSE: &str = "Válasszon raktárt";
pub const WAREHOUSE_NOT_ACTIVE: &str = "A raktár nem található vagy nem aktív";
pub const NO_QUANTITY: &str = "Legalább egy sorban adjon meg mennyiséget";
pub const UNKNOWN_LINE: &str = "Ez a sor nem szerepel a szállítólevélen";
pub const NOT_VALIDATED: &str = "Csak érvényesített szállítólevél sztornózható";
pub const TOO_MUCH: &str = "Több, mint amennyi a rendelésen még nyitott: {0}";
pub const NO_STOCK: &str = "Ebben a raktárban nincs készlet ehhez a termékhez: {0}";
pub const NOT_ENOUGH_STOCK: &str = "Nincs elég készlet a raktárban: {0}";
pub const ALREADY_INVOICED: &str =
    "A leszállított mennyiség egy részét már számlázták; előbb jóváírás szükséges: {0}";

fn with(format: &str, value: &str) -> AccountingServiceError {
    AccountingServiceError::Messages(vec![i18n::tr_format(format, value)])
}

pub trait DeliveryNotesService {
    fn get_full(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<DeliveryNoteFull>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<DeliveryNoteOrderBy, DeliveryNoteFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<DeliveryNoteResolved>)>> + Send;
    fn update(
        &self,
        input: DeliveryNoteInput,
    ) -> impl Future<Output = AccountingServiceResult<DeliveryNoteFull>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn validate(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<DeliveryNoteFull>> + Send;
    fn cancel(
        &self,
        input: &IdInput,
    ) -> impl Future<Output = AccountingServiceResult<DeliveryNoteFull>> + Send;
    /// The PDF and its file name.
    fn print(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<(Vec<u8>, String)>> + Send;
}

impl<'a, T> DeliveryNotesService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<DeliveryNoteFull> {
        Ok(self
            .module()
            .delivery_notes_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<DeliveryNoteOrderBy, DeliveryNoteFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<DeliveryNoteResolved>)> {
        Ok(self
            .module()
            .delivery_notes_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn update(&self, input: DeliveryNoteInput) -> AccountingServiceResult<DeliveryNoteFull> {
        let repo = self.module().delivery_notes_repo(self.active_tenant()?)?;
        let id = input.id;
        match repo.update_draft(input).await? {
            UpdateOutcome::Updated => Ok(repo.get_full(id).await?),
            UpdateOutcome::NotDraft => Err(AccountingServiceError::Rule(ONLY_DRAFT)),
            UpdateOutcome::Changed => Err(AccountingServiceError::Conflict(DELIVERY_CHANGED)),
            UpdateOutcome::WarehouseNotFound => Err(AccountingServiceError::Fields(
                json!({"warehouse_id": WAREHOUSE_NOT_ACTIVE}),
            )),
            UpdateOutcome::UnknownLine => Err(AccountingServiceError::Rule(UNKNOWN_LINE)),
            UpdateOutcome::TooMuch(description) => Err(with(TOO_MUCH, &description)),
        }
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().delivery_notes_repo(self.active_tenant()?)?;
        if !repo.get_full(id).await?.note.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        Ok(repo.delete_draft(id).await?)
    }

    async fn validate(&self, input: &VersionInput) -> AccountingServiceResult<DeliveryNoteFull> {
        let repo = self.module().delivery_notes_repo(self.active_tenant()?)?;
        match repo
            .validate(
                input.id,
                input.updated_at,
                self.today(),
                self.claims()?.sub(),
            )
            .await?
        {
            ValidateOutcome::Validated => Ok(repo.get_full(input.id).await?),
            ValidateOutcome::NotDraft => Err(AccountingServiceError::Rule(ONLY_DRAFT)),
            ValidateOutcome::Changed => Err(AccountingServiceError::Conflict(DELIVERY_CHANGED)),
            ValidateOutcome::NoWarehouse => Err(AccountingServiceError::Fields(
                json!({"warehouse_id": NO_WAREHOUSE}),
            )),
            ValidateOutcome::WarehouseNotActive => Err(AccountingServiceError::Fields(
                json!({"warehouse_id": WAREHOUSE_NOT_ACTIVE}),
            )),
            ValidateOutcome::OrderNotConfirmed => Err(AccountingServiceError::Rule(NOT_CONFIRMED)),
            ValidateOutcome::NoQuantity => Err(AccountingServiceError::Rule(NO_QUANTITY)),
            ValidateOutcome::TooMuch(description) => Err(with(TOO_MUCH, &description)),
            ValidateOutcome::NoStock(description) => Err(with(NO_STOCK, &description)),
            ValidateOutcome::NotEnoughStock(description) => {
                Err(with(NOT_ENOUGH_STOCK, &description))
            }
        }
    }

    async fn cancel(&self, input: &IdInput) -> AccountingServiceResult<DeliveryNoteFull> {
        let repo = self.module().delivery_notes_repo(self.active_tenant()?)?;
        match repo.cancel(input.id, self.claims()?.sub()).await? {
            CancelOutcome::Cancelled => Ok(repo.get_full(input.id).await?),
            CancelOutcome::NotValidated => Err(AccountingServiceError::Rule(NOT_VALIDATED)),
            CancelOutcome::Invoiced(description) => Err(with(ALREADY_INVOICED, &description)),
        }
    }

    async fn print(&self, id: Uuid) -> AccountingServiceResult<(Vec<u8>, String)> {
        let note = DeliveryNotesService::get_full(self, id).await?;
        let lang = document_lang(&note.note.language);
        let (seller, customer) = i18n::scope(lang, async {
            self.module()
                .sales_repo(self.active_tenant()?)?
                .parties(note.note.customer_id, note.note.language.clone())
                .await
                .map_err(AccountingServiceError::from)
        })
        .await?;
        let document = print_delivery(&note, seller, customer, lang);
        let pdf = i18n::scope(lang, async { render(document) })
            .await
            .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        Ok((
            pdf,
            file_name("delivery_note", note.note.display_number.as_deref()),
        ))
    }
}
