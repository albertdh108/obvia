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

use crate::tenant::sales::document::{
    DocumentInput, DocumentInputError, RawHeader, parse_document,
};
use crate::tenant::sales::lines::SalesLineHelper;
use serde::Deserialize;

/// `{ id, updated_at, send_peppol }`: make final; `send_peppol` "true"
/// also sends it over Peppol (a problem is then kept on the document).
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct FinalizeInput {
    pub id: uuid::Uuid,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub send_peppol: String,
}

/// An invoice or credit note as the client sends it. Empty `due_date`: the
/// invoice date plus the customer's payment term (else the settings');
/// empty `language`: the customer's.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct InvoiceInputHelper {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub customer_id: String,
    #[serde(default)]
    pub invoice_date: String,
    #[serde(default)]
    pub due_date: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub lines: Vec<SalesLineHelper>,
    /// ISO 4217 code of the document currency; empty: unchanged (a new
    /// document: the company currency). Added in 0.38 (docs/currency.md).
    #[serde(default)]
    pub currency_code: String,
    /// A rate agreed with the customer (units of the document currency for
    /// one unit of the company currency); empty: the rate of the table.
    #[serde(default)]
    pub currency_rate: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InvoiceInput(pub DocumentInput);

impl TryFrom<InvoiceInputHelper> for InvoiceInput {
    type Error = DocumentInputError;

    fn try_from(value: InvoiceInputHelper) -> Result<Self, Self::Error> {
        parse_document(RawHeader {
            id: &value.id,
            customer_id: &value.customer_id,
            date: ("invoice_date", &value.invoice_date),
            second_date: ("due_date", &value.due_date),
            language: &value.language,
            notes: &value.notes,
            lines: &value.lines,
            currency_code: &value.currency_code,
            currency_rate: &value.currency_rate,
        })
        .map(InvoiceInput)
    }
}
