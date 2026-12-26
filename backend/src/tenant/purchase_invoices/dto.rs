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

//! Input of purchase documents. Every field is read as text.

use crate::tenant::document_currency::{CurrencyInput, parse_currency_input};
use crate::common::types::{IsoDate, UuidVO};
use crate::common::value_object::{ValueObjectOptional, ValueObjectRequired};
use crate::tenant::customers::dto::user_input::FLAG_INVALID;
use crate::tenant::sales::calc::{QUANTITY_ZERO, TOO_LARGE, cents, fits_amount, parse_decimal};
use crate::tenant::sales::document::{DocumentInputError, NOTES_TOO_LONG, SECOND_DATE_BEFORE};
use crate::tenant::sales::lines::{DESCRIPTION_TOO_LONG, MAX_LINES, REQUIRED, TOO_MANY_LINES};
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const SUPPLIER_NUMBER_TOO_LONG: &str = "A szállítói számlaszám legfeljebb 100 karakter lehet";
pub const DEDUCTIBLE_TOO_LARGE: &str = "A levonható rész legfeljebb 100% lehet";

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PurchaseLineHelper {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub quantity: String,
    /// Excl. VAT, at most four decimals.
    #[serde(default)]
    pub unit_price: String,
    #[serde(default)]
    pub tax_id: String,
    /// Empty: 100.
    #[serde(default)]
    pub deductible_percent: String,
    /// Empty: the supplier's expense account.
    #[serde(default)]
    pub expense_account_id: String,
    /// The purchase order line the line bills. Left out: the link the line
    /// at this position has now is kept (a client that does not know the
    /// field cannot unlink a bill of an order by saving it); null or empty:
    /// none.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>)]
    pub purchase_order_line_id: Option<Option<String>>,
}

/// A field that is present, also as null: `Some(None)` for null, so a
/// left-out field (`None`, from `default`) differs from null.
fn present<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

/// A purchase invoice as the client sends it. Empty `due_date`: the invoice
/// date plus the supplier's payment term (else the settings'); empty
/// `reverse_charge`: on for a supplier with a VAT number of another EU
/// country.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct PurchaseInvoiceInputHelper {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub supplier_id: String,
    #[serde(default)]
    pub supplier_number: String,
    #[serde(default)]
    pub invoice_date: String,
    #[serde(default)]
    pub due_date: String,
    /// "true", "false" or empty.
    #[serde(default)]
    pub reverse_charge: String,
    #[serde(default)]
    pub notes: String,
    /// The structured communication the supplier asks (docs/payments.md).
    #[serde(default)]
    pub payment_reference: String,
    #[serde(default)]
    pub lines: Vec<PurchaseLineHelper>,
    /// ISO 4217 code of the document currency; empty: unchanged (a new
    /// document: the company currency). Added in 0.38 (docs/currency.md).
    #[serde(default)]
    pub currency_code: String,
    /// A rate agreed with the supplier (units of the document currency for
    /// one unit of the company currency); empty: the rate of the table.
    #[serde(default)]
    pub currency_rate: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseLineInput {
    pub description: String,
    pub quantity: BigDecimal,
    pub unit_price: BigDecimal,
    pub tax_id: Uuid,
    pub deductible_percent: BigDecimal,
    pub expense_account_id: Option<Uuid>,
    /// Quantity × unit price, rounded to cents.
    pub net: BigDecimal,
    pub purchase_order_line_id: Option<Uuid>,
    /// The field was left out: keep the stored link of the line.
    pub keep_order_link: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseInvoiceInput {
    pub id: Option<Uuid>,
    pub supplier_id: Uuid,
    pub supplier_number: String,
    pub invoice_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub reverse_charge: Option<bool>,
    pub notes: String,
    pub payment_reference: Option<String>,
    pub lines: Vec<PurchaseLineInput>,
    pub currency: CurrencyInput,
}

/// Ready to be stored: due date, reverse charge and expense accounts filled
/// in.
#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseDraft {
    pub id: Option<Uuid>,
    pub supplier_id: Uuid,
    pub supplier_number: String,
    pub invoice_date: NaiveDate,
    pub due_date: NaiveDate,
    pub reverse_charge: bool,
    pub notes: String,
    pub payment_reference: Option<String>,
    /// Set only by the purchase orders module (a bill made from an order).
    pub purchase_order_id: Option<Uuid>,
    pub lines: Vec<PurchaseDraftLine>,
    pub currency: CurrencyInput,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseDraftLine {
    pub description: String,
    pub quantity: BigDecimal,
    pub unit_price: BigDecimal,
    pub tax_id: Uuid,
    pub deductible_percent: BigDecimal,
    pub expense_account_id: Uuid,
    pub net: BigDecimal,
    pub purchase_order_line_id: Option<Uuid>,
    /// Saving a draft again: keep the link the stored line at this
    /// position has (the client left the field out).
    pub keep_order_link: bool,
}

/// `{ id, supplier_number }`: a draft credit note for a final purchase
/// invoice, with the number of the supplier's credit note.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct CreditInput {
    pub id: Uuid,
    #[serde(default)]
    pub supplier_number: String,
}

