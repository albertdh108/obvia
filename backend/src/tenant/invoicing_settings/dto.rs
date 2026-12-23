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
use crate::tenant::sales::lines::parse_language;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::Level;
use uuid::Uuid;

pub const DAYS_INVALID: &str = "Adjon meg egy egész számot 0 és 365 között";
pub const VALIDITY_INVALID: &str = "Adjon meg egy egész számot 1 és 365 között";
pub const IBAN_INVALID: &str = "Hibás IBAN";
pub const BIC_INVALID: &str = "Hibás BIC";
pub const UUID_INVALID: &str = "Hibás uuid!";
pub const VAT_PERIOD_INVALID: &str = "Válasszon: havi vagy negyedéves";

/// A text field; `null` counts as empty (a cleared field in the screen).
fn text<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct InvoicingSettingsInputHelper {
    #[serde(default, deserialize_with = "text")]
    pub payment_days: String,
    #[serde(default, deserialize_with = "text")]
    pub quote_validity_days: String,
    #[serde(default, deserialize_with = "text")]
    pub language: String,
    #[serde(default)]
    pub sales_journal_id: Option<String>,
    #[serde(default)]
    pub receivable_account_id: Option<String>,
    #[serde(default)]
    pub revenue_account_id: Option<String>,
    #[serde(default)]
    pub vat_account_id: Option<String>,
    #[serde(default)]
    pub purchase_journal_id: Option<String>,
    #[serde(default)]
    pub payable_account_id: Option<String>,
    #[serde(default)]
    pub deductible_vat_account_id: Option<String>,
    /// Suspense account for unmatched bank amounts; empty: account 499.
    #[serde(default)]
    pub suspense_account_id: Option<String>,
    #[serde(default, deserialize_with = "text")]
    pub iban: String,
    #[serde(default, deserialize_with = "text")]
    pub bic: String,
    /// "true" or "false"; empty is false.
    #[serde(default, deserialize_with = "text")]
    pub peppol_enabled: String,
    /// Expense account for received invoices; empty: none.
    #[serde(default)]
    pub default_expense_account_id: Option<String>,
    /// "month" or "quarter"; empty: unchanged.
    #[serde(default, deserialize_with = "text")]
    pub vat_period: String,
    #[serde(default)]
    pub vat_settlement_payable_account_id: Option<String>,
    #[serde(default)]
    pub vat_settlement_recoverable_account_id: Option<String>,
    // Year-end closing: left out keeps the value; "" or null clears it.
    #[serde(default, deserialize_with = "present")]
    pub closing_journal_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub opening_journal_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub carried_forward_account_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub legal_reserve_account_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub other_reserves_account_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub dividend_account_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub directors_account_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub employees_account_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub other_beneficiaries_account_id: Option<String>,
    /// "true" or "false": the import VAT is reverse-charged on the return
    /// (licence ET 14.000); empty or left out: unchanged.
    #[serde(default, deserialize_with = "text")]
    pub import_vat_deferral: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct InvoicingSettingsInputError {
    pub payment_days: Option<String>,
    pub quote_validity_days: Option<String>,
    pub language: Option<String>,
    pub sales_journal_id: Option<String>,
    pub receivable_account_id: Option<String>,
    pub revenue_account_id: Option<String>,
    pub vat_account_id: Option<String>,
    pub purchase_journal_id: Option<String>,
    pub payable_account_id: Option<String>,
    pub deductible_vat_account_id: Option<String>,
    pub suspense_account_id: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub peppol_enabled: Option<String>,
    pub default_expense_account_id: Option<String>,
    pub vat_period: Option<String>,
    pub vat_settlement_payable_account_id: Option<String>,
    pub vat_settlement_recoverable_account_id: Option<String>,
    pub closing_journal_id: Option<String>,
    pub opening_journal_id: Option<String>,
    pub carried_forward_account_id: Option<String>,
    pub legal_reserve_account_id: Option<String>,
    pub other_reserves_account_id: Option<String>,
    pub dividend_account_id: Option<String>,
    pub directors_account_id: Option<String>,
    pub employees_account_id: Option<String>,
    pub other_beneficiaries_account_id: Option<String>,
    pub import_vat_deferral: Option<String>,
}

impl std::fmt::Display for InvoicingSettingsInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "InvoicingSettingsInputError: {}", json!(self))
    }
}

