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

use crate::common::types::amount::serialize_money;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

/// The 281.50 data of a supplier, for its edit form. Holds the full national
/// register number: never logged, never in lists.
#[derive(Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Beneficiary {
    pub customer_id: Uuid,
    pub is_supplier: bool,
    pub is_beneficiary: bool,
    /// natural | legal
    pub customer_type: String,
    pub first_name: String,
    pub last_name: String,
    pub national_number: Option<String>,
    /// Only the check digits, for showing.
    pub national_number_masked: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub birth_place: String,
    pub profession: String,
    pub updated_at: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for Beneficiary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Beneficiary")
            .field("customer_id", &self.customer_id)
            .field("is_beneficiary", &self.is_beneficiary)
            .field("national_number", &self.national_number_masked)
            .finish_non_exhaustive()
    }
}

/// What a beneficiary row gets in the database.
#[derive(Clone, PartialEq, Default)]
pub struct BeneficiaryData {
    pub first_name: String,
    pub last_name: String,
    pub national_number: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub birth_place: String,
    pub profession: String,
}

impl std::fmt::Debug for BeneficiaryData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BeneficiaryData")
            .field("has_national_number", &self.national_number.is_some())
            .finish_non_exhaustive()
    }
}

/// The company that paid.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ReportDebtor {
    pub name: String,
    pub enterprise_number: Option<String>,
    pub address: String,
    pub problems: Vec<String>,
}

/// The person Belcotax contacts about the file: the user, by default.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ReportContact {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
}

/// A supplier with the 281.50 flag and what it got in the year.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ReportRow {
    pub customer_id: Uuid,
    pub name: String,
    /// person | organisation
    pub kind: String,
    /// Masked national register number, enterprise number or VAT number.
    pub identification: String,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub box_2060: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub box_2061: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub box_2062: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub box_2063: BigDecimal,
    /// 2064: the sum of the boxes.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    /// Paid on invoices with VAT of an EU VAT number: not on the fiche.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub excluded: BigDecimal,
    /// fiche | below_threshold | excluded (only invoices with VAT of an EU
    /// VAT number)
    pub status: String,
    /// Sequence number on the file (2010), for rows with a fiche.
    pub sequence: Option<usize>,
    /// Block the file.
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

/// The fiches 281.50 of a calendar year.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Report {
    pub year: i32,
    pub debtor: ReportDebtor,
    pub contact: ReportContact,
    pub rows: Vec<ReportRow>,
    /// Problems of the whole file (year, debtor).
    pub problems: Vec<String>,
    pub fiche_count: usize,
    pub can_download: bool,
}

/// A JSON Lines file to download.
#[derive(Clone, Debug, PartialEq)]
pub struct JsonlFile {
    pub file_name: String,
    pub content: String,
}
