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

use crate::common::types::amount::Amount;
use crate::common::value_object::ValueObjectData;
use crate::tenant::bank_statements::repository::{AllocationRequest, AllocationTarget};
use crate::tenant::invoicing_settings::dto::UUID_INVALID;
use crate::tenant::sales::lines::REQUIRED;
use bigdecimal::{BigDecimal, Zero};
use serde::Deserialize;
use serde_json::{Map, Value};
use uuid::Uuid;

pub const TARGET_INVALID: &str = "Hibás egyeztetési cél";
pub const DIRECTION_INVALID: &str = "Hibás irány (in vagy out)";
pub const AMOUNT_ZERO: &str = "Az összegnek nagyobbnak kell lennie nullánál";
pub const INDEX_INVALID: &str = "Hibás javaslat";

/// `{ line_id, target, target_id, amount, customer_id }`. `target` is
/// invoice, purchase_invoice, opening_item or account; `amount` is without sign (the sign
/// comes from the line); `customer_id` only for an account (optional).
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct AllocateInput {
    #[serde(default)]
    pub line_id: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub amount: String,
    #[serde(default)]
    pub customer_id: String,
}

/// `{ allocation_id }`.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct UnallocateInput {
    #[serde(default)]
    pub allocation_id: String,
}

/// `{ line_id, index, target, target_id, amount }`: accept suggestion
/// `index` of the line. The other fields are those of the suggestion as the
/// client saw it; when the suggestion changed since, the server refuses.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct AcceptSuggestionInput {
    #[serde(default)]
    pub line_id: String,
    #[serde(default)]
    pub index: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub amount: String,
}

/// A suggestion the client accepts, as it saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestionChoice {
    pub line_id: Uuid,
    pub index: usize,
    pub target: String,
    pub target_id: Uuid,
    pub amount: BigDecimal,
}

/// `?direction=in|out&customer_id=&q=`.
#[derive(Clone, Debug, Deserialize, utoipa::IntoParams)]
pub struct OpenDocumentsQuery {
    /// in: money in (customer invoices, purchase credit notes); out: money
    /// out (purchase invoices, customer credit notes); open items of the
    /// opening balance by their direction.
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub customer_id: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
}