impl From<InvoicingSettingsInputError> for AppError {
    fn from(value: InvoicingSettingsInputError) -> Self {
        AppError::new(
            Level::DEBUG,
            StatusCode::UNPROCESSABLE_ENTITY,
            AppErrorVisibility::UserFacing,
            json!({"message": "Kérjük ellenőrizze a hibás mezőket!", "fields": value}),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InvoicingSettingsInput {
    pub payment_days: i32,
    pub quote_validity_days: i32,
    pub language: String,
    pub sales_journal_id: Option<Uuid>,
    pub receivable_account_id: Option<Uuid>,
    pub revenue_account_id: Option<Uuid>,
    pub vat_account_id: Option<Uuid>,
    pub purchase_journal_id: Option<Uuid>,
    pub payable_account_id: Option<Uuid>,
    pub deductible_vat_account_id: Option<Uuid>,
    pub suspense_account_id: Option<Uuid>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub peppol_enabled: bool,
    pub default_expense_account_id: Option<Uuid>,
    /// None: unchanged.
    pub vat_period: Option<String>,
    pub vat_settlement_payable_account_id: Option<Uuid>,
    pub vat_settlement_recoverable_account_id: Option<Uuid>,
    /// Year-end closing; None: unchanged, Some(None): cleared.
    pub closing_journal_id: Option<Option<Uuid>>,
    pub opening_journal_id: Option<Option<Uuid>>,
    pub carried_forward_account_id: Option<Option<Uuid>>,
    pub legal_reserve_account_id: Option<Option<Uuid>>,
    pub other_reserves_account_id: Option<Option<Uuid>>,
    pub dividend_account_id: Option<Option<Uuid>>,
    pub directors_account_id: Option<Option<Uuid>>,
    pub employees_account_id: Option<Option<Uuid>>,
    pub other_beneficiaries_account_id: Option<Option<Uuid>>,
    /// None: unchanged.
    pub import_vat_deferral: Option<bool>,
}

/// A field that was sent: `Some` (null becomes `""`); left out: `None`.
fn present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(Some(
        Option::<String>::deserialize(deserializer)?.unwrap_or_default(),
    ))
}

/// None: unchanged; Some(None): cleared; Some(Some(id)): set.
fn keep_or_id(text: &Option<String>, slot: &mut Option<String>) -> Option<Option<Uuid>> {
    let text = text.as_ref()?;
    match optional_id(&Some(text.clone())) {
        Ok(id) => Some(id),
        Err(e) => {
            *slot = Some(e);
            None
        }
    }
}

fn days(text: &str, min: i32, message: &'static str) -> Result<i32, String> {
    match text.trim().parse::<i32>() {
        Ok(days) if (min..=365).contains(&days) => Ok(days),
        _ => Err(message.to_string()),
    }
}

fn optional_id(text: &Option<String>) -> Result<Option<Uuid>, String> {
    match text.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(id) => id.parse().map(Some).map_err(|_| UUID_INVALID.to_string()),
    }
}

/// An IBAN without spaces, capitalised, with valid check digits (ISO 13616).
pub fn normalize_iban(text: &str) -> Result<Option<String>, &'static str> {
    let iban: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if iban.is_empty() {
        return Ok(None);
    }
    if crate::countries::eu::iban_valid(&iban) {
        Ok(Some(iban))
    } else {
        Err(IBAN_INVALID)
    }
}

pub fn normalize_bic(text: &str) -> Result<Option<String>, &'static str> {
    let bic = text.trim().to_uppercase();
    if bic.is_empty() {
        return Ok(None);
    }
    let ok = bic.is_ascii()
        && (bic.len() == 8 || bic.len() == 11)
        && bic[..6].bytes().all(|b| b.is_ascii_uppercase())
        && bic.bytes().all(|b| b.is_ascii_alphanumeric());
    if ok { Ok(Some(bic)) } else { Err(BIC_INVALID) }
}

impl TryFrom<InvoicingSettingsInputHelper> for InvoicingSettingsInput {
    type Error = InvoicingSettingsInputError;

