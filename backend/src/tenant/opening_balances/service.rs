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
use crate::common::i18n::tr;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::opening_balances::csv::{CsvOptions, read_csv};
use crate::tenant::opening_balances::dto::{
    LineData, LineDraft, OpenItemsQuery, PostInput, SaveInput, parse_id, parse_version,
};
use crate::tenant::opening_balances::model::{
    ImportResult, OpenItem, OpeningBalanceView, OpeningState,
};
use crate::tenant::opening_balances::repository::{DeleteOutcome, PostOutcome, SaveOutcome};
use bigdecimal::BigDecimal;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub const CHANGED: &str = "A nyitómérleg időközben módosult, töltse be újra";
pub const EMPTY: &str = "A nyitómérlegnek nincsenek sorai";
pub const UNBALANCED: &str = "A nyitómérleg tartozik és követel összege nem egyezik";
pub const NO_JOURNAL: &str = "Állítson be egy aktív nyitó naplót a számlázási beállításokban";
pub const ACCOUNT_NOT_FOUND: &str = "A számla nem található";
pub const ACCOUNT_UNUSABLE: &str = "A számla nem könyvelhető vagy inaktív";
pub const CUSTOMER_NOT_FOUND: &str = "Az ügyfél nem található";
pub const DELETED: &str = "A nyitómérleg törölve";
pub const BALANCE_SHEET_ONLY: &str = "A nyitómérleg csak mérlegszámlákat tartalmaz (0–5. osztály)";
pub const DOCUMENT_ON_RECEIVABLE: &str =
    "Bizonylatszám csak vevő- vagy szállítószámlán (40, 41, 44, 45) adható meg";
pub use crate::tenant::journal_entries::service::UNUSABLE_ACCOUNT_ON_LINE;

/// Accounts of the balance sheet (classes 0 to 5).
pub fn balance_sheet_account(code: &str) -> bool {
    code.starts_with(['0', '1', '2', '3', '4', '5'])
}

/// Receivables and payables, the accounts of open items.
pub fn receivable_or_payable(code: &str) -> bool {
    ["40", "41", "44", "45"].iter().any(|p| code.starts_with(p))
}

/// The rules of one parsed line against the chart and the contacts: the
/// account (`None`: not found, else its id and whether it can be booked
/// on) and whether the contact exists. Shared by the screen and the data
/// import (`obvia-migration`).
pub fn check_line(
    draft: LineDraft,
    account: Option<(Uuid, bool)>,
    customer_known: bool,
) -> Result<LineData, Map<String, Value>> {
    let mut line_errors = Map::new();
    let account_id = match account {
        Some((id, true)) => Some(id),
        Some((_, false)) => {
            line_errors.insert("account_code".into(), ACCOUNT_UNUSABLE.into());
            None
        }
        None => {
            line_errors.insert("account_code".into(), ACCOUNT_NOT_FOUND.into());
            None
        }
    };
    if account_id.is_some() && !balance_sheet_account(&draft.account_code) {
        line_errors.insert("account_code".into(), BALANCE_SHEET_ONLY.into());
    }
    if draft.document_number.is_some() && !receivable_or_payable(&draft.account_code) {
        line_errors.insert("document_number".into(), DOCUMENT_ON_RECEIVABLE.into());
    }
    if !customer_known {
        line_errors.insert("contact_id".into(), CUSTOMER_NOT_FOUND.into());
    }
    match account_id {
        Some(account_id) if line_errors.is_empty() => Ok(LineData {
            account_id,
            customer_id: draft.customer_id,
            debit: draft.debit,
            credit: draft.credit,
            document_number: draft.document_number,
            document_date: draft.document_date,
            due_date: draft.due_date,
            payment_reference: draft.payment_reference,
            currency: draft.currency,
        }),
        _ => Err(line_errors),
    }
}

fn field(name: &str, message: &'static str) -> AccountingServiceError {
    AccountingServiceError::Fields(json!({ name: message }))
}

fn not_found() -> AccountingServiceError {
    AccountingServiceError::Repository(RepositoryError::Database(sqlx::Error::RowNotFound))
}

/// The answer of `/get`, `/save` and `/post`.
pub fn view(state: OpeningState) -> OpeningBalanceView {
    let reason = state.refusal();
    let total_debit: BigDecimal = state.lines.iter().map(|l| &l.debit).sum();
    let total_credit: BigDecimal = state.lines.iter().map(|l| &l.credit).sum();
    let header = state.header;
    OpeningBalanceView {
        id: header.as_ref().map(|h| h.id),
        status: header.as_ref().map(|h| h.status.clone()),
        entry_id: header.as_ref().and_then(|h| h.entry_id),
        entry_display_number: header.as_ref().and_then(|h| h.entry_display_number.clone()),
        allowed: reason.is_none(),
        reason: reason.map(tr),
        lines: state.lines,
        total_debit: total_debit.with_scale(2),
        total_credit: total_credit.with_scale(2),
        updated_at: header.map(|h| h.updated_at),
    }
}