/// The form of `/import` (multipart/form-data).
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
pub struct ImportForm {
    /// The CODA file.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

fn uuid_field(errors: &mut Map<String, Value>, name: &str, text: &str) -> Option<Uuid> {
    match text.trim() {
        "" => {
            errors.insert(name.into(), REQUIRED.into());
            None
        }
        text => match text.parse::<Uuid>() {
            Ok(id) => Some(id),
            Err(_) => {
                errors.insert(name.into(), UUID_INVALID.into());
                None
            }
        },
    }
}

fn optional_uuid(errors: &mut Map<String, Value>, name: &str, text: &str) -> Option<Uuid> {
    if text.trim().is_empty() {
        None
    } else {
        uuid_field(errors, name, text)
    }
}

/// A positive amount with at most two decimals.
pub fn positive_amount(
    errors: &mut Map<String, Value>,
    name: &str,
    text: &str,
) -> Option<BigDecimal> {
    match Amount::new(text) {
        Ok(None) => {
            errors.insert(name.into(), REQUIRED.into());
            None
        }
        Ok(Some(amount)) => match amount.validate() {
            Err(e) => {
                errors.insert(name.into(), e.to_string().into());
                None
            }
            Ok(()) if amount.get_data().is_zero() => {
                errors.insert(name.into(), AMOUNT_ZERO.into());
                None
            }
            Ok(()) => Some(amount.get_data().clone()),
        },
        Err(e) => {
            errors.insert(name.into(), e.to_string().into());
            None
        }
    }
}

impl AllocateInput {
    /// The request, or the field errors.
    pub fn parse(&self) -> Result<AllocationRequest, Value> {
        let mut errors = Map::new();
        let line_id = uuid_field(&mut errors, "line_id", &self.line_id);
        let target_id = uuid_field(&mut errors, "target_id", &self.target_id);
        let customer_id = optional_uuid(&mut errors, "customer_id", &self.customer_id);
        let amount = positive_amount(&mut errors, "amount", &self.amount);
        let target = match (self.target.trim(), target_id) {
            (_, None) => None,
            ("invoice", Some(id)) => Some(AllocationTarget::Invoice(id)),
            ("purchase_invoice", Some(id)) => Some(AllocationTarget::PurchaseInvoice(id)),
            ("opening_item", Some(id)) => Some(AllocationTarget::OpeningItem(id)),
            ("account", Some(id)) => Some(AllocationTarget::Account {
                account_id: id,
                customer_id,
            }),
            ("", Some(_)) => {
                errors.insert("target".into(), REQUIRED.into());
                None
            }
            (_, Some(_)) => {
                errors.insert("target".into(), TARGET_INVALID.into());
                None
            }
        };
        match (line_id, target, amount) {
            (Some(line_id), Some(target), Some(amount)) if errors.is_empty() => {
                Ok(AllocationRequest {
                    line_id,
                    target,
                    amount,
                })
            }
            _ => Err(Value::Object(errors)),
        }
    }
}

impl UnallocateInput {
    pub fn parse(&self) -> Result<Uuid, Value> {
        let mut errors = Map::new();
        uuid_field(&mut errors, "allocation_id", &self.allocation_id).ok_or(Value::Object(errors))
    }
}

impl AcceptSuggestionInput {
    pub fn parse(&self) -> Result<SuggestionChoice, Value> {
        let mut errors = Map::new();
        let line_id = uuid_field(&mut errors, "line_id", &self.line_id);
        let index = match self.index.trim().parse::<usize>() {
            Ok(index) => Some(index),
            Err(_) => {
                errors.insert("index".into(), INDEX_INVALID.into());
                None
            }
        };
        let target = match self.target.trim() {
            "" => {
                errors.insert("target".into(), REQUIRED.into());
                None
            }
            t @ ("invoice" | "purchase_invoice" | "opening_item" | "account" | "batch_payment"
            | "supplier_payment") => Some(t.to_string()),
            _ => {
                errors.insert("target".into(), TARGET_INVALID.into());
                None
            }
        };
        let target_id = uuid_field(&mut errors, "target_id", &self.target_id);
        let amount = positive_amount(&mut errors, "amount", &self.amount);
        match (line_id, index, target, target_id, amount) {
            (Some(line_id), Some(index), Some(target), Some(target_id), Some(amount)) => {
                Ok(SuggestionChoice {
                    line_id,
                    index,
                    target,
                    target_id,
                    amount,
                })
            }
            _ => Err(Value::Object(errors)),
        }
    }
}

impl OpenDocumentsQuery {
    /// (incoming, customer, search).
    pub fn parse(&self) -> Result<(bool, Option<Uuid>, Option<String>), Value> {
        let mut errors = Map::new();
        let incoming = match self.direction.trim() {
            "in" => Some(true),
            "out" => Some(false),
            _ => {
                errors.insert("direction".into(), DIRECTION_INVALID.into());
                None
            }
        };
        let customer_id = optional_uuid(
            &mut errors,
            "customer_id",
            self.customer_id.as_deref().unwrap_or_default(),
        );
        let search = self
            .q
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| q.chars().take(100).collect());
        match incoming {
            Some(incoming) if errors.is_empty() => Ok((incoming, customer_id, search)),
            _ => Err(Value::Object(errors)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::str::FromStr;

    fn input(target: &str, amount: &str) -> AllocateInput {
        AllocateInput {
            line_id: Uuid::nil().to_string(),
            target: target.into(),
            target_id: Uuid::max().to_string(),
            amount: amount.into(),
            customer_id: String::new(),
        }
    }

    #[test]
    fn parses_an_allocation() {
        let request = input("invoice", "12,50").parse().unwrap();
        assert_eq!(request.target, AllocationTarget::Invoice(Uuid::max()));
        assert_eq!(request.amount, BigDecimal::from_str("12.50").unwrap());
        let request = input("account", "1").parse().unwrap();
        assert_eq!(
            request.target,
            AllocationTarget::Account {
                account_id: Uuid::max(),
                customer_id: None
            }
        );
    }

    #[test]
    fn refuses_bad_allocations() {
        assert_eq!(
            input("bank", "1").parse().unwrap_err(),
            json!({"target": TARGET_INVALID})
        );
        assert_eq!(
            input("invoice", "0").parse().unwrap_err(),
            json!({"amount": AMOUNT_ZERO})
        );
        assert_eq!(
            input("invoice", "-3").parse().unwrap_err(),
            json!({"amount": Amount::NEGATIVE_ERROR})
        );
        assert_eq!(
            input("invoice", "").parse().unwrap_err(),
            json!({"amount": REQUIRED})
        );
        let mut bad = input("invoice", "1");
        bad.line_id = "x".into();
        assert_eq!(bad.parse().unwrap_err(), json!({"line_id": UUID_INVALID}));
    }

    #[test]
    fn parses_suggestion_and_query() {
        let mut accept = AcceptSuggestionInput {
            line_id: Uuid::nil().to_string(),
            index: "2".into(),
            target: "invoice".into(),
            target_id: Uuid::max().to_string(),
            amount: "121.00".into(),
        };
        assert_eq!(
            accept.parse().unwrap(),
            SuggestionChoice {
                line_id: Uuid::nil(),
                index: 2,
                target: "invoice".into(),
                target_id: Uuid::max(),
                amount: BigDecimal::from_str("121.00").unwrap(),
            }
        );
        accept.target = "bank".into();
        accept.amount = String::new();
        assert_eq!(
            accept.parse().unwrap_err(),
            json!({"target": TARGET_INVALID, "amount": REQUIRED})
        );
        let query = OpenDocumentsQuery {
            direction: "out".into(),
            customer_id: Some(String::new()),
            q: Some("  ".into()),
        };
        assert_eq!(query.parse().unwrap(), (false, None, None));
        let query = OpenDocumentsQuery {
            direction: "sideways".into(),
            customer_id: None,
            q: None,
        };
        assert_eq!(
            query.parse().unwrap_err(),
            json!({"direction": DIRECTION_INVALID})
        );
    }
}
