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

//! Input of the opening balance calls. All fields are text, parsed here.

use crate::common::value_object::ValueObjectError;
use crate::countries::be::ogm;
use crate::tenant::journal_entries::dto::user_input::LineCurrency;
use crate::tenant::year_end::dto::{parse_amount, text};
use bigdecimal::{BigDecimal, Signed, Zero};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

pub use crate::tenant::year_end::dto::{YearQuery, parse_id, parse_version};

pub const REQUIRED: &str = ValueObjectError::REQUIRED;
pub const DATE_INVALID: &str = "Hibás dátum";
pub const DEBIT_OR_CREDIT: &str = "Adjon meg tartozik vagy követel összeget, ne mindkettőt";
pub const DOCUMENT_NEEDS_CONTACT: &str = "Bizonylatszámhoz partner szükséges";
pub const NEEDS_DOCUMENT_NUMBER: &str = "Ehhez bizonylatszám szükséges";
pub const REFERENCE_INVALID: &str = "Hibás strukturált közlemény";
pub const DUE_BEFORE_DOCUMENT: &str = "A fizetési határidő nem lehet a bizonylat dátuma előtt";
pub const TOO_LONG: &str = "Túl hosszú szöveg";
pub const CURRENCY_INVALID: &str = "A pénznem háromjegyű ISO 4217 kód (pl. USD)";
pub const AMOUNT_CURRENCY_POSITIVE: &str = "A devizaösszegnek nullánál nagyobbnak kell lennie";

/// A line as typed; the account by code, the contact by id.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LineInput {
    #[serde(default, deserialize_with = "text")]
    pub account_code: String,
    #[serde(default, deserialize_with = "text")]
    pub contact_id: String,
    #[serde(default, deserialize_with = "text")]
    pub debit: String,
    #[serde(default, deserialize_with = "text")]
    pub credit: String,
    #[serde(default, deserialize_with = "text")]
    pub document_number: String,
    #[serde(default, deserialize_with = "text")]
    pub document_date: String,
    #[serde(default, deserialize_with = "text")]
    pub due_date: String,
    #[serde(default, deserialize_with = "text")]
    pub payment_reference: String,
    /// An open item in another currency: its ISO 4217 code and the amount
    /// still open in it (`debit` or `credit` is its value in company
    /// currency). Added in 0.38 (docs/currency.md).
    #[serde(default, deserialize_with = "text")]
    pub currency_code: String,
    #[serde(default, deserialize_with = "text")]
    pub amount_currency: String,
}

/// `PUT /save`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SaveInput {
    #[serde(default, deserialize_with = "text")]
    pub fiscal_year_id: String,
    /// Empty for the first save.
    #[serde(default, deserialize_with = "text")]
    pub updated_at: String,
    #[serde(default)]
    pub lines: Vec<LineInput>,
}

/// `POST /post`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PostInput {
    #[serde(default, deserialize_with = "text")]
    pub fiscal_year_id: String,
    #[serde(default, deserialize_with = "text")]
    pub updated_at: String,
}

/// `GET /open_items?customer_id=&open_only=`.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct OpenItemsQuery {
    #[serde(default)]
    pub customer_id: String,
    #[serde(default)]
    pub open_only: String,
}

/// A parsed line, its account still by code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineDraft {
    pub account_code: String,
    pub customer_id: Option<Uuid>,
    pub debit: BigDecimal,
    pub credit: BigDecimal,
    pub document_number: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub payment_reference: Option<String>,
    pub currency: Option<LineCurrency>,
}

/// A line ready to be stored.
#[derive(Clone, Debug, PartialEq)]
pub struct LineData {
    pub account_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub debit: BigDecimal,
    pub credit: BigDecimal,
    pub document_number: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub payment_reference: Option<String>,
    /// The currency of an open item and its amount in it.
    pub currency: Option<LineCurrency>,
}

fn optional(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// `YYYY-MM-DD` or `DD/MM/YYYY` (also with `-` or `.`); empty is none.
pub fn parse_date(text: &str) -> Result<Option<NaiveDate>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(text, f).ok())
        .map(Some)
        .ok_or(DATE_INVALID)
}

/// A Belgian structured reference: its 12 digits; empty is none.
pub fn parse_reference(text: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let allowed = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '*' | '/' | ' ' | '.'));
    match ogm::digits_if_valid(text) {
        Some(digits) if allowed => Ok(Some(digits)),
        _ => Err(REFERENCE_INVALID),
    }
}

