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
use crate::tenant::accounts::types::account::{AccountCode, AccountName};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::{Display, Formatter};
use tracing::Level;

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AccountUserInputHelper {
    pub id: Option<String>,
    pub code: String,
    pub name: String,
    #[serde(default = "yes")]
    pub allows_posting: bool,
    #[serde(default = "yes")]
    pub is_active: bool,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct AccountUserInputError {
    pub id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
}

impl AccountUserInputError {
    pub fn is_empty(&self) -> bool {
        self.id.is_none() && self.code.is_none() && self.name.is_none()
    }
}

impl Display for AccountUserInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match serde_json::to_string(self) {
            Ok(json) => write!(f, "AccountUserInputError: {json}"),
            Err(e) => write!(f, "AccountUserInputError: {e}"),
        }
    }
}

impl From<AccountUserInputError> for AppError {
    fn from(value: AccountUserInputError) -> Self {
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

impl From<ValueObjectError> for AccountUserInputError {
    fn from(_: ValueObjectError) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountUserInput {
    pub id: ValueObjectOptional<UuidVO>,
    pub code: ValueObjectRequired<AccountCode>,
    pub name: ValueObjectRequired<AccountName>,
    pub allows_posting: bool,
    pub is_active: bool,
}

impl TryFrom<AccountUserInputHelper> for AccountUserInput {
    type Error = AccountUserInputError;
    fn try_from(value: AccountUserInputHelper) -> Result<Self, Self::Error> {
        let mut error = AccountUserInputError::default();
        let id = value
            .id
            .unwrap_or_default()
            .parse::<ValueObjectOptional<UuidVO>>()
            .inspect_err(|e| error.id = Some(e.to_string()));
        let code = value
            .code
            .parse::<ValueObjectRequired<AccountCode>>()
            .inspect_err(|e| error.code = Some(e.to_string()));
        let name = value
            .name
            .parse::<ValueObjectRequired<AccountName>>()
            .inspect_err(|e| error.name = Some(e.to_string()));
        if error.is_empty() {
            Ok(AccountUserInput {
                id: id?,
                code: code?,
                name: name?,
                allows_posting: value.allows_posting,
                is_active: value.is_active,
            })
        } else {
            Err(error)
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoadTemplateInput {
    /// Template name; "be_mar" is the Belgian minimum chart of accounts.
    pub template: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn helper(code: &str, name: &str) -> AccountUserInputHelper {
        AccountUserInputHelper {
            id: None,
            code: code.to_string(),
            name: name.to_string(),
            allows_posting: true,
            is_active: true,
        }
    }

    #[test]
    fn test_valid_account() {
        let input = AccountUserInput::try_from(helper("400000", "Customers")).unwrap();
        assert_eq!(input.code.as_str().unwrap(), "400000");
    }

    #[test]
    fn test_invalid_account() {
        let error = AccountUserInput::try_from(helper("40A", "")).unwrap_err();
        assert_eq!(error.code, Some(AccountCode::VALIDATION_ERROR.to_string()));
        assert_eq!(error.name, Some(ValueObjectError::REQUIRED.to_string()));
    }
}
