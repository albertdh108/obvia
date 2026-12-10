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
use crate::tenant::invoicing_settings::dto::InvoicingSettingsInput;
use crate::tenant::invoicing_settings::model::InvoicingSettings;
use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
use serde_json::{Map, Value};
use uuid::Uuid;

pub const NOT_A_SALES_JOURNAL: &str = "Válasszon egy aktív értékesítési naplót";
pub const NOT_A_PURCHASE_JOURNAL: &str = "Válasszon egy aktív beszerzési naplót";
pub const ACCOUNT_NOT_FOUND: &str = "A számla nem található";
pub const NOT_A_MISCELLANEOUS_JOURNAL: &str = "Válasszon egy aktív vegyes naplót";
pub const NOT_AN_OPENING_JOURNAL: &str = "Válasszon egy aktív nyitó naplót";

pub trait InvoicingSettingsService {
    fn get_settings(
        &self,
    ) -> impl Future<Output = AccountingServiceResult<InvoicingSettings>> + Send;
    fn update_settings(
        &self,
        payload: &InvoicingSettingsInput,
    ) -> impl Future<Output = AccountingServiceResult<InvoicingSettings>> + Send;
}

impl<'a, T> InvoicingSettingsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_settings(&self) -> AccountingServiceResult<InvoicingSettings> {
        Ok(self
            .module()
            .invoicing_settings_repo(self.active_tenant()?)?
            .get()
            .await?)
    }

    async fn update_settings(
        &self,
        payload: &InvoicingSettingsInput,
    ) -> AccountingServiceResult<InvoicingSettings> {
        let tenant = self.active_tenant()?;
        let mut fields = Map::new();
        if let Some(journal_id) = payload.sales_journal_id {
            match self
                .module()
                .journals_repo(tenant)?
                .get_by_id(journal_id)
                .await
            {
                Ok(journal) if journal.is_active && journal.journal_type == "sale" => {}
                Ok(_) | Err(RepositoryError::Database(sqlx::Error::RowNotFound)) => {
                    fields.insert("sales_journal_id".into(), NOT_A_SALES_JOURNAL.into());
                }
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(journal_id) = payload.purchase_journal_id {
            match self
                .module()
                .journals_repo(tenant)?
                .get_by_id(journal_id)
                .await
            {
                Ok(journal) if journal.is_active && journal.journal_type == "purchase" => {}
                Ok(_) | Err(RepositoryError::Database(sqlx::Error::RowNotFound)) => {
                    fields.insert("purchase_journal_id".into(), NOT_A_PURCHASE_JOURNAL.into());
                }
                Err(e) => return Err(e.into()),
            }
        }
        for (field, id, journal_type, message) in [
            (
                "closing_journal_id",
                payload.closing_journal_id.flatten(),
                "miscellaneous",
                NOT_A_MISCELLANEOUS_JOURNAL,
            ),
            (
                "opening_journal_id",
                payload.opening_journal_id.flatten(),
                "opening",
                NOT_AN_OPENING_JOURNAL,
            ),
        ] {
            let Some(journal_id) = id else { continue };
            match self
                .module()
                .journals_repo(tenant)?
                .get_by_id(journal_id)
                .await
            {
                Ok(journal) if journal.is_active && journal.journal_type == journal_type => {}
                Ok(_) | Err(RepositoryError::Database(sqlx::Error::RowNotFound)) => {
                    fields.insert(field.into(), message.into());
                }
                Err(e) => return Err(e.into()),
            }
        }
        let wanted: Vec<(&str, Uuid)> = [
            ("receivable_account_id", payload.receivable_account_id),
            ("revenue_account_id", payload.revenue_account_id),
            ("vat_account_id", payload.vat_account_id),
            ("payable_account_id", payload.payable_account_id),
            (
                "deductible_vat_account_id",
                payload.deductible_vat_account_id,
            ),
            ("suspense_account_id", payload.suspense_account_id),
            (
                "default_expense_account_id",
                payload.default_expense_account_id,
            ),
            (
                "vat_settlement_payable_account_id",
                payload.vat_settlement_payable_account_id,
            ),
            (
                "vat_settlement_recoverable_account_id",
                payload.vat_settlement_recoverable_account_id,
            ),
            (
                "carried_forward_account_id",
                payload.carried_forward_account_id.flatten(),
            ),
            (
                "legal_reserve_account_id",
                payload.legal_reserve_account_id.flatten(),
            ),
            (
                "other_reserves_account_id",
                payload.other_reserves_account_id.flatten(),
            ),
            ("dividend_account_id", payload.dividend_account_id.flatten()),
            (
                "directors_account_id",
                payload.directors_account_id.flatten(),
            ),
            (
                "employees_account_id",
                payload.employees_account_id.flatten(),
            ),
            (
                "other_beneficiaries_account_id",
                payload.other_beneficiaries_account_id.flatten(),
            ),
        ]
        .into_iter()
        .filter_map(|(field, id)| id.map(|id| (field, id)))
        .collect();
        if !wanted.is_empty() {
            let accounts = self
                .module()
                .accounts_repo(tenant)?
                .get_by_ids(wanted.iter().map(|(_, id)| *id).collect())
                .await?;
            for (field, id) in wanted {
                match accounts.iter().find(|a| a.id == id) {
                    None => {
                        fields.insert(field.into(), ACCOUNT_NOT_FOUND.into());
                    }
                    Some(a) if !(a.is_active && a.allows_posting) => {
                        fields.insert(field.into(), ACCOUNT_UNUSABLE.into());
                    }
                    Some(_) => {}
                }
            }
        }
        if !fields.is_empty() {
            return Err(AccountingServiceError::Fields(Value::Object(fields)));
        }
        Ok(self
            .module()
            .invoicing_settings_repo(tenant)?
            .update(payload.clone())
            .await?)
    }
}
