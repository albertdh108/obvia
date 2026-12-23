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

//! Input of the lines of quotes and invoices, shared by both.

use crate::common::types::UuidVO;
use crate::common::value_object::{ValueObjectError, ValueObjectOptional, ValueObjectRequired};
use crate::tenant::sales::calc::{
    Discount, QUANTITY_ZERO, TOO_LARGE, fits_amount, line_net, parse_decimal,
};
use bigdecimal::{BigDecimal, Zero};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const REQUIRED: &str = ValueObjectError::REQUIRED;
pub const DESCRIPTION_TOO_LONG: &str = "A leírás legfeljebb 500 karakter lehet";
pub const DISCOUNT_TYPE_INVALID: &str = "Hibás kedvezménytípus";
pub const TOO_MANY_LINES: &str = "Egy dokumentum legfeljebb 500 sorból állhat";
pub const LANGUAGE_INVALID: &str = "Hibás nyelv";

pub const MAX_LINES: usize = 500;

/// The languages a document can be written in.
pub const LANGUAGES: [&str; 4] = ["hu", "en", "nl", "fr"];

/// A language code, or the error; an empty text is `None`.
pub fn parse_language(text: &str) -> Result<Option<String>, &'static str> {
    match text.trim() {
        "" => Ok(None),
        code if LANGUAGES.contains(&code) => Ok(Some(code.to_string())),
        _ => Err(LANGUAGE_INVALID),
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SalesLineHelper {
    #[serde(default)]
    pub product_id: Option<String>,
    #[serde(default)]
    pub service_id: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub quantity: String,
    #[serde(default)]
    pub unit_price: String,
    #[serde(default)]
    pub discount_type: String,
    #[serde(default)]
    pub discount_value: String,
    #[serde(default)]
    pub tax_id: String,
    /// The order line an invoice line invoices (kept when a draft invoice
    /// or credit note is saved again); ignored on other documents.
    #[serde(default)]
    pub sales_order_line_id: Option<String>,
    /// Margin scheme only: the purchase price per unit of the goods
    /// (art. 58 §4 WBTW); empty on other lines.
    #[serde(default)]
    pub purchase_price: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SalesLineError {
    pub product_id: Option<String>,
    pub service_id: Option<String>,
    pub description: Option<String>,
    pub quantity: Option<String>,
    pub unit_price: Option<String>,
    pub discount_type: Option<String>,
    pub discount_value: Option<String>,
    pub tax_id: Option<String>,
    pub sales_order_line_id: Option<String>,
    pub purchase_price: Option<String>,
}

impl SalesLineError {
    pub fn is_empty(&self) -> bool {
        *self == SalesLineError::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SalesLineInput {
    pub product_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub description: String,
    pub quantity: BigDecimal,
    pub unit_price: BigDecimal,
    pub discount: Discount,
    pub discount_value: BigDecimal,
    pub tax_id: Uuid,
    /// Calculated by the server.
    pub net: BigDecimal,
    /// Invoice lines only: the order line it invoices.
    pub sales_order_line_id: Option<Uuid>,
    /// Margin scheme: the purchase price per unit.
    pub purchase_price: Option<BigDecimal>,
}

fn optional_uuid(text: &Option<String>) -> Result<Option<Uuid>, String> {
    text.clone()
        .unwrap_or_default()
        .parse::<ValueObjectOptional<UuidVO>>()
        .map(|v| v.as_uuid())
        .map_err(|e| e.to_string())
}

/// Reads one line and calculates its net amount.
/// The error lists every field of the line, so it is as large as the line.
#[expect(clippy::result_large_err)]
pub fn parse_line(helper: &SalesLineHelper) -> Result<SalesLineInput, SalesLineError> {
    let mut error = SalesLineError::default();
    let product_id = optional_uuid(&helper.product_id).unwrap_or_else(|e| {
        error.product_id = Some(e);
        None
    });
    let service_id = optional_uuid(&helper.service_id).unwrap_or_else(|e| {
        error.service_id = Some(e);
        None
    });
    let sales_order_line_id = optional_uuid(&helper.sales_order_line_id).unwrap_or_else(|e| {
        error.sales_order_line_id = Some(e);
        None
    });
    let description = helper.description.trim().to_string();
    if description.is_empty() {
        error.description = Some(REQUIRED.to_string());
    } else if description.chars().count() > 500 {
        error.description = Some(DESCRIPTION_TOO_LONG.to_string());
    }
    let decimal =
        |text: &str, int: usize, dec: usize, slot: &mut Option<String>| match parse_decimal(
            text, int, dec,
        ) {
            Ok(Some(value)) => Some(value),
            Ok(None) => {
                *slot = Some(REQUIRED.to_string());
                None
            }
            Err(message) => {
                *slot = Some(message.to_string());
                None
            }
        };
    let quantity = decimal(&helper.quantity, 12, 3, &mut error.quantity);
    let unit_price = decimal(&helper.unit_price, 11, 4, &mut error.unit_price);
    let discount = Discount::parse(helper.discount_type.trim());
    if discount.is_none() {
        error.discount_type = Some(DISCOUNT_TYPE_INVALID.to_string());
    }
    let discount_value = match (discount, helper.discount_value.trim()) {
        (Some(Discount::None) | None, _) => Some(BigDecimal::zero()),
        (_, text) => decimal(text, 11, 4, &mut error.discount_value),
    };
    let purchase_price = match parse_decimal(&helper.purchase_price, 11, 4) {
        Ok(value) => value,
        Err(message) => {
            error.purchase_price = Some(message.to_string());
            None
        }
    };
    let tax_id = helper
        .tax_id
        .parse::<ValueObjectRequired<UuidVO>>()
        .map_err(|e| error.tax_id = Some(e.to_string()))
        .ok()
        .and_then(|v| v.as_uuid().ok());
    if let Some(quantity) = &quantity
        && *quantity <= BigDecimal::zero()
    {
        error.quantity = Some(QUANTITY_ZERO.to_string());
    }
    let net = match (&quantity, &unit_price, discount, &discount_value) {
        (Some(q), Some(p), Some(d), Some(v)) if error.quantity.is_none() => {
            match line_net(q, p, d, v) {
                // The net is stored as numeric(15, 2).
                Ok(net) if !fits_amount(&net) => {
                    error.quantity = Some(TOO_LARGE.to_string());
                    None
                }
                Ok(net) => Some(net),
                Err(message) => {
                    error.discount_value = Some(message.to_string());
                    None
                }
            }
        }
        _ => None,
    };
    match (quantity, unit_price, discount, discount_value, tax_id, net) {
        (
            Some(quantity),
            Some(unit_price),
            Some(discount),
            Some(discount_value),
            Some(tax_id),
            Some(net),
        ) if error.is_empty() => Ok(SalesLineInput {
            product_id,
            service_id,
            description,
            quantity,
            unit_price,
            discount,
            discount_value,
            tax_id,
            net,
            sales_order_line_id,
            purchase_price,
        }),
        _ => Err(error),
    }
}

/// Reads all lines; the errors are per line (None for a good line).
pub fn parse_lines(
    helpers: &[SalesLineHelper],
) -> Result<Vec<SalesLineInput>, Vec<Option<SalesLineError>>> {
    let parsed: Vec<Result<SalesLineInput, SalesLineError>> =
        helpers.iter().map(parse_line).collect();
    if parsed.iter().all(Result::is_ok) {
        Ok(parsed.into_iter().filter_map(Result::ok).collect())
    } else {
        Err(parsed.into_iter().map(Result::err).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn helper() -> SalesLineHelper {
        SalesLineHelper {
            description: "Oil filter".to_string(),
            quantity: "2".to_string(),
            unit_price: "12,50".to_string(),
            discount_type: "percent".to_string(),
            discount_value: "10".to_string(),
            tax_id: Uuid::now_v7().to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn test_parse_line_calculates_the_net() {
        let line = parse_line(&helper()).unwrap();
        assert_eq!(line.net, BigDecimal::from_str("22.50").unwrap());
        assert_eq!(line.discount, Discount::Percent);
    }

    #[test]
    fn test_parse_line_errors() {
        let error = parse_line(&SalesLineHelper {
            description: " ".to_string(),
            quantity: "0".to_string(),
            unit_price: "1e5".to_string(),
            discount_type: "half".to_string(),
            tax_id: "x".to_string(),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(error.description.as_deref(), Some(REQUIRED));
        assert!(error.quantity.is_some());
        assert!(error.unit_price.is_some());
        assert_eq!(error.discount_type.as_deref(), Some(DISCOUNT_TYPE_INVALID));
        assert!(error.tax_id.is_some());
    }

    #[test]
    fn test_amount_discount_larger_than_the_line() {
        let error = parse_line(&SalesLineHelper {
            discount_type: "amount".to_string(),
            discount_value: "30".to_string(),
            ..helper()
        })
        .unwrap_err();
        assert!(error.discount_value.is_some());
    }

    #[test]
    fn test_a_net_too_large_for_the_database_is_a_field_error() {
        let error = parse_line(&SalesLineHelper {
            quantity: "99999999999".into(),
            unit_price: "99999999999".into(),
            ..helper()
        })
        .unwrap_err();
        assert_eq!(error.quantity.as_deref(), Some(TOO_LARGE));
    }

    #[test]
    fn test_languages() {
        assert_eq!(parse_language("fr"), Ok(Some("fr".to_string())));
        assert_eq!(parse_language(""), Ok(None));
        assert_eq!(parse_language("de"), Err(LANGUAGE_INVALID));
    }
}
