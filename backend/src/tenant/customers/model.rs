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

use chrono::{DateTime, Utc};
use derive_builder::Builder;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::tenant::address::model::AddressResolved;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct Customer {
    pub id: Uuid,
    pub name: String,
    pub contact_name: Option<String>,
    pub email: Option<String>,
    pub phone_number: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub vat_number: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub language: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub payment_days: Option<i32>,
    #[builder(default = "true")]
    #[sqlx(default)]
    pub is_customer: bool,
    #[builder(default)]
    #[sqlx(default)]
    pub is_supplier: bool,
    #[builder(default)]
    #[sqlx(default)]
    pub iban: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub bic: Option<String>,
    /// The number in the company register of the customer's country (the
    /// Dutch KvK-nummer, or the OIN of a public body); Peppol reads it.
    #[builder(default)]
    #[sqlx(default)]
    pub registration_number: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub expense_account_id: Option<Uuid>,
    /// Peppol identifier found by the last check (`scheme:value`).
    #[builder(default)]
    #[sqlx(default)]
    pub peppol_id: Option<String>,
    /// Whether the last check found the customer on Peppol.
    #[builder(default)]
    #[sqlx(default)]
    pub on_peppol: Option<bool>,
    #[builder(default)]
    #[sqlx(default)]
    pub peppol_checked_at: Option<DateTime<Utc>>,
    pub status: String,
    pub customer_type: String,
    pub created_by_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub billing_address: Option<Uuid>,
    pub mailing_address: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
pub struct CustomerResolved {
    pub id: Uuid,
    pub name: String,
    pub contact_name: Option<String>,
    pub email: Option<String>,
    pub phone_number: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub vat_number: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub language: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub payment_days: Option<i32>,
    #[builder(default = "true")]
    #[sqlx(default)]
    pub is_customer: bool,
    #[builder(default)]
    #[sqlx(default)]
    pub is_supplier: bool,
    #[builder(default)]
    #[sqlx(default)]
    pub iban: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub bic: Option<String>,
    /// The number in the company register of the customer's country (the
    /// Dutch KvK-nummer, or the OIN of a public body); Peppol reads it.
    #[builder(default)]
    #[sqlx(default)]
    pub registration_number: Option<String>,
    #[builder(default)]
    #[sqlx(default)]
    pub expense_account_id: Option<Uuid>,
    /// Peppol identifier found by the last check (`scheme:value`).
    #[builder(default)]
    #[sqlx(default)]
    pub peppol_id: Option<String>,
    /// Whether the last check found the customer on Peppol.
    #[builder(default)]
    #[sqlx(default)]
    pub on_peppol: Option<bool>,
    #[builder(default)]
    #[sqlx(default)]
    pub peppol_checked_at: Option<DateTime<Utc>>,
    pub status: String,
    pub customer_type: String,
    pub created_by_id: Uuid,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub billing_address: Option<Uuid>,
    pub mailing_address: Option<Uuid>,
}

// TODO: there is a more idiomatic way to implement this. See: owner_profile::module
impl CustomerResolved {
    pub fn into_full(
        self,
        billing_address: Option<AddressResolved>,
        mailing_address: Option<AddressResolved>,
    ) -> CustomerFull {
        CustomerFull {
            id: self.id,
            name: self.name,
            contact_name: self.contact_name,
            email: self.email,
            phone_number: self.phone_number,
            vat_number: self.vat_number,
            language: self.language,
            payment_days: self.payment_days,
            is_customer: self.is_customer,
            is_supplier: self.is_supplier,
            iban: self.iban,
            bic: self.bic,
            registration_number: self.registration_number,
            expense_account_id: self.expense_account_id,
            peppol_id: self.peppol_id,
            on_peppol: self.on_peppol,
            peppol_checked_at: self.peppol_checked_at,
            status: self.status,
            customer_type: self.customer_type,
            created_by_id: self.created_by_id,
            created_by: self.created_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
            deleted_at: self.deleted_at,
            billing_address,
            mailing_address,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Builder, utoipa::ToSchema)]
pub struct CustomerFull {
    pub id: Uuid,
    pub name: String,
    pub contact_name: Option<String>,
    pub email: Option<String>,
    pub phone_number: Option<String>,
    #[builder(default)]
    pub vat_number: Option<String>,
    #[builder(default)]
    pub language: Option<String>,
    #[builder(default)]
    pub payment_days: Option<i32>,
    #[builder(default = "true")]
    pub is_customer: bool,
    #[builder(default)]
    pub is_supplier: bool,
    #[builder(default)]
    pub iban: Option<String>,
    #[builder(default)]
    pub bic: Option<String>,
    #[builder(default)]
    pub registration_number: Option<String>,
    #[builder(default)]
    pub expense_account_id: Option<Uuid>,
    #[builder(default)]
    pub peppol_id: Option<String>,
    #[builder(default)]
    pub on_peppol: Option<bool>,
    #[builder(default)]
    pub peppol_checked_at: Option<DateTime<Utc>>,
    pub status: String,
    pub customer_type: String,
    pub created_by_id: Uuid,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub billing_address: Option<AddressResolved>,
    pub mailing_address: Option<AddressResolved>,
}

#[cfg(test)]
pub mod tests {
    use crate::common::TEST_TIME;

    use super::*;

    pub fn test_customer_builder() -> CustomerBuilder {
        let mut builder = CustomerBuilder::default();
        builder
            .id(Uuid::now_v7())
            .name("Test Customer".to_string())
            .contact_name(None)
            .email(Some("test.customer@example.com".to_string()))
            .phone_number(Some("+36301234567".to_string()))
            .status("active".to_string())
            .customer_type("natural".to_string())
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .billing_address(None)
            .mailing_address(None);

        builder
    }

    pub fn test_customer_resolved_builder() -> CustomerResolvedBuilder {
        let mut builder = CustomerResolvedBuilder::default();
        builder
            .id(Uuid::now_v7())
            .name("Test Customer".to_string())
            .contact_name(None)
            .email(Some("test.customer@example.com".to_string()))
            .phone_number(Some("+36301234567".to_string()))
            .status("active".to_string())
            .customer_type("natural".to_string())
            .created_by_id(Uuid::now_v7())
            .created_by("Test User".to_string())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .billing_address(None)
            .mailing_address(None);

        builder
    }

    pub fn test_customer_full_builder() -> CustomerFullBuilder {
        let mut builder = CustomerFullBuilder::default();
        builder
            .id(Uuid::now_v7())
            .name("Test Customer".to_string())
            .contact_name(None)
            .email(Some("test.customer@example.com".to_string()))
            .phone_number(Some("+36301234567".to_string()))
            .status("active".to_string())
            .customer_type("natural".to_string())
            .created_by_id(Uuid::now_v7())
            .created_by("Test User".to_string())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .billing_address(None)
            .mailing_address(None);
        builder
    }
}