pub trait OpeningBalancesService {
    fn get(
        &self,
        fiscal_year_id: &str,
    ) -> impl Future<Output = AccountingServiceResult<OpeningBalanceView>> + Send;
    fn save(
        &self,
        input: &SaveInput,
    ) -> impl Future<Output = AccountingServiceResult<OpeningBalanceView>> + Send;
    fn import(
        &self,
        data: Vec<u8>,
        options: CsvOptions,
    ) -> impl Future<Output = AccountingServiceResult<ImportResult>> + Send;
    fn post(
        &self,
        input: &PostInput,
    ) -> impl Future<Output = AccountingServiceResult<OpeningBalanceView>> + Send;
    fn delete(
        &self,
        fiscal_year_id: &str,
    ) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn open_items(
        &self,
        query: &OpenItemsQuery,
    ) -> impl Future<Output = AccountingServiceResult<Vec<OpenItem>>> + Send;
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    /// The lines with their accounts, or the errors per line index.
    async fn lines_of(&self, input: &SaveInput) -> AccountingServiceResult<Vec<LineData>> {
        let tenant = self.active_tenant()?;
        let repo = self.module().opening_balances_repo(tenant)?;
        let mut errors: Map<String, Value> = Map::new();
        let drafts: Vec<Option<LineDraft>> = input
            .lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                line.parse()
                    .inspect_err(|e| {
                        errors.insert(i.to_string(), Value::Object(e.clone()));
                    })
                    .ok()
            })
            .collect();
        let mut codes: Vec<String> = drafts
            .iter()
            .flatten()
            .map(|d| d.account_code.clone())
            .collect();
        codes.sort();
        codes.dedup();
        let accounts: HashMap<String, (Uuid, bool)> = repo
            .accounts_by_code(codes)
            .await?
            .into_iter()
            .map(|a| (a.code, (a.id, a.usable)))
            .collect();
        let mut wanted: Vec<Uuid> = drafts
            .iter()
            .flatten()
            .filter_map(|d| d.customer_id)
            .collect();
        wanted.sort();
        wanted.dedup();
        let customers = if wanted.is_empty() {
            Vec::new()
        } else {
            repo.existing_customers(wanted).await?
        };
        let mut lines = Vec::new();
        for (i, draft) in drafts.into_iter().enumerate() {
            let Some(draft) = draft else { continue };
            let account = accounts.get(&draft.account_code).copied();
            let known = draft.customer_id.is_none_or(|id| customers.contains(&id));
            match check_line(draft, account, known) {
                Ok(line) => lines.push(line),
                Err(line_errors) => {
                    errors.insert(i.to_string(), Value::Object(line_errors));
                }
            }
        }
        if errors.is_empty() {
            Ok(lines)
        } else {
            Err(AccountingServiceError::Fields(json!({ "lines": errors })))
        }
    }
}

