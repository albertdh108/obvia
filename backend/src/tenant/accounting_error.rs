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

//! Error type shared by the accounting modules (accounts, fiscal years,
//! journals, journal entries, reports).

use crate::common::error::RepositoryError;
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::service::BaseServiceError;
use axum::http::StatusCode;
use serde_json::{Value, json};
use thiserror::Error;
use tracing::Level;

#[derive(Debug, Error)]
pub enum AccountingServiceError {
    #[error("Repository error: {0}")]
    Repository(#[from] RepositoryError),

    #[error("Hozzáférés megtagadva!")]
    Unauthorized,

    /// The user may not do this (e.g. only the owner of the company).
    #[error("{0}")]
    Forbidden(&'static str),

    #[error("Hiba történt az adatok feldolgozása során: {0}")]
    UnprocessableEntry(&'static str),

    /// A bookkeeping rule refuses the request; the text is shown as is.
    #[error("{0}")]
    Rule(&'static str),

    /// The record conflicts with an existing one (e.g. the same code).
    #[error("{message}")]
    Duplicate {
        message: &'static str,
        field: &'static str,
    },

    /// A rule refuses the request with messages already translated, one
    /// per line (the screen shows each on its own line), e.g. the accounts
    /// a year-end allocation misses.
    #[error("{}", .0.join("\n"))]
    Messages(Vec<String>),

    /// The record changed after the client read it; the client reloads.
    #[error("{0}")]
    Conflict(&'static str),

    /// Field errors found by the service (same shape as input errors).
    #[error("Kérjük ellenőrizze a hibás mezőket!")]
    Fields(Value),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl From<BaseServiceError> for AccountingServiceError {
    fn from(value: BaseServiceError) -> Self {
        match value {
            BaseServiceError::Unauthorized => AccountingServiceError::Unauthorized,
        }
    }
}

pub type AccountingServiceResult<T> = Result<T, AccountingServiceError>;

impl From<sqlx::Error> for AccountingServiceError {
    fn from(value: sqlx::Error) -> Self {
        AccountingServiceError::Repository(RepositoryError::from(value))
    }
}

impl AccountingServiceError {
    /// Turns a unique violation into `Duplicate`.
    pub fn duplicate_or(
        message: &'static str,
        field: &'static str,
    ) -> impl Fn(RepositoryError) -> AccountingServiceError {
        move |error| {
            if error.is_unique_violation() {
                AccountingServiceError::Duplicate { message, field }
            } else {
                AccountingServiceError::Repository(error)
            }
        }
    }
}

impl From<AccountingServiceError> for AppError {
    fn from(value: AccountingServiceError) -> Self {
        let user_facing = |status, body| {
            AppError::new(Level::DEBUG, status, AppErrorVisibility::UserFacing, body)
        };
        match &value {
            AccountingServiceError::Unauthorized => user_facing(
                StatusCode::UNAUTHORIZED,
                json!({"message": value.to_string()}),
            ),
            AccountingServiceError::Forbidden(_) => {
                user_facing(StatusCode::FORBIDDEN, json!({"message": value.to_string()}))
            }
            AccountingServiceError::UnprocessableEntry(_)
            | AccountingServiceError::Rule(_)
            | AccountingServiceError::Messages(_) => user_facing(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": value.to_string()}),
            ),
            AccountingServiceError::Conflict(_) => {
                user_facing(StatusCode::CONFLICT, json!({"message": value.to_string()}))
            }
            AccountingServiceError::Duplicate { message, field } => user_facing(
                StatusCode::CONFLICT,
                json!({"message": message, "fields": {*field: message}}),
            ),
            AccountingServiceError::Fields(fields) => user_facing(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": value.to_string(), "fields": fields}),
            ),
            AccountingServiceError::Repository(RepositoryError::Database(
                sqlx::Error::RowNotFound,
            )) => user_facing(StatusCode::NOT_FOUND, json!({"message": "Nem található"})),
            AccountingServiceError::Repository(RepositoryError::VatRule(message)) => user_facing(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": message}),
            ),
            AccountingServiceError::Repository(e) if e.is_period_locked() => user_facing(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": crate::tenant::vat_return::lock::PERIOD_LOCKED}),
            ),
            AccountingServiceError::Repository(e) if e.is_rule_violation() => user_facing(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": "A könyvelési szabályok nem engedik ezt a műveletet"}),
            ),
            _ => AppError::new(
                Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": value.to_string()}),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_messages() {
        assert_eq!(
            AccountingServiceError::Rule("Lezárt üzleti évben nem lehet könyvelni").to_string(),
            "Lezárt üzleti évben nem lehet könyvelni"
        );
        assert_eq!(
            AccountingServiceError::Fields(json!({})).to_string(),
            "Kérjük ellenőrizze a hibás mezőket!"
        );
    }
}
