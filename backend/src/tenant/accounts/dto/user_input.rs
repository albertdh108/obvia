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
    /// Box of fiche 281.50: "2060" to "2063"; "" clears it; absent or
    /// `null` keeps it.
    #[serde(default)]
    pub fiche_28150_box: Option<String>,
    /// The code in the pack's reference scheme (e.g. RGS); "" clears it;
    /// absent or `null` keeps it.
    #[serde(default)]
    pub reference_code: Option<String>,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct AccountUserInputError {
    pub id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub fiche_28150_box: Option<String>,
    pub reference_code: Option<String>,
}

impl AccountUserInputError {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
            && self.code.is_none()
            && self.name.is_none()
            && self.fiche_28150_box.is_none()
            && self.reference_code.is_none()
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
    /// `None`: keep (on a new account: none); `Some(None)`: clear.
    pub fiche_28150_box: Option<Option<String>>,
    /// `None`: keep (on a new account: none); `Some(None)`: clear.
    pub reference_code: Option<Option<String>>,
}

/// The boxes of fiche 281.50 a cost account can feed come from the Belgian
/// pack (`countries/be/fiche_28150.json`); the database checks the same four.
pub const FICHE_28150_BOX_INVALID: &str = "Érvénytelen 281.50 rovat (2060, 2061, 2062 vagy 2063)";

/// The longest reference code; the database column has the same length.
pub const REFERENCE_CODE_MAX: usize = 40;
pub const REFERENCE_CODE_INVALID: &str =
    "Érvénytelen referenciakód (legfeljebb 40 karakter, betűk, számjegyek, pont, kötőjel)";

/// A reference code: empty for none; otherwise ASCII letters, digits, `.`
/// and `-`, at most [`REFERENCE_CODE_MAX`] characters (RGS codes such as
/// `WOmzNopOlv` fit, and the codes of other schemes). Also for the codes
/// of the chart templates.
/// The error is [`REFERENCE_CODE_INVALID`].
pub fn reference_code(text: &str) -> Result<Option<String>, &'static str> {
    let code = text.trim();
    if code.is_empty() {
        return Ok(None);
    }
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    if code.chars().count() <= REFERENCE_CODE_MAX && code.chars().all(allowed) {
        Ok(Some(code.to_string()))
    } else {
        Err(REFERENCE_CODE_INVALID)
    }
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
        let fiche_28150_box = value.fiche_28150_box.map(|text| match text.trim() {
            "" => None,
            code if crate::countries::be::fiche_28150_boxes(crate::countries::be::today())
                .contains(&code) =>
            {
                Some(code.to_string())
            }
            _ => {
                error.fiche_28150_box = Some(FICHE_28150_BOX_INVALID.to_string());
                None
            }
        });
        let reference_code = value.reference_code.map(|text| {
            reference_code(&text)
                .inspect_err(|e| error.reference_code = Some(e.to_string()))
                .unwrap_or_default()
        });
        if error.is_empty() {
            Ok(AccountUserInput {
                id: id?,
                code: code?,
                name: name?,
                allows_posting: value.allows_posting,
                is_active: value.is_active,
                fiche_28150_box,
                reference_code,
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
            fiche_28150_box: None,
            reference_code: None,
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

    #[test]
    fn test_fiche_28150_box() {
        let mut fees = helper("6130", "Erelonen");
        fees.fiche_28150_box = Some(" 2061 ".to_string());
        let input = AccountUserInput::try_from(fees.clone()).unwrap();
        assert_eq!(input.fiche_28150_box, Some(Some("2061".to_string())));
        fees.fiche_28150_box = Some(String::new());
        let input = AccountUserInput::try_from(fees.clone()).unwrap();
        assert_eq!(input.fiche_28150_box, Some(None));
        fees.fiche_28150_box = Some("2064".to_string());
        let error = AccountUserInput::try_from(fees).unwrap_err();
        assert_eq!(
            error.fiche_28150_box,
            Some(FICHE_28150_BOX_INVALID.to_string())
        );
        let none = AccountUserInput::try_from(helper("604", "Goederen")).unwrap();
        assert_eq!(none.fiche_28150_box, None);
    }

    #[test]
    fn test_reference_code() {
        let mut account = helper("8000", "Omzet");
        account.reference_code = Some(" WOmzNopOlv ".to_string());
        let input = AccountUserInput::try_from(account.clone()).unwrap();
        assert_eq!(input.reference_code, Some(Some("WOmzNopOlv".to_string())));
        account.reference_code = Some(String::new());
        let input = AccountUserInput::try_from(account.clone()).unwrap();
        assert_eq!(input.reference_code, Some(None));
        for invalid in [
            "W Omz",
            "a;b",
            "\u{c4}1",
            &"x".repeat(REFERENCE_CODE_MAX + 1),
        ] {
            account.reference_code = Some(invalid.to_string());
            let error = AccountUserInput::try_from(account.clone()).unwrap_err();
            assert_eq!(
                error.reference_code,
                Some(REFERENCE_CODE_INVALID.to_string())
            );
        }
        account.reference_code = Some("x".repeat(REFERENCE_CODE_MAX));
        assert!(AccountUserInput::try_from(account).is_ok());
        let none = AccountUserInput::try_from(helper("604", "Goederen")).unwrap();
        assert_eq!(none.reference_code, None);
    }
}
