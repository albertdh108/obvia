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
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

/// A customs declaration as the API returns it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct ImportDeclarationView {
    pub id: Uuid,
    /// The number of the customs document (MRN or the number of the
    /// import document).
    pub document_number: String,
    pub declaration_date: NaiveDate,
    /// The supplier of the goods (outside the EU), for reference.
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    /// Who paid the VAT to customs (forwarder, customs agent); required
    /// when the VAT is not deferred: the declaration is owed to it.
    pub paid_to_id: Option<Uuid>,
    pub paid_to_name: Option<String>,
    /// The import VAT is reverse-charged on the VAT return (licence
    /// ET 14.000) instead of paid to customs.
    pub deferred: bool,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub customs_value: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub duties: BigDecimal,
    /// Transport, insurance and other costs up to the first place of
    /// destination in the country (art. 36 WBTW).
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub other_costs: BigDecimal,
    /// The taxable amount of the import, as on the declaration.
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub vat_base: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub vat_amount: BigDecimal,
    pub notes: String,
    /// draft or final.
    pub status: String,
    pub journal_entry_id: Option<Uuid>,
    pub journal_entry_display_number: Option<String>,
    /// The date of the entry: the declaration date, or the first open day
    /// when that date is in a closed VAT period.
    pub booking_date: Option<NaiveDate>,
    /// The linked purchase invoices: `[{id, display_number, supplier_name,
    /// invoice_date, total_net}]`.
    #[schema(value_type = Vec<Object>)]
    pub purchase_invoices: Value,
    pub finalized_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
