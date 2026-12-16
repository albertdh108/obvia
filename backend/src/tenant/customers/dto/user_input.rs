/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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
use crate::common::types::VatNumber;
use crate::common::types::{Email, UuidVO};
use crate::common::value_object::*;
use crate::tenant::address::dto::user_input::{
    AddressUserInput, AddressUserInputError, AddressUserInputHelper,
};
use crate::tenant::customers::types::customer::*;
use crate::tenant::invoicing_settings::dto::{
    DAYS_INVALID, UUID_INVALID, normalize_bic, normalize_iban,
};
use uuid::Uuid;

/// A yes/no field that is neither "true" nor "false".
pub const FLAG_INVALID: &str = "Hibás igen/nem érték";
/// A contact must be a customer, a supplier or both.
pub const ROLE_REQUIRED: &str = "A partner legyen vevő, szállító vagy mindkettő";
use crate::tenant::sales::lines::parse_language;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::{Display, Formatter};
use tracing::Level;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CustomerUserInputHelper {
    pub id: Option<String>,
    pub name: String,
    pub contact_name: String,
    pub email: String,
    pub phone_number: String,
    #[serde(default)]
    pub vat_number: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub payment_days: String,
    #[serde(default)]
    pub is_customer: String,
    #[serde(default)]
    pub is_supplier: String,
    #[serde(default)]
    pub iban: String,
    #[serde(default)]
    pub bic: String,
    /// Company register number (KvK, OIN); "" for none.
    #[serde(default)]
    pub registration_number: String,
    #[serde(default)]
    pub expense_account_id: String,
    pub status: String,
    pub customer_type: String,
    pub billing_address: Option<AddressUserInputHelper>,
    pub mailing_address: Option<AddressUserInputHelper>,
}

#[derive(Debug, Serialize, Default, PartialEq, utoipa::ToSchema)]
pub struct CustomerUserInputError {
    pub id: Option<String>,
    pub name: Option<String>,
    pub contact_name: Option<String>,
    pub email: Option<String>,
    pub phone_number: Option<String>,
    pub vat_number: Option<String>,
    pub language: Option<String>,
    pub payment_days: Option<String>,
    pub is_customer: Option<String>,
    pub is_supplier: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub registration_number: Option<String>,
    pub expense_account_id: Option<String>,
    pub status: Option<String>,
    pub customer_type: Option<String>,
    pub billing_address: AddressUserInputError,
    pub mailing_address: AddressUserInputError,
}

impl CustomerUserInputError {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
            && self.name.is_none()
            && self.contact_name.is_none()
            && self.email.is_none()
            && self.phone_number.is_none()
            && self.vat_number.is_none()
            && self.language.is_none()
            && self.payment_days.is_none()
            && self.is_customer.is_none()
            && self.is_supplier.is_none()
            && self.iban.is_none()
            && self.bic.is_none()
            && self.registration_number.is_none()
            && self.expense_account_id.is_none()
            && self.status.is_none()
            && self.customer_type.is_none()
            && self.billing_address.is_empty()
            && self.mailing_address.is_empty()
    }
}

impl Display for CustomerUserInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match serde_json::to_string(self) {
            Ok(json) => write!(f, "CreateCustomerError: {}", json),
            Err(e) => write!(f, "CreateCustomerError: {}", e),
        }
    }
}