impl LineInput {
    /// The line, or its errors per field.
    pub fn parse(&self) -> Result<LineDraft, Map<String, Value>> {
        let mut errors = Map::new();
        let mut fail = |name: &str, message: &str| {
            errors
                .entry(name.to_string())
                .or_insert_with(|| message.into());
        };
        let account_code = self.account_code.trim().to_string();
        if account_code.is_empty() {
            fail("account_code", REQUIRED);
        }
        let customer_id = match optional(&self.contact_id) {
            None => None,
            Some(id) => parse_id(&id).inspect_err(|e| fail("contact_id", e)).ok(),
        };
        let mut amount = |name: &str, text: &str| {
            parse_amount(text)
                .inspect_err(|e| fail(name, e))
                .unwrap_or_else(|_| BigDecimal::zero())
        };
        let debit = amount("debit", &self.debit);
        let credit = amount("credit", &self.credit);
        let document_number = optional(&self.document_number);
        let mut date = |name: &str, text: &str| {
            parse_date(text)
                .inspect_err(|e| fail(name, e))
                .ok()
                .flatten()
        };
        let document_date = date("document_date", &self.document_date);
        let due_date = date("due_date", &self.due_date);
        let payment_reference = parse_reference(&self.payment_reference)
            .inspect_err(|e| fail("payment_reference", e))
            .ok()
            .flatten();
        if debit.is_zero() == credit.is_zero() {
            fail("debit", DEBIT_OR_CREDIT);
        }
        let code = self.currency_code.trim().to_ascii_uppercase();
        let currency = match (code.as_str(), self.amount_currency.trim()) {
            ("", "") => None,
            (code, text) => {
                if code.len() != 3 || !code.chars().all(|c| c.is_ascii_uppercase()) {
                    fail("currency_code", CURRENCY_INVALID);
                }
                let amount = parse_amount(text)
                    .inspect_err(|e| fail("amount_currency", e))
                    .unwrap_or_else(|_| BigDecimal::zero());
                if !amount.is_positive() {
                    fail("amount_currency", AMOUNT_CURRENCY_POSITIVE);
                }
                if document_number.is_none() {
                    fail("currency_code", NEEDS_DOCUMENT_NUMBER);
                }
                Some(LineCurrency {
                    code: code.to_string(),
                    amount,
                })
            }
        };
        match &document_number {
            Some(number) => {
                if number.chars().count() > 50 {
                    fail("document_number", TOO_LONG);
                }
                if customer_id.is_none() && optional(&self.contact_id).is_none() {
                    fail("contact_id", DOCUMENT_NEEDS_CONTACT);
                }
            }
            None => {
                if document_date.is_some() {
                    fail("document_date", NEEDS_DOCUMENT_NUMBER);
                }
                if due_date.is_some() {
                    fail("due_date", NEEDS_DOCUMENT_NUMBER);
                }
                if payment_reference.is_some() {
                    fail("payment_reference", NEEDS_DOCUMENT_NUMBER);
                }
            }
        }
        if let (Some(document), Some(due)) = (document_date, due_date)
            && due < document
        {
            fail("due_date", DUE_BEFORE_DOCUMENT);
        }
        if errors.is_empty() {
            Ok(LineDraft {
                account_code,
                customer_id,
                debit,
                credit,
                document_number,
                document_date,
                due_date,
                payment_reference,
                currency,
            })
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(code: &str, debit: &str, credit: &str) -> LineInput {
        LineInput {
            account_code: code.into(),
            debit: debit.into(),
            credit: credit.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_plain_line() {
        let draft = line(" 550 ", "1210,50", "").parse().unwrap();
        assert_eq!(draft.account_code, "550");
        assert_eq!(format!("{:.2}", draft.debit), "1210.50");
        assert_eq!(format!("{:.2}", draft.credit), "0.00");
    }

    #[test]
    fn debit_or_credit_not_both() {
        assert_eq!(
            line("550", "1", "1").parse().unwrap_err()["debit"],
            DEBIT_OR_CREDIT
        );
        assert_eq!(
            line("550", "", "").parse().unwrap_err()["debit"],
            DEBIT_OR_CREDIT
        );
        assert_eq!(
            line("", "1", "").parse().unwrap_err()["account_code"],
            REQUIRED
        );
    }

    #[test]
    fn an_open_item() {
        let mut input = line("400", "121", "");
        input.document_number = "F2026-17".into();
        assert_eq!(
            input.parse().unwrap_err()["contact_id"],
            DOCUMENT_NEEDS_CONTACT
        );
        input.contact_id = Uuid::from_u128(7).to_string();
        input.document_date = "15/11/2026".into();
        input.due_date = "2026-12-15".into();
        input.payment_reference = "+++090/9337/55493+++".into();
        let draft = input.parse().unwrap();
        assert_eq!(draft.customer_id, Some(Uuid::from_u128(7)));
        assert_eq!(draft.document_date, NaiveDate::from_ymd_opt(2026, 11, 15));
        assert_eq!(draft.payment_reference.as_deref(), Some("090933755493"));
        input.due_date = "2026-11-01".into();
        assert_eq!(input.parse().unwrap_err()["due_date"], DUE_BEFORE_DOCUMENT);
    }

    #[test]
    fn references_and_dates_need_a_document() {
        let mut input = line("400", "121", "");
        input.payment_reference = "090933755493".into();
        input.document_date = "2026-11-15".into();
        let errors = input.parse().unwrap_err();
        assert_eq!(errors["payment_reference"], NEEDS_DOCUMENT_NUMBER);
        assert_eq!(errors["document_date"], NEEDS_DOCUMENT_NUMBER);
        input.payment_reference = "090933755494".into();
        assert_eq!(
            input.parse().unwrap_err()["payment_reference"],
            REFERENCE_INVALID
        );
        input.document_date = "31/02/2026".into();
        assert_eq!(input.parse().unwrap_err()["document_date"], DATE_INVALID);
    }
}