    fn try_from(value: InvoicingSettingsInputHelper) -> Result<Self, Self::Error> {
        let mut error = InvoicingSettingsInputError::default();
        let payment_days = days(&value.payment_days, 0, DAYS_INVALID)
            .map_err(|e| error.payment_days = Some(e))
            .ok();
        let quote_validity_days = days(&value.quote_validity_days, 1, VALIDITY_INVALID)
            .map_err(|e| error.quote_validity_days = Some(e))
            .ok();
        let language = match parse_language(&value.language) {
            Ok(Some(language)) => Some(language),
            Ok(None) => {
                error.language = Some(crate::tenant::sales::lines::REQUIRED.to_string());
                None
            }
            Err(e) => {
                error.language = Some(e.to_string());
                None
            }
        };
        let id = |text: &Option<String>, slot: &mut Option<String>| {
            optional_id(text)
                .map_err(|e| *slot = Some(e))
                .ok()
                .flatten()
        };
        let sales_journal_id = id(&value.sales_journal_id, &mut error.sales_journal_id);
        let receivable_account_id = id(
            &value.receivable_account_id,
            &mut error.receivable_account_id,
        );
        let revenue_account_id = id(&value.revenue_account_id, &mut error.revenue_account_id);
        let vat_account_id = id(&value.vat_account_id, &mut error.vat_account_id);
        let purchase_journal_id = id(&value.purchase_journal_id, &mut error.purchase_journal_id);
        let payable_account_id = id(&value.payable_account_id, &mut error.payable_account_id);
        let deductible_vat_account_id = id(
            &value.deductible_vat_account_id,
            &mut error.deductible_vat_account_id,
        );
        let suspense_account_id = id(&value.suspense_account_id, &mut error.suspense_account_id);
        let iban = normalize_iban(&value.iban)
            .map_err(|e| error.iban = Some(e.to_string()))
            .ok()
            .flatten();
        let bic = normalize_bic(&value.bic)
            .map_err(|e| error.bic = Some(e.to_string()))
            .ok()
            .flatten();
        let peppol_enabled = match value.peppol_enabled.trim() {
            "true" => true,
            "false" | "" => false,
            _ => {
                error.peppol_enabled =
                    Some(crate::tenant::customers::dto::user_input::FLAG_INVALID.to_string());
                false
            }
        };
        let default_expense_account_id = id(
            &value.default_expense_account_id,
            &mut error.default_expense_account_id,
        );
        let vat_period = match value.vat_period.trim() {
            "" => None,
            p @ ("month" | "quarter") => Some(p.to_string()),
            _ => {
                error.vat_period = Some(VAT_PERIOD_INVALID.to_string());
                None
            }
        };
        let vat_settlement_payable_account_id = id(
            &value.vat_settlement_payable_account_id,
            &mut error.vat_settlement_payable_account_id,
        );
        let vat_settlement_recoverable_account_id = id(
            &value.vat_settlement_recoverable_account_id,
            &mut error.vat_settlement_recoverable_account_id,
        );
        let closing_journal_id =
            keep_or_id(&value.closing_journal_id, &mut error.closing_journal_id);
        let opening_journal_id =
            keep_or_id(&value.opening_journal_id, &mut error.opening_journal_id);
        let carried_forward_account_id = keep_or_id(
            &value.carried_forward_account_id,
            &mut error.carried_forward_account_id,
        );
        let legal_reserve_account_id = keep_or_id(
            &value.legal_reserve_account_id,
            &mut error.legal_reserve_account_id,
        );
        let other_reserves_account_id = keep_or_id(
            &value.other_reserves_account_id,
            &mut error.other_reserves_account_id,
        );
        let dividend_account_id =
            keep_or_id(&value.dividend_account_id, &mut error.dividend_account_id);
        let directors_account_id =
            keep_or_id(&value.directors_account_id, &mut error.directors_account_id);
        let employees_account_id =
            keep_or_id(&value.employees_account_id, &mut error.employees_account_id);
        let other_beneficiaries_account_id = keep_or_id(
            &value.other_beneficiaries_account_id,
            &mut error.other_beneficiaries_account_id,
        );
        let import_vat_deferral = match value.import_vat_deferral.trim() {
            "" => None,
            "true" => Some(true),
            "false" => Some(false),
            _ => {
                error.import_vat_deferral =
                    Some(crate::tenant::customers::dto::user_input::FLAG_INVALID.to_string());
                None
            }
        };
        if error != InvoicingSettingsInputError::default() {
            return Err(error);
        }
        Ok(InvoicingSettingsInput {
            payment_days: payment_days.unwrap_or_default(),
            quote_validity_days: quote_validity_days.unwrap_or_default(),
            language: language.unwrap_or_default(),
            sales_journal_id,
            receivable_account_id,
            revenue_account_id,
            vat_account_id,
            purchase_journal_id,
            payable_account_id,
            deductible_vat_account_id,
            suspense_account_id,
            iban,
            bic,
            peppol_enabled,
            default_expense_account_id,
            vat_period,
            vat_settlement_payable_account_id,
            vat_settlement_recoverable_account_id,
            closing_journal_id,
            opening_journal_id,
            carried_forward_account_id,
            legal_reserve_account_id,
            other_reserves_account_id,
            dividend_account_id,
            directors_account_id,
            employees_account_id,
            import_vat_deferral,
            other_beneficiaries_account_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_iban() {
        assert_eq!(
            normalize_iban("be71 0961 2345 6769"),
            Ok(Some("BE71096123456769".to_string()))
        );
        assert_eq!(normalize_iban("BE72096123456769"), Err(IBAN_INVALID));
        assert_eq!(normalize_iban(""), Ok(None));
        // As typed in the settings screen, and with no-break spaces from a
        // bank statement.
        assert_eq!(
            normalize_iban("BE68 5390 0754 7034"),
            Ok(Some("BE68539007547034".to_string()))
        );
        assert_eq!(
            normalize_iban("BE68\u{a0}5390\u{a0}0754\u{a0}7034"),
            Ok(Some("BE68539007547034".to_string()))
        );
        assert_eq!(normalize_iban("ÉE68 5390 0754 7034"), Err(IBAN_INVALID));
        assert_eq!(normalize_bic("ÉEBABEBB"), Err(BIC_INVALID));
    }

    #[test]
    fn test_bic() {
        assert_eq!(normalize_bic("gebabebb"), Ok(Some("GEBABEBB".to_string())));
        assert_eq!(normalize_bic("GEB"), Err(BIC_INVALID));
    }

    #[test]
    fn test_input_from_the_screen() {
        let helper: InvoicingSettingsInputHelper = serde_json::from_value(serde_json::json!({
            "payment_days": "30", "quote_validity_days": "30", "language": "nl",
            "sales_journal_id": null, "iban": "BE68 5390 0754 7034", "bic": "gebabebb",
        }))
        .unwrap();
        let input = InvoicingSettingsInput::try_from(helper).unwrap();
        assert_eq!(input.iban.as_deref(), Some("BE68539007547034"));
        assert_eq!(input.bic.as_deref(), Some("GEBABEBB"));
        // A cleared field may come as null.
        let helper: InvoicingSettingsInputHelper = serde_json::from_value(serde_json::json!({
            "payment_days": "30", "quote_validity_days": "30", "language": "nl",
            "iban": null, "bic": null,
        }))
        .unwrap();
        let input = InvoicingSettingsInput::try_from(helper).unwrap();
        assert_eq!((input.iban, input.bic), (None, None));
        // Year-end fields: left out keeps, null or "" clears, an id sets.
        assert_eq!(input.closing_journal_id, None);
        let helper: InvoicingSettingsInputHelper = serde_json::from_value(serde_json::json!({
            "payment_days": "30", "quote_validity_days": "30", "language": "nl",
            "closing_journal_id": null, "opening_journal_id": "",
            "carried_forward_account_id": Uuid::max().to_string(),
            "dividend_account_id": "x",
        }))
        .unwrap();
        let error = InvoicingSettingsInput::try_from(helper.clone()).unwrap_err();
        assert_eq!(error.dividend_account_id.as_deref(), Some(UUID_INVALID));
        let helper = InvoicingSettingsInputHelper {
            dividend_account_id: None,
            ..helper
        };
        let input = InvoicingSettingsInput::try_from(helper).unwrap();
        assert_eq!(input.closing_journal_id, Some(None));
        assert_eq!(input.opening_journal_id, Some(None));
        assert_eq!(input.carried_forward_account_id, Some(Some(Uuid::max())));
        assert_eq!(input.dividend_account_id, None);
    }

    #[test]
    fn test_input() {
        let input = InvoicingSettingsInput::try_from(InvoicingSettingsInputHelper {
            payment_days: "30".into(),
            quote_validity_days: "14".into(),
            language: "fr".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(input.payment_days, 30);
        assert_eq!(input.language, "fr");
        let error = InvoicingSettingsInput::try_from(InvoicingSettingsInputHelper {
            payment_days: "400".into(),
            quote_validity_days: "0".into(),
            language: "de".into(),
            ..Default::default()
        })
        .unwrap_err();
        assert!(error.payment_days.is_some() && error.quote_validity_days.is_some());
        assert!(error.language.is_some());
    }
}