impl From<CustomerUserInputError> for AppError {
    fn from(value: CustomerUserInputError) -> Self {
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

impl From<ValueObjectError> for CustomerUserInputError {
    fn from(_: ValueObjectError) -> Self {
        CustomerUserInputError::default()
    }
}

impl From<AddressUserInputError> for CustomerUserInputError {
    fn from(_: AddressUserInputError) -> Self {
        CustomerUserInputError::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomerUserInput {
    pub id: ValueObjectOptional<UuidVO>,
    pub name: ValueObjectRequired<CustomerName>,
    pub contact_name: Option<ValueObjectRequired<CustomerContactName>>,
    pub email: ValueObjectOptional<Email>,
    pub phone_number: ValueObjectOptional<CustomerPhoneNumber>,
    pub vat_number: ValueObjectOptional<VatNumber>,
    pub language: Option<String>,
    pub payment_days: Option<i32>,
    pub is_customer: bool,
    pub is_supplier: bool,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub registration_number: Option<String>,
    pub expense_account_id: Option<Uuid>,
    pub status: ValueObjectRequired<CustomerStatus>,
    pub customer_type: ValueObjectRequired<CustomerType>,
    pub billing_address: Option<AddressUserInput>,
    pub mailing_address: Option<AddressUserInput>,
}

impl TryFrom<CustomerUserInputHelper> for CustomerUserInput {
    type Error = CustomerUserInputError;
    fn try_from(value: CustomerUserInputHelper) -> Result<Self, Self::Error> {
        let mut error = CustomerUserInputError::default();

        let id = value
            .id
            .unwrap_or("".to_owned())
            .parse::<ValueObjectOptional<UuidVO>>()
            .inspect_err(|e| {
                error.id = Some(e.to_string());
            });

        let name = value
            .name
            .parse::<ValueObjectRequired<CustomerName>>()
            .inspect_err(|e| {
                error.name = Some(e.to_string());
            });

        let email = value
            .email
            .parse::<ValueObjectOptional<Email>>()
            .inspect_err(|e| {
                error.email = Some(e.to_string());
            });

        let phone_number = value
            .phone_number
            .parse::<ValueObjectOptional<CustomerPhoneNumber>>()
            .inspect_err(|e| {
                error.phone_number = Some(e.to_string());
            });

        let vat_number = value
            .vat_number
            .parse::<ValueObjectOptional<VatNumber>>()
            .inspect_err(|e| {
                error.vat_number = Some(e.to_string());
            });

        let language = parse_language(&value.language)
            .map_err(|e| error.language = Some(e.to_string()))
            .ok()
            .flatten();
        let payment_days = match value.payment_days.trim() {
            "" => None,
            text => match text.parse::<i32>() {
                Ok(days) if (0..=365).contains(&days) => Some(days),
                _ => {
                    error.payment_days = Some(DAYS_INVALID.to_string());
                    None
                }
            },
        };

        let flag = |text: &str, default: bool, field: &mut Option<String>| match text.trim() {
            "" => default,
            "true" => true,
            "false" => false,
            _ => {
                *field = Some(FLAG_INVALID.to_string());
                default
            }
        };
        let is_customer = flag(&value.is_customer, true, &mut error.is_customer);
        let is_supplier = flag(&value.is_supplier, false, &mut error.is_supplier);
        if !is_customer && !is_supplier {
            error.is_customer = Some(ROLE_REQUIRED.to_string());
        }
        let iban = normalize_iban(&value.iban)
            .map_err(|e| error.iban = Some(e.to_string()))
            .ok()
            .flatten();
        let bic = normalize_bic(&value.bic)
            .map_err(|e| error.bic = Some(e.to_string()))
            .ok()
            .flatten();
        let registration_number =
            crate::tenant::owner_profile::dto::user_input::registration_number(
                &value.registration_number,
            )
            .map_err(|e| error.registration_number = Some(e.to_string()))
            .ok()
            .flatten();
        let expense_account_id = match value.expense_account_id.trim() {
            "" => None,
            text => match text.parse::<Uuid>() {
                Ok(id) => Some(id),
                Err(_) => {
                    error.expense_account_id = Some(UUID_INVALID.to_string());
                    None
                }
            },
        };

        let status = value
            .status
            .parse::<ValueObjectRequired<CustomerStatus>>()
            .inspect_err(|e| {
                error.status = Some(e.to_string());
            });

        let customer_type = value
            .customer_type
            .parse::<ValueObjectRequired<CustomerType>>()
            .inspect_err(|e| {
                error.customer_type = Some(e.to_string());
            });

        let contact_name = if let Ok(customer_type) = &customer_type
            && let Ok(customer_type) = customer_type.as_str()
            && customer_type == "legal"
        {
            value
                .contact_name
                .parse::<ValueObjectRequired<CustomerContactName>>()
                .inspect_err(|e| {
                    error.contact_name = Some(e.to_string());
                })
                .map(Some)
        } else {
            Ok(None)
        };

        let billing_address = if let Some(billing_address) = value.billing_address {
            AddressUserInput::try_from(billing_address)
                .inspect_err(|e| {
                    error.billing_address = e.clone();
                })
                .ok()
        } else {
            None
        };

        let mailing_address = if let Some(mailing_address) = value.mailing_address {
            AddressUserInput::try_from(mailing_address)
                .inspect_err(|e| error.mailing_address = e.clone())
                .ok()
        } else {
            None
        };

        if error.is_empty() {
            Ok(CustomerUserInput {
                id: id?,
                name: name?,
                contact_name: contact_name?,
                email: email?,
                phone_number: phone_number?,
                vat_number: vat_number?,
                language,
                payment_days,
                is_customer,
                is_supplier,
                iban,
                bic,
                registration_number,
                expense_account_id,
                status: status?,
                customer_type: customer_type?,
                billing_address,
                mailing_address,
            })
        } else {
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {

    use pretty_assertions::assert_eq;

    use crate::tenant::address::{
        dto::user_input::tests::{
            test_address_user_input_builder, test_address_user_input_helper_builder,
        },
        types::CountryCode,
    };

    use super::*;

    #[test]
    fn valid_customer_user_input_natural() {
        let customer_user_input = CustomerUserInput::try_from(CustomerUserInputHelper {
            id: None,
            name: String::from("Teszt Elek"),
            contact_name: String::from(""),
            email: String::from("teszt.elek@example.com"),
            phone_number: String::from("+36301234567"),
            vat_number: String::new(),
            language: String::new(),
            payment_days: String::new(),
            is_customer: String::new(),
            is_supplier: String::new(),
            iban: String::new(),
            bic: String::new(),
            registration_number: String::new(),
            expense_account_id: String::new(),
            status: String::from("active"),
            customer_type: String::from("natural"),
            billing_address: Some(test_address_user_input_helper_builder().build().unwrap()),
            mailing_address: None,
        });
        let expected_customer_user_input = CustomerUserInput {
            id: "".parse().unwrap(),
            name: "Teszt Elek".parse().unwrap(),
            contact_name: None,
            email: "teszt.elek@example.com".parse().unwrap(),
            phone_number: "+36301234567".parse().unwrap(),
            vat_number: "".parse().unwrap(),
            language: None,
            payment_days: None,
            is_customer: true,
            is_supplier: false,
            iban: None,
            bic: None,
            registration_number: None,
            expense_account_id: None,
            status: "active".parse().unwrap(),
            customer_type: "natural".parse().unwrap(),
            billing_address: Some(test_address_user_input_builder().build().unwrap()),
            mailing_address: None,
        };

        assert!(customer_user_input.is_ok());
        assert_eq!(expected_customer_user_input, customer_user_input.unwrap());
    }

    #[test]
    fn valid_customer_user_input_legal() {
        let customer_user_input = CustomerUserInput::try_from(CustomerUserInputHelper {
            id: None,
            name: String::from("Teszt Kft."),
            contact_name: String::from("Teszt Elek"),
            email: String::from("teszt.elek@example.com"),
            phone_number: String::from("+36301234567"),
            vat_number: String::new(),
            language: String::new(),
            payment_days: String::new(),
            is_customer: String::new(),
            is_supplier: String::new(),
            iban: String::new(),
            bic: String::new(),
            registration_number: String::new(),
            expense_account_id: String::new(),
            status: String::from("active"),
            customer_type: String::from("legal"),
            billing_address: Some(test_address_user_input_helper_builder().build().unwrap()),
            mailing_address: None,
        });
        let expected_customer_user_input = CustomerUserInput {
            id: "".parse().unwrap(),
            name: "Teszt Kft.".parse().unwrap(),
            contact_name: Some("Teszt Elek".parse().unwrap()),
            email: "teszt.elek@example.com".parse().unwrap(),
            phone_number: "+36301234567".parse().unwrap(),
            vat_number: "".parse().unwrap(),
            language: None,
            payment_days: None,
            is_customer: true,
            is_supplier: false,
            iban: None,
            bic: None,
            registration_number: None,
            expense_account_id: None,
            status: "active".parse().unwrap(),
            customer_type: "legal".parse().unwrap(),
            billing_address: Some(test_address_user_input_builder().build().unwrap()),
            mailing_address: None,
        };
        assert!(customer_user_input.is_ok());
        assert_eq!(expected_customer_user_input, customer_user_input.unwrap());
    }
    #[test]
    fn invalid_customer_user_input_natural() {
        let customer_user_input = CustomerUserInput::try_from(CustomerUserInputHelper {
            id: Some(String::from("asd")),
            name: String::from(""),
            contact_name: String::from(""),
            email: String::from("teszt.elekexample.com"),
            phone_number: String::from("+36@301234567"),
            vat_number: String::new(),
            language: String::new(),
            payment_days: String::new(),
            is_customer: String::new(),
            is_supplier: String::new(),
            iban: String::new(),
            bic: String::new(),
            registration_number: String::new(),
            expense_account_id: String::new(),
            status: String::from("activee"),
            customer_type: String::from("natural"),
            billing_address: Some(
                test_address_user_input_helper_builder()
                    .country_code("HUN".to_string())
                    .build()
                    .unwrap(),
            ),
            mailing_address: None,
        });

        let expected_customer_user_input_error = CustomerUserInputError {
            id: Some(UuidVO::PARSE_ERROR.to_string()),
            name: Some(ValueObjectError::REQUIRED.to_string()),
            contact_name: None,
            email: Some(Email::VALIDATION_ERROR.to_string()),
            phone_number: Some(CustomerPhoneNumber::VALIDATION_ERROR.to_string()),
            vat_number: None,
            language: None,
            payment_days: None,
            is_customer: None,
            is_supplier: None,
            iban: None,
            bic: None,
            registration_number: None,
            expense_account_id: None,
            status: Some(CustomerStatus::VALIDATION_ERROR.to_string()),
            customer_type: None,
            billing_address: AddressUserInputError {
                id: None,
                address_type: None,
                country_code: Some(CountryCode::VALIDATION_ERROR.to_string()),
                postal_code: None,
                settlement: None,
                mailbox: None,
                topographic_number: None,
                name_of_public_space: None,
                type_of_public_space: None,
                house_number: None,
                building: None,
                stairway: None,
                floor: None,
                door: None,
            },
            mailing_address: AddressUserInputError {
                id: None,
                address_type: None,
                country_code: None,
                postal_code: None,
                settlement: None,
                mailbox: None,
                topographic_number: None,
                name_of_public_space: None,
                type_of_public_space: None,
                house_number: None,
                building: None,
                stairway: None,
                floor: None,
                door: None,
            },
        };
        assert!(customer_user_input.is_err());
        assert_eq!(
            expected_customer_user_input_error,
            customer_user_input.unwrap_err()
        );
    }

    #[test]
    fn invalid_customer_user_input_legal() {
        let customer_user_input = CustomerUserInput::try_from(CustomerUserInputHelper {
            id: None,
            name: String::from(""),
            contact_name: String::from(""),
            email: String::from("teszt.elekexample.com"),
            phone_number: String::from("+3630a234567"),
            vat_number: String::new(),
            language: String::new(),
            payment_days: String::new(),
            is_customer: String::new(),
            is_supplier: String::new(),
            iban: String::new(),
            bic: String::new(),
            registration_number: String::new(),
            expense_account_id: String::new(),
            status: String::from(""),
            customer_type: String::from("legal"),
            billing_address: Some(
                test_address_user_input_helper_builder()
                    .country_code("HUN".to_string())
                    .build()
                    .unwrap(),
            ),
            mailing_address: None,
        });

        let expected_customer_user_input_error = CustomerUserInputError {
            id: None,
            name: Some(ValueObjectError::REQUIRED.to_string()),
            contact_name: Some(ValueObjectError::REQUIRED.to_string()),
            email: Some(Email::VALIDATION_ERROR.to_string()),
            phone_number: Some(CustomerPhoneNumber::VALIDATION_ERROR.to_string()),
            vat_number: None,
            language: None,
            payment_days: None,
            is_customer: None,
            is_supplier: None,
            iban: None,
            bic: None,
            registration_number: None,
            expense_account_id: None,
            status: Some(ValueObjectError::REQUIRED.to_string()),
            customer_type: None,
            billing_address: AddressUserInputError {
                id: None,
                address_type: None,
                country_code: Some(CountryCode::VALIDATION_ERROR.to_string()),
                postal_code: None,
                settlement: None,
                mailbox: None,
                topographic_number: None,
                name_of_public_space: None,
                type_of_public_space: None,
                house_number: None,
                building: None,
                stairway: None,
                floor: None,
                door: None,
            },
            mailing_address: AddressUserInputError {
                id: None,
                address_type: None,
                country_code: None,
                postal_code: None,
                settlement: None,
                mailbox: None,
                topographic_number: None,
                name_of_public_space: None,
                type_of_public_space: None,
                house_number: None,
                building: None,
                stairway: None,
                floor: None,
                door: None,
            },
        };

        assert!(customer_user_input.is_err());
        assert_eq!(
            expected_customer_user_input_error,
            customer_user_input.unwrap_err()
        );
    }
}
