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

use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::types::UuidVO;
use crate::common::value_object::{ValueObjectError, ValueObjectOptional, ValueObjectRequired};
use crate::tenant::invoicing_settings::dto::normalize_iban;
use crate::tenant::journals::types::journal::{JournalCode, JournalName, JournalType};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::{Display, Formatter};
use tracing::Level;

pub const ACCOUNT_REQUIRED: &str = "Pénzügyi naplóhoz bank- vagy pénztárszámla szükséges";
pub const ACCOUNT_NOT_ALLOWED: &str = "Csak pénzügyi naplóhoz tartozhat számla";
pub const IBAN_NOT_ALLOWED: &str = "IBAN csak pénzügyi naplóhoz adható meg";

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct JournalUserInputHelper {
    pub id: Option<String>,
    pub code: String,
    pub name: String,
    /// sale | purchase | financial | miscellaneous
    pub journal_type: String,
    /// Bank or cash account; required for a financial journal only.
    #[serde(default)]
    pub account_id: Option<String>,
    /// IBAN of the own bank account (financial journals only); CODA files
    /// are matched to the journal by it. Empty: none.
    #[serde(default)]
    pub iban: Option<String>,
    #[serde(default = "yes")]
    pub is_active: bool,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct JournalUserInputError {
    pub id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub journal_type: Option<String>,
    pub account_id: Option<String>,
    pub iban: Option<String>,
}

impl JournalUserInputError {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
            && self.code.is_none()
            && self.name.is_none()
            && self.journal_type.is_none()
            && self.account_id.is_none()
            && self.iban.is_none()
    }
}

impl Display for JournalUserInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match serde_json::to_string(self) {
            Ok(json) => write!(f, "JournalUserInputError: {json}"),
            Err(e) => write!(f, "JournalUserInputError: {e}"),
        }
    }
}

impl From<JournalUserInputError> for AppError {
    fn from(value: JournalUserInputError) -> Self {
        Self::new(
            Level::DEBUG,
            StatusCode::UNPROCESSABLE_ENTITY,
            AppErrorVisibility::UserFacing,
            json!({
                "message": "Kérjük ellenőrizze a hibás mezőket!",
                "fields": value
            }),
        )
    }
}

impl From<ValueObjectError> for JournalUserInputError {
    fn from(_: ValueObjectError) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JournalUserInput {
    pub id: ValueObjectOptional<UuidVO>,
    pub code: ValueObjectRequired<JournalCode>,
    pub name: ValueObjectRequired<JournalName>,
    pub journal_type: ValueObjectRequired<JournalType>,
    pub account_id: ValueObjectOptional<UuidVO>,
    /// Normalized IBAN, without spaces.
    pub iban: Option<String>,
    pub is_active: bool,
}

impl TryFrom<JournalUserInputHelper> for JournalUserInput {
    type Error = JournalUserInputError;
    fn try_from(value: JournalUserInputHelper) -> Result<Self, Self::Error> {
        let mut error = JournalUserInputError::default();
        let id = value
            .id
            .unwrap_or_default()
            .parse::<ValueObjectOptional<UuidVO>>()
            .inspect_err(|e| error.id = Some(e.to_string()));
        let code = value
            .code
            .parse::<ValueObjectRequired<JournalCode>>()
            .inspect_err(|e| error.code = Some(e.to_string()));
        let name = value
            .name
            .parse::<ValueObjectRequired<JournalName>>()
            .inspect_err(|e| error.name = Some(e.to_string()));
        let journal_type = value
            .journal_type
            .parse::<ValueObjectRequired<JournalType>>()
            .inspect_err(|e| error.journal_type = Some(e.to_string()));
        let account_id = value
            .account_id
            .unwrap_or_default()
            .parse::<ValueObjectOptional<UuidVO>>()
            .inspect_err(|e| error.account_id = Some(e.to_string()));
        let iban = normalize_iban(value.iban.as_deref().unwrap_or_default())
            .inspect_err(|e| error.iban = Some(e.to_string()))
            .ok()
            .flatten();
        if iban.is_some()
            && let Ok(journal_type) = &journal_type
            && journal_type.as_str().is_ok_and(|t| t != "financial")
        {
            error.iban = Some(IBAN_NOT_ALLOWED.to_string());
        }
        if let (Ok(journal_type), Ok(account_id)) = (&journal_type, &account_id)
            && let Ok(journal_type) = journal_type.as_str()
        {
            match (journal_type == "financial", account_id.is_present()) {
                (true, false) => error.account_id = Some(ACCOUNT_REQUIRED.to_string()),
                (false, true) => error.account_id = Some(ACCOUNT_NOT_ALLOWED.to_string()),
                _ => {}
            }
        }
        if error.is_empty() {
            Ok(JournalUserInput {
                id: id?,
                code: code?,
                name: name?,
                journal_type: journal_type?,
                account_id: account_id?,
                iban,
                is_active: value.is_active,
            })
        } else {
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn helper(journal_type: &str, account_id: Option<&str>) -> JournalUserInputHelper {
        JournalUserInputHelper {
            id: None,
            code: "BNK".to_string(),
            name: "Bank".to_string(),
            journal_type: journal_type.to_string(),
            account_id: account_id.map(str::to_string),
            iban: None,
            is_active: true,
        }
    }

    #[test]
    fn test_financial_journal_needs_an_account() {
        let account = uuid::Uuid::now_v7().to_string();
        assert!(JournalUserInput::try_from(helper("financial", Some(&account))).is_ok());
        assert!(JournalUserInput::try_from(helper("sale", None)).is_ok());
        assert_eq!(
            JournalUserInput::try_from(helper("financial", None))
                .unwrap_err()
                .account_id,
            Some(ACCOUNT_REQUIRED.to_string())
        );
        assert_eq!(
            JournalUserInput::try_from(helper("sale", Some(&account)))
                .unwrap_err()
                .account_id,
            Some(ACCOUNT_NOT_ALLOWED.to_string())
        );
    }

    #[test]
    fn test_iban_only_on_financial_journals() {
        let account = uuid::Uuid::now_v7().to_string();
        let mut input = helper("financial", Some(&account));
        input.iban = Some("be21 0012 3456 7803".to_string());
        assert_eq!(
            JournalUserInput::try_from(input.clone())
                .unwrap()
                .iban
                .as_deref(),
            Some("BE21001234567803")
        );
        input.iban = Some("BE21001234567804".to_string());
        assert!(
            JournalUserInput::try_from(input)
                .unwrap_err()
                .iban
                .is_some()
        );
        let mut sale = helper("sale", None);
        sale.iban = Some("BE21001234567803".to_string());
        assert_eq!(
            JournalUserInput::try_from(sale).unwrap_err().iban,
            Some(IBAN_NOT_ALLOWED.to_string())
        );
    }
}