/// The form of `/attachments/upload` (multipart/form-data).
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
pub struct AttachmentUploadForm {
    /// The purchase invoice (a draft).
    pub purchase_invoice_id: String,
    /// A PDF, PNG or JPEG file of at most 10 MB.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

/// The supplier's number: required, at most 100 characters.
pub fn parse_supplier_number(text: &str) -> Result<String, &'static str> {
    let number = text.trim().to_string();
    if number.is_empty() {
        Err(REQUIRED)
    } else if number.chars().count() > 100 {
        Err(SUPPLIER_NUMBER_TOO_LONG)
    } else {
        Ok(number)
    }
}

fn parse_line(helper: &PurchaseLineHelper) -> Result<PurchaseLineInput, Value> {
    let mut error = Map::new();
    let description = helper.description.trim().to_string();
    if description.is_empty() {
        error.insert("description".into(), REQUIRED.into());
    } else if description.chars().count() > 500 {
        error.insert("description".into(), DESCRIPTION_TOO_LONG.into());
    }
    let mut decimal = |field: &str, text: &str, int: usize, dec: usize, default: Option<i32>| {
        match parse_decimal(text, int, dec) {
            Ok(Some(value)) => Some(value),
            Ok(None) => match default {
                Some(value) => Some(BigDecimal::from(value)),
                None => {
                    error.insert(field.into(), REQUIRED.into());
                    None
                }
            },
            Err(message) => {
                error.insert(field.into(), message.into());
                None
            }
        }
    };
    let quantity = decimal("quantity", &helper.quantity, 12, 3, None);
    let unit_price = decimal("unit_price", &helper.unit_price, 11, 4, None);
    let deductible_percent = decimal(
        "deductible_percent",
        &helper.deductible_percent,
        3,
        2,
        Some(100),
    );
    if quantity.as_ref().is_some_and(|q| *q <= BigDecimal::zero()) {
        error.insert("quantity".into(), QUANTITY_ZERO.into());
    }
    let hundred = BigDecimal::from(100);
    if deductible_percent.as_ref().is_some_and(|p| *p > hundred) {
        error.insert("deductible_percent".into(), DEDUCTIBLE_TOO_LARGE.into());
    }
    let tax_id = helper
        .tax_id
        .parse::<ValueObjectRequired<UuidVO>>()
        .map_err(|e| error.insert("tax_id".into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_uuid().ok());
    let expense_account_id = helper
        .expense_account_id
        .parse::<ValueObjectOptional<UuidVO>>()
        .map_err(|e| error.insert("expense_account_id".into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_uuid());
    let keep_order_link = helper.purchase_order_line_id.is_none();
    let purchase_order_line_id = helper
        .purchase_order_line_id
        .clone()
        .flatten()
        .unwrap_or_default()
        .parse::<ValueObjectOptional<UuidVO>>()
        .map_err(|e| error.insert("purchase_order_line_id".into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_uuid());
    let net = match (&quantity, &unit_price) {
        (Some(q), Some(p)) => {
            let net = cents(&(q * p));
            if !fits_amount(&net) {
                error.insert("quantity".into(), TOO_LARGE.into());
            }
            Some(net)
        }
        _ => None,
    };
    match (quantity, unit_price, deductible_percent, tax_id, net) {
        (Some(quantity), Some(unit_price), Some(deductible_percent), Some(tax_id), Some(net))
            if error.is_empty() =>
        {
            Ok(PurchaseLineInput {
                description,
                quantity,
                unit_price,
                tax_id,
                deductible_percent,
                expense_account_id,
                net,
                purchase_order_line_id,
                keep_order_link,
            })
        }
        _ => Err(Value::Object(error)),
    }
}

pub const PAYMENT_REFERENCE_TOO_LONG: &str = "A strukturált közlemény legfeljebb 35 karakter lehet";

impl TryFrom<PurchaseInvoiceInputHelper> for PurchaseInvoiceInput {
    type Error = DocumentInputError;

    fn try_from(value: PurchaseInvoiceInputHelper) -> Result<Self, Self::Error> {
        let mut fields = Map::new();
        let id = value
            .id
            .clone()
            .unwrap_or_default()
            .parse::<ValueObjectOptional<UuidVO>>()
            .map_err(|e| fields.insert("id".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_uuid());
        let supplier_id = value
            .supplier_id
            .parse::<ValueObjectRequired<UuidVO>>()
            .map_err(|e| fields.insert("supplier_id".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_uuid().ok());
        let supplier_number = parse_supplier_number(&value.supplier_number)
            .map_err(|e| fields.insert("supplier_number".into(), e.into()))
            .ok();
        let invoice_date = value
            .invoice_date
            .parse::<ValueObjectRequired<IsoDate>>()
            .map_err(|e| fields.insert("invoice_date".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_date_naive().ok().copied());
        let due_date = value
            .due_date
            .parse::<ValueObjectOptional<IsoDate>>()
            .map_err(|e| fields.insert("due_date".into(), e.to_string().into()))
            .ok()
            .and_then(|v| v.as_date_naive().copied());
        if let (Some(date), Some(due)) = (invoice_date, due_date)
            && due < date
        {
            fields.insert("due_date".into(), SECOND_DATE_BEFORE.into());
        }
        let reverse_charge = match value.reverse_charge.trim() {
            "" => None,
            "true" => Some(true),
            "false" => Some(false),
            _ => {
                fields.insert("reverse_charge".into(), FLAG_INVALID.into());
                None
            }
        };
        let notes = value.notes.trim().to_string();
        if notes.chars().count() > 2000 {
            fields.insert("notes".into(), NOTES_TOO_LONG.into());
        }
        let currency =
            parse_currency_input(&value.currency_code, &value.currency_rate, &mut fields);
        let payment_reference =
            Some(value.payment_reference.trim().to_string()).filter(|r| !r.is_empty());
        if payment_reference
            .as_ref()
            .is_some_and(|r| r.chars().count() > 35)
        {
            fields.insert(
                "payment_reference".into(),
                PAYMENT_REFERENCE_TOO_LONG.into(),
            );
        }
        let lines = if value.lines.len() > MAX_LINES {
            fields.insert("lines".into(), TOO_MANY_LINES.into());
            None
        } else {
            let parsed: Vec<Result<PurchaseLineInput, Value>> =
                value.lines.iter().map(parse_line).collect();
            if parsed.iter().all(Result::is_ok) {
                Some(
                    parsed
                        .into_iter()
                        .filter_map(Result::ok)
                        .collect::<Vec<_>>(),
                )
            } else {
                let errors: Vec<Value> = parsed
                    .into_iter()
                    .map(|r| r.err().unwrap_or(Value::Null))
                    .collect();
                fields.insert("line_errors".into(), json!(errors));
                None
            }
        };
        // Totals are numeric(15, 2); VAT at most doubles the net.
        if let Some(lines) = &lines {
            let total: BigDecimal = lines.iter().map(|l| &l.net).sum();
            if !fits_amount(&(total * BigDecimal::from(2))) {
                fields.insert("lines".into(), TOO_LARGE.into());
            }
        }
        match (supplier_id, supplier_number, invoice_date, lines) {
            (Some(supplier_id), Some(supplier_number), Some(invoice_date), Some(lines))
                if fields.is_empty() =>
            {
                Ok(PurchaseInvoiceInput {
                    id,
                    supplier_id,
                    supplier_number,
                    invoice_date,
                    due_date,
                    reverse_charge,
                    notes,
                    payment_reference,
                    lines,
                    currency,
                })
            }
            _ => Err(DocumentInputError(Value::Object(fields))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    /// Left out keeps the stored link, null and empty unlink, an id links.
    #[test]
    fn the_order_line_link_left_out_null_or_given() {
        let line = |json: &str| {
            let mut h: PurchaseLineHelper = serde_json::from_str(json).unwrap();
            h.description = "Bouten".into();
            h.quantity = "1".into();
            h.unit_price = "1".into();
            h.tax_id = Uuid::now_v7().to_string();
            parse_line(&h).unwrap()
        };
        let kept = line("{}");
        assert!(kept.keep_order_link);
        assert_eq!(kept.purchase_order_line_id, None);
        let null = line(r#"{"purchase_order_line_id": null}"#);
        assert!(!null.keep_order_link);
        assert_eq!(null.purchase_order_line_id, None);
        let empty = line(r#"{"purchase_order_line_id": ""}"#);
        assert!(!empty.keep_order_link);
        let id = Uuid::now_v7();
        let given = line(&format!(r#"{{"purchase_order_line_id": "{id}"}}"#));
        assert!(!given.keep_order_link);
        assert_eq!(given.purchase_order_line_id, Some(id));
    }

    pub fn helper() -> PurchaseInvoiceInputHelper {
        PurchaseInvoiceInputHelper {
            supplier_id: Uuid::now_v7().to_string(),
            supplier_number: " F-2027-15 ".to_string(),
            invoice_date: "2027-01-15".to_string(),
            lines: vec![PurchaseLineHelper {
                description: "Brake pads".to_string(),
                quantity: "3".to_string(),
                unit_price: "10,005".to_string(),
                tax_id: Uuid::now_v7().to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_structured_communication_is_kept_and_at_most_35_long() {
        let mut input = helper();
        input.payment_reference = " +++090/9337/55493+++ ".into();
        assert_eq!(
            PurchaseInvoiceInput::try_from(input)
                .unwrap()
                .payment_reference
                .as_deref(),
            Some("+++090/9337/55493+++")
        );
        assert_eq!(
            PurchaseInvoiceInput::try_from(helper())
                .unwrap()
                .payment_reference,
            None
        );
        let mut input = helper();
        input.payment_reference = "x".repeat(36);
        let error = PurchaseInvoiceInput::try_from(input).unwrap_err();
        assert_eq!(error.0["payment_reference"], PAYMENT_REFERENCE_TOO_LONG);
    }

    #[test]
    fn test_parse() {
        let input = PurchaseInvoiceInput::try_from(helper()).unwrap();
        assert_eq!(input.supplier_number, "F-2027-15");
        assert_eq!(input.due_date, None);
        assert_eq!(input.reverse_charge, None);
        let line = &input.lines[0];
        assert_eq!(line.net, BigDecimal::from_str("30.02").unwrap());
        assert_eq!(line.deductible_percent, BigDecimal::from(100));
        assert_eq!(line.expense_account_id, None);
    }

    #[test]
    fn test_errors() {
        let mut h = helper();
        h.supplier_number = " ".to_string();
        h.due_date = "2027-01-01".to_string();
        h.reverse_charge = "yes".to_string();
        h.lines[0].deductible_percent = "100,5".to_string();
        h.lines[0].expense_account_id = "x".to_string();
        let error = PurchaseInvoiceInput::try_from(h).unwrap_err().0;
        assert_eq!(error["supplier_number"], REQUIRED);
        assert_eq!(error["due_date"], SECOND_DATE_BEFORE);
        assert_eq!(error["reverse_charge"], FLAG_INVALID);
        assert_eq!(
            error["line_errors"][0]["deductible_percent"],
            DEDUCTIBLE_TOO_LARGE
        );
        assert!(error["line_errors"][0]["expense_account_id"].is_string());
    }
}
