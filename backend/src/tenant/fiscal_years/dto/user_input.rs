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
use crate::common::types::{IsoDate, UuidVO};
use crate::common::value_object::{ValueObjectError, ValueObjectOptional, ValueObjectRequired};
use crate::tenant::fiscal_years::types::fiscal_year::FiscalYearName;
use axum::http::StatusCode;
use chrono::{Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::{Display, Formatter};
use tracing::Level;

pub const END_BEFORE_START: &str = "A záró dátumnak a kezdő dátum után kell lennie";
pub const TOO_LONG: &str = "Egy üzleti év legfeljebb 24 hónapig tarthat";

/// The rule for the length of a fiscal year: it ends after it starts and
/// lasts at most 24 months (a first fiscal year may exceed 12 months).
pub fn check_period(start: NaiveDate, end: NaiveDate) -> Result<(), &'static str> {
    if end <= start {
        return Err(END_BEFORE_START);
    }
    match start.checked_add_months(Months::new(24)) {
        Some(limit) if end < limit => Ok(()),
        _ => Err(TOO_LONG),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FiscalYearUserInputHelper {
    pub id: Option<String>,
    pub name: String,
    /// YYYY-MM-DD
    pub start_date: String,
    /// YYYY-MM-DD
    pub end_date: String,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct FiscalYearUserInputError {
    pub id: Option<String>,
    pub name: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

impl FiscalYearUserInputError {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
            && self.name.is_none()
            && self.start_date.is_none()
            && self.end_date.is_none()
    }
}

impl Display for FiscalYearUserInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match serde_json::to_string(self) {
            Ok(json) => write!(f, "FiscalYearUserInputError: {json}"),
            Err(e) => write!(f, "FiscalYearUserInputError: {e}"),
        }
    }
}

impl From<FiscalYearUserInputError> for AppError {
    fn from(value: FiscalYearUserInputError) -> Self {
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

impl From<ValueObjectError> for FiscalYearUserInputError {
    fn from(_: ValueObjectError) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FiscalYearUserInput {
    pub id: ValueObjectOptional<UuidVO>,
    pub name: ValueObjectRequired<FiscalYearName>,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

impl TryFrom<FiscalYearUserInputHelper> for FiscalYearUserInput {
    type Error = FiscalYearUserInputError;
    fn try_from(value: FiscalYearUserInputHelper) -> Result<Self, Self::Error> {
        let mut error = FiscalYearUserInputError::default();
        let id = value
            .id
            .unwrap_or_default()
            .parse::<ValueObjectOptional<UuidVO>>()
            .inspect_err(|e| error.id = Some(e.to_string()));
        let name = value
            .name
            .parse::<ValueObjectRequired<FiscalYearName>>()
            .inspect_err(|e| error.name = Some(e.to_string()));
        let start_date = value
            .start_date
            .parse::<ValueObjectRequired<IsoDate>>()
            .inspect_err(|e| error.start_date = Some(e.to_string()));
        let end_date = value
            .end_date
            .parse::<ValueObjectRequired<IsoDate>>()
            .inspect_err(|e| error.end_date = Some(e.to_string()));
        let mut dates = None;
        if let (Ok(start), Ok(end)) = (&start_date, &end_date)
            && let (Ok(start), Ok(end)) = (start.as_date_naive(), end.as_date_naive())
        {
            match check_period(*start, *end) {
                Ok(()) => dates = Some((*start, *end)),
                Err(message) => error.end_date = Some(message.to_string()),
            }
        }
        match (error.is_empty(), dates) {
            (true, Some((start_date, end_date))) => Ok(FiscalYearUserInput {
                id: id?,
                name: name?,
                start_date,
                end_date,
            }),
            _ => Err(error),
        }
    }
}

/// Body with only an id, for actions such as closing.
#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: uuid::Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn helper(start: &str, end: &str) -> FiscalYearUserInputHelper {
        FiscalYearUserInputHelper {
            id: None,
            name: "2027".to_string(),
            start_date: start.to_string(),
            end_date: end.to_string(),
        }
    }

    #[test]
    fn test_period_rules() {
        let date = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert_eq!(check_period(date("2027-01-01"), date("2027-12-31")), Ok(()));
        assert_eq!(check_period(date("2026-07-01"), date("2027-12-31")), Ok(()));
        assert_eq!(
            check_period(date("2027-01-01"), date("2027-01-01")),
            Err(END_BEFORE_START)
        );
        assert_eq!(
            check_period(date("2027-01-01"), date("2029-01-01")),
            Err(TOO_LONG)
        );
    }

    #[test]
    fn test_input() {
        assert!(FiscalYearUserInput::try_from(helper("2027-01-01", "2027-12-31")).is_ok());
        let error = FiscalYearUserInput::try_from(helper("2027-01-01", "2026-12-31")).unwrap_err();
        assert_eq!(error.end_date, Some(END_BEFORE_START.to_string()));
        let error = FiscalYearUserInput::try_from(helper("01/01/2027", "2027-12-31")).unwrap_err();
        assert_eq!(
            error.start_date,
            Some(IsoDate::VALIDATION_ERROR.to_string())
        );
    }
}
