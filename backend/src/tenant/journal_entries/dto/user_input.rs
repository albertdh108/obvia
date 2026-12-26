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
use crate::common::types::{Amount, IsoDate, UuidVO};
use crate::common::value_object::{ValueObjectError, ValueObjectOptional, ValueObjectRequired};
use crate::tenant::journal_entries::types::journal_entry::EntryDescription;
use axum::http::StatusCode;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::{Display, Formatter};
use tracing::Level;
use uuid::Uuid;

pub const NO_LINES: &str = "Legalább egy sor szükséges";
pub const TOO_MANY_LINES: &str = "Egy könyvelés legfeljebb 500 sorból állhat";
pub const AMOUNT_MISSING: &str = "Adjon meg tartozik vagy követel összeget";
pub const BOTH_AMOUNTS: &str = "Egy sorban csak tartozik vagy csak követel összeg lehet";
const MAX_LINES: usize = 500;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct JournalEntryLineHelper {
    pub account_id: String,
    #[serde(default)]
    pub description: String,
    /// Amount with at most two decimals; empty or "0" when the line is a credit.
    #[serde(default)]
    pub debit: String,
    /// Amount with at most two decimals; empty or "0" when the line is a debit.
    #[serde(default)]
    pub credit: String,
    #[serde(default)]
    pub customer_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct JournalEntryUserInputHelper {
    pub id: Option<String>,
    pub journal_id: String,
    /// YYYY-MM-DD
    pub entry_date: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub lines: Vec<JournalEntryLineHelper>,
}

#[derive(Debug, Serialize, Default, PartialEq, Clone)]
pub struct JournalEntryLineError {
    pub account_id: Option<String>,
    pub description: Option<String>,
    pub debit: Option<String>,
    pub credit: Option<String>,
    pub customer_id: Option<String>,
}

impl JournalEntryLineError {
    pub fn is_empty(&self) -> bool {
        self.account_id.is_none()
            && self.description.is_none()
            && self.debit.is_none()
            && self.credit.is_none()
            && self.customer_id.is_none()
    }
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct JournalEntryUserInputError {
    pub id: Option<String>,
    pub journal_id: Option<String>,
    pub entry_date: Option<String>,
    pub description: Option<String>,
    /// A problem with the lines as a whole.
    pub lines: Option<String>,
    /// Per line: none or the problems of that line.
    pub line_errors: Option<Vec<Option<JournalEntryLineError>>>,
}

impl JournalEntryUserInputError {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
            && self.journal_id.is_none()
            && self.entry_date.is_none()
            && self.description.is_none()
            && self.lines.is_none()
            && self.line_errors.is_none()
    }
}

impl Display for JournalEntryUserInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match serde_json::to_string(self) {
            Ok(json) => write!(f, "JournalEntryUserInputError: {json}"),
            Err(e) => write!(f, "JournalEntryUserInputError: {e}"),
        }
    }
}

