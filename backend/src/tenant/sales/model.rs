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

//! Lines and totals of quotes and invoices as stored and as shown.

use crate::common::types::amount::serialize_money;
use crate::tenant::sales::calc::{Totals, VatInput, incl_vat, totals};
use bigdecimal::BigDecimal;
use serde::{Serialize, Serializer};
use sqlx::FromRow;
use uuid::Uuid;

/// A decimal as a plain string ("2.5"); trailing zeros removed.
pub fn serialize_decimal<S: Serializer>(
    value: &BigDecimal,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.normalized().to_plain_string())
}

pub fn serialize_optional_decimal<S: Serializer>(
    value: &Option<BigDecimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serialize_decimal(value, serializer),
        None => serializer.serialize_none(),
    }
}

/// A stored line of a quote or invoice, with a copy of its tax.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct SalesLineRow {
    pub id: Uuid,
    pub line_no: i32,
    pub product_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub description: String,
    pub quantity: BigDecimal,
    pub unit_price: BigDecimal,
    pub discount_type: String,
    pub discount_value: BigDecimal,
    pub tax_id: Uuid,
    pub net: BigDecimal,
    pub vat_rate: Option<BigDecimal>,
    pub tax_label: String,
    pub legal_text: String,
}

/// A line as the API returns it. `unit_price_incl` and `net_incl` include
/// VAT and are meant for private customers; they are display values only.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SalesLineView {
    pub id: Uuid,
    pub line_no: i32,
    pub product_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub description: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub quantity: BigDecimal,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub unit_price: BigDecimal,
    pub discount_type: String,
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub discount_value: BigDecimal,
    pub tax_id: Uuid,
    pub tax_label: String,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub vat_rate: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub net: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub unit_price_incl: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub net_incl: BigDecimal,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct VatBreakdownView {
    pub tax_id: Uuid,
    pub description: String,
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub rate: Option<BigDecimal>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub base: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub vat: BigDecimal,
    pub legal_text: String,
}

/// Lines, totals and VAT breakdown of a document.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SalesContent {
    pub lines: Vec<SalesLineView>,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_net: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total_vat: BigDecimal,
    #[serde(serialize_with = "serialize_money")]
    #[schema(value_type = String)]
    pub total: BigDecimal,
    pub vat_breakdown: Vec<VatBreakdownView>,
}

pub fn document_totals(rows: &[SalesLineRow]) -> Totals {
    totals(
        &rows
            .iter()
            .map(|row| VatInput {
                tax_id: row.tax_id,
                rate: row.vat_rate.clone(),
                net: row.net.clone(),
            })
            .collect::<Vec<_>>(),
    )
}

/// The content of a document from its stored lines.
pub fn content(rows: &[SalesLineRow]) -> SalesContent {
    let totals = document_totals(rows);
    let label = |tax_id: Uuid| rows.iter().find(|r| r.tax_id == tax_id);
    SalesContent {
        lines: rows
            .iter()
            .map(|row| SalesLineView {
                id: row.id,
                line_no: row.line_no,
                product_id: row.product_id,
                service_id: row.service_id,
                description: row.description.clone(),
                quantity: row.quantity.clone(),
                unit_price: row.unit_price.clone(),
                discount_type: row.discount_type.clone(),
                discount_value: row.discount_value.clone(),
                tax_id: row.tax_id,
                tax_label: row.tax_label.clone(),
                vat_rate: row.vat_rate.clone(),
                net: row.net.clone(),
                unit_price_incl: incl_vat(&row.unit_price, row.vat_rate.as_ref()),
                net_incl: incl_vat(&row.net, row.vat_rate.as_ref()),
            })
            .collect(),
        total_net: totals.total_net,
        total_vat: totals.total_vat,
        total: totals.total,
        vat_breakdown: totals
            .breakdown
            .into_iter()
            .map(|vat| {
                let row = label(vat.tax_id);
                VatBreakdownView {
                    tax_id: vat.tax_id,
                    description: row.map(|r| r.tax_label.clone()).unwrap_or_default(),
                    rate: vat.rate,
                    base: vat.base,
                    vat: vat.vat,
                    legal_text: row.map(|r| r.legal_text.clone()).unwrap_or_default(),
                }
            })
            .collect(),
    }
}