impl<'a, T> OpeningBalancesService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get(&self, fiscal_year_id: &str) -> AccountingServiceResult<OpeningBalanceView> {
        let tenant = self.active_tenant()?;
        let id = parse_id(fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        let state = self
            .module()
            .opening_balances_repo(tenant)?
            .state(id)
            .await?;
        Ok(view(state))
    }

    async fn save(&self, input: &SaveInput) -> AccountingServiceResult<OpeningBalanceView> {
        let tenant = self.active_tenant()?;
        let id = parse_id(&input.fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        let updated_at = match input.updated_at.trim() {
            "" => None,
            text => Some(parse_version(text).map_err(|e| field("updated_at", e))?),
        };
        let lines = self.lines_of(input).await?;
        let sub = self.claims()?.sub();
        let repo = self.module().opening_balances_repo(tenant)?;
        match repo.save(id, updated_at, lines, sub).await? {
            SaveOutcome::Saved => Ok(view(repo.state(id).await?)),
            SaveOutcome::Changed => Err(AccountingServiceError::Conflict(CHANGED)),
            SaveOutcome::NotAllowed(reason) => Err(AccountingServiceError::Rule(reason)),
        }
    }

    async fn import(
        &self,
        data: Vec<u8>,
        options: CsvOptions,
    ) -> AccountingServiceResult<ImportResult> {
        let tenant = self.active_tenant()?;
        let contacts = self
            .module()
            .opening_balances_repo(tenant)?
            .import_contacts()
            .await?;
        read_csv(&data, &contacts, options).map_err(|e| field("file", e))
    }

    async fn post(&self, input: &PostInput) -> AccountingServiceResult<OpeningBalanceView> {
        let tenant = self.active_tenant()?;
        let id = parse_id(&input.fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        let updated_at = parse_version(&input.updated_at).map_err(|e| field("updated_at", e))?;
        let sub = self.claims()?.sub();
        let repo = self.module().opening_balances_repo(tenant)?;
        match repo.post(id, updated_at, sub).await? {
            PostOutcome::Posted => Ok(view(repo.state(id).await?)),
            PostOutcome::Changed => Err(AccountingServiceError::Conflict(CHANGED)),
            PostOutcome::NotAllowed(reason) => Err(AccountingServiceError::Rule(reason)),
            PostOutcome::Empty => Err(AccountingServiceError::Rule(EMPTY)),
            PostOutcome::Unbalanced => Err(AccountingServiceError::Rule(UNBALANCED)),
            PostOutcome::NoJournal => Err(AccountingServiceError::Rule(NO_JOURNAL)),
            PostOutcome::UnusableAccount => {
                Err(AccountingServiceError::Rule(UNUSABLE_ACCOUNT_ON_LINE))
            }
        }
    }

    async fn delete(&self, fiscal_year_id: &str) -> AccountingServiceResult<()> {
        let tenant = self.active_tenant()?;
        let id = parse_id(fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        match self
            .module()
            .opening_balances_repo(tenant)?
            .delete(id)
            .await?
        {
            DeleteOutcome::Deleted => Ok(()),
            DeleteOutcome::Missing => Err(not_found()),
            DeleteOutcome::NotAllowed(reason) => Err(AccountingServiceError::Rule(reason)),
        }
    }

    async fn open_items(&self, query: &OpenItemsQuery) -> AccountingServiceResult<Vec<OpenItem>> {
        let tenant = self.active_tenant()?;
        let customer_id = match query.customer_id.trim() {
            "" => None,
            text => Some(parse_id(text).map_err(|e| field("customer_id", e))?),
        };
        let open_only = matches!(query.open_only.trim(), "true" | "1");
        Ok(self
            .module()
            .opening_balances_repo(tenant)?
            .open_items(customer_id, open_only)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant::opening_balances::model::{
        ALREADY_POSTED, CLOSED_FISCAL_YEAR, NOT_FIRST_YEAR, OpeningBalanceLine, OpeningHeader,
        OpeningYear,
    };
    use bigdecimal::Zero;
    use chrono::{NaiveDate, Utc};
    use std::str::FromStr;

    fn state(is_first: bool, status: &str, header: Option<&str>) -> OpeningState {
        let line = |debit: &str, credit: &str| OpeningBalanceLine {
            id: Uuid::new_v4(),
            account_id: Uuid::new_v4(),
            account_code: "550".into(),
            account_name: "Bank".into(),
            contact_id: None,
            contact_name: None,
            debit: BigDecimal::from_str(debit).unwrap(),
            credit: BigDecimal::from_str(credit).unwrap(),
            document_number: None,
            document_date: None,
            due_date: None,
            payment_reference: None,
            currency_code: None,
            amount_currency: None,
        };
        OpeningState {
            year: OpeningYear {
                id: Uuid::from_u128(1),
                name: "2027".into(),
                start_date: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                status: status.into(),
                is_first,
            },
            header: header.map(|status| OpeningHeader {
                id: Uuid::from_u128(2),
                status: status.into(),
                entry_id: None,
                entry_display_number: None,
                updated_at: Utc::now(),
            }),
            lines: vec![line("100.5", "0"), line("0", "100.50")],
        }
    }

    #[test]
    fn account_classes() {
        assert!(balance_sheet_account("550"));
        assert!(balance_sheet_account("100"));
        assert!(!balance_sheet_account("604"));
        assert!(!balance_sheet_account("700"));
        assert!(receivable_or_payable("400000"));
        assert!(receivable_or_payable("4110"));
        assert!(receivable_or_payable("440"));
        assert!(receivable_or_payable("451"));
        assert!(!receivable_or_payable("499"));
        assert!(!receivable_or_payable("550"));
    }

    #[test]
    fn allowed_only_in_an_open_first_year_before_posting() {
        assert_eq!(state(true, "open", None).refusal(), None);
        assert_eq!(state(true, "open", Some("draft")).refusal(), None);
        assert_eq!(state(false, "open", None).refusal(), Some(NOT_FIRST_YEAR));
        assert_eq!(
            state(true, "closed", None).refusal(),
            Some(CLOSED_FISCAL_YEAR)
        );
        assert_eq!(
            state(true, "closed", Some("posted")).refusal(),
            Some(ALREADY_POSTED)
        );
    }

    #[test]
    fn the_view_sums_the_lines() {
        let view = view(state(false, "open", Some("draft")));
        assert!(!view.allowed);
        assert_eq!(view.reason.as_deref(), Some(NOT_FIRST_YEAR));
        assert_eq!(view.status.as_deref(), Some("draft"));
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["total_debit"], "100.50");
        assert_eq!(json["total_credit"], "100.50");
        assert!(BigDecimal::zero() < view.total_debit);
    }
}