impl From<JournalEntryUserInputError> for AppError {
    fn from(value: JournalEntryUserInputError) -> Self {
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

impl From<ValueObjectError> for JournalEntryUserInputError {
    fn from(_: ValueObjectError) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct JournalEntryLineInput {
    pub account_id: Uuid,
    pub description: String,
    pub debit: BigDecimal,
    pub credit: BigDecimal,
    pub customer_id: Option<Uuid>,
    /// The amount in the currency of a foreign document, signed (debit
    /// positive); None: a line in company currency (docs/currency.md).
    pub amount_currency: Option<LineCurrency>,
}

/// The foreign amount of an entry line (Odoo: `amount_currency` with its
/// `currency_id`).
#[derive(Debug, Clone, PartialEq)]
pub struct LineCurrency {
    pub code: String,
    pub amount: BigDecimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JournalEntryUserInput {
    pub id: Option<Uuid>,
    pub journal_id: Uuid,
    pub entry_date: NaiveDate,
    pub description: String,
    pub lines: Vec<JournalEntryLineInput>,
}

fn parse_line(
    helper: &JournalEntryLineHelper,
) -> Result<JournalEntryLineInput, JournalEntryLineError> {
    let mut error = JournalEntryLineError::default();
    let account_id = helper
        .account_id
        .parse::<ValueObjectRequired<UuidVO>>()
        .inspect_err(|e| error.account_id = Some(e.to_string()));
    let description = helper
        .description
        .parse::<ValueObjectOptional<EntryDescription>>()
        .inspect_err(|e| error.description = Some(e.to_string()));
    let debit = helper
        .debit
        .parse::<ValueObjectOptional<Amount>>()
        .inspect_err(|e| error.debit = Some(e.to_string()));
    let credit = helper
        .credit
        .parse::<ValueObjectOptional<Amount>>()
        .inspect_err(|e| error.credit = Some(e.to_string()));
    let customer_id = helper
        .customer_id
        .clone()
        .unwrap_or_default()
        .parse::<ValueObjectOptional<UuidVO>>()
        .inspect_err(|e| error.customer_id = Some(e.to_string()));
    let amount = |value: &Result<ValueObjectOptional<Amount>, ValueObjectError>| {
        value
            .as_ref()
            .ok()
            .and_then(|v| v.as_decimal().cloned())
            .unwrap_or_else(BigDecimal::zero)
    };
    let (debit_value, credit_value) = (amount(&debit), amount(&credit));
    if error.debit.is_none() && error.credit.is_none() {
        let zero = BigDecimal::zero();
        match (debit_value > zero, credit_value > zero) {
            (false, false) => error.debit = Some(AMOUNT_MISSING.to_string()),
            (true, true) => error.debit = Some(BOTH_AMOUNTS.to_string()),
            _ => {}
        }
    }
    if !error.is_empty() {
        return Err(error);
    }
    Ok(JournalEntryLineInput {
        account_id: account_id
            .ok()
            .and_then(|v| v.as_uuid().ok())
            .unwrap_or_default(),
        description: description.map(|v| v.to_string()).unwrap_or_default(),
        debit: debit_value.with_scale(2),
        credit: credit_value.with_scale(2),
        customer_id: customer_id.ok().and_then(|v| v.as_uuid()),
        amount_currency: None,
    })
}

impl TryFrom<JournalEntryUserInputHelper> for JournalEntryUserInput {
    type Error = JournalEntryUserInputError;
    fn try_from(value: JournalEntryUserInputHelper) -> Result<Self, Self::Error> {
        let mut error = JournalEntryUserInputError::default();
        let id = value
            .id
            .unwrap_or_default()
            .parse::<ValueObjectOptional<UuidVO>>()
            .inspect_err(|e| error.id = Some(e.to_string()));
        let journal_id = value
            .journal_id
            .parse::<ValueObjectRequired<UuidVO>>()
            .inspect_err(|e| error.journal_id = Some(e.to_string()));
        let entry_date = value
            .entry_date
            .parse::<ValueObjectRequired<IsoDate>>()
            .inspect_err(|e| error.entry_date = Some(e.to_string()));
        let description = value
            .description
            .parse::<ValueObjectOptional<EntryDescription>>()
            .inspect_err(|e| error.description = Some(e.to_string()));
        if value.lines.is_empty() {
            error.lines = Some(NO_LINES.to_string());
        } else if value.lines.len() > MAX_LINES {
            error.lines = Some(TOO_MANY_LINES.to_string());
        }
        let parsed: Vec<Result<JournalEntryLineInput, JournalEntryLineError>> =
            value.lines.iter().map(parse_line).collect();
        if parsed.iter().any(Result::is_err) {
            error.line_errors = Some(parsed.iter().map(|r| r.clone().err()).collect());
        }
        if !error.is_empty() {
            return Err(error);
        }
        Ok(JournalEntryUserInput {
            id: id?.as_uuid(),
            journal_id: journal_id?.as_uuid()?,
            entry_date: *entry_date?.as_date_naive()?,
            description: description?.to_string(),
            lines: parsed.into_iter().filter_map(Result::ok).collect(),
        })
    }
}

/// Posts a draft only if it is still the version the client read.
#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PostInput {
    pub id: Uuid,
    /// The draft's `updated_at` exactly as the get or list call returned it.
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ReverseInputHelper {
    pub id: String,
    /// YYYY-MM-DD
    pub entry_date: String,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct ReverseInputError {
    pub id: Option<String>,
    pub entry_date: Option<String>,
}

impl From<ReverseInputError> for AppError {
    fn from(value: ReverseInputError) -> Self {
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

#[derive(Debug, Clone, PartialEq)]
pub struct ReverseInput {
    pub id: Uuid,
    pub entry_date: NaiveDate,
}

impl TryFrom<ReverseInputHelper> for ReverseInput {
    type Error = ReverseInputError;
    fn try_from(value: ReverseInputHelper) -> Result<Self, Self::Error> {
        let id = value.id.parse::<ValueObjectRequired<UuidVO>>();
        let entry_date = value.entry_date.parse::<ValueObjectRequired<IsoDate>>();
        match (
            id.as_ref().map(|v| v.as_uuid()),
            entry_date.as_ref().map(|v| v.as_date_naive().copied()),
        ) {
            (Ok(Ok(id)), Ok(Ok(entry_date))) => Ok(ReverseInput { id, entry_date }),
            _ => Err(ReverseInputError {
                id: id.err().map(|e| e.to_string()),
                entry_date: entry_date.err().map(|e| e.to_string()),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn line(debit: &str, credit: &str) -> JournalEntryLineHelper {
        JournalEntryLineHelper {
            account_id: Uuid::now_v7().to_string(),
            description: String::new(),
            debit: debit.to_string(),
            credit: credit.to_string(),
            customer_id: None,
        }
    }

    fn helper(lines: Vec<JournalEntryLineHelper>) -> JournalEntryUserInputHelper {
        JournalEntryUserInputHelper {
            id: None,
            journal_id: Uuid::now_v7().to_string(),
            entry_date: "2027-01-15".to_string(),
            description: "Invoice 2027-001".to_string(),
            lines,
        }
    }

    #[test]
    fn test_valid_entry() {
        let input = JournalEntryUserInput::try_from(helper(vec![
            line("121", "0"),
            line("", "100.00"),
            line("0", "21,00"),
        ]))
        .unwrap();
        assert_eq!(input.lines.len(), 3);
        assert_eq!(input.lines[0].debit.to_string(), "121.00");
        assert_eq!(input.lines[2].credit.to_string(), "21.00");
        assert_eq!(input.entry_date.to_string(), "2027-01-15");
    }

    #[test]
    fn test_unbalanced_draft_is_accepted() {
        assert!(JournalEntryUserInput::try_from(helper(vec![line("10", "")])).is_ok());
    }

    #[test]
    fn test_line_errors() {
        let error = JournalEntryUserInput::try_from(helper(vec![
            line("10", ""),
            line("", ""),
            line("5", "5"),
            line("-1", ""),
        ]))
        .unwrap_err();
        let line_errors = error.line_errors.unwrap();
        assert_eq!(line_errors[0], None);
        assert_eq!(
            line_errors[1].as_ref().unwrap().debit,
            Some(AMOUNT_MISSING.to_string())
        );
        assert_eq!(
            line_errors[2].as_ref().unwrap().debit,
            Some(BOTH_AMOUNTS.to_string())
        );
        assert_eq!(
            line_errors[3].as_ref().unwrap().debit,
            Some(Amount::NEGATIVE_ERROR.to_string())
        );
    }

    #[test]
    fn test_entry_without_lines() {
        let error = JournalEntryUserInput::try_from(helper(vec![])).unwrap_err();
        assert_eq!(error.lines, Some(NO_LINES.to_string()));
    }

    #[test]
    fn test_reverse_input() {
        let id = Uuid::now_v7();
        let input = ReverseInput::try_from(ReverseInputHelper {
            id: id.to_string(),
            entry_date: "2027-02-01".to_string(),
        })
        .unwrap();
        assert_eq!(input.id, id);
        let error = ReverseInput::try_from(ReverseInputHelper {
            id: id.to_string(),
            entry_date: "x".to_string(),
        })
        .unwrap_err();
        assert_eq!(
            error.entry_date,
            Some(IsoDate::VALIDATION_ERROR.to_string())
        );
    }
}
