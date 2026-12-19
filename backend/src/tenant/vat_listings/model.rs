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

use serde::Serialize;
use uuid::Uuid;

/// A customer on the annual client listing. Amounts as text.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ClientListingRow {
    pub customer_id: Uuid,
    pub name: String,
    /// "BE" and 10 digits; as typed when `invalid`.
    pub vat_number: String,
    /// Turnover excluding VAT, net of credit notes.
    pub turnover: String,
    pub vat: String,
    /// A Belgian VAT number that is not valid (check digits): the customer
    /// is not left out but shown, and the XML is refused until it is
    /// corrected.
    pub invalid: bool,
    /// A number whose country is in doubt (no country prefix): shown apart,
    /// not in the XML, the XML not refused. "country_unknown" (no address
    /// country, the number does not look Belgian) or "foreign_address" (the
    /// number looks Belgian, the address is of another country).
    pub warning: Option<String>,
}

/// A customer and code on the intra-Community listing.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct IntraListingRow {
    pub customer_id: Uuid,
    pub name: String,
    /// With the country letters, e.g. "FR12345678901"; empty when the
    /// customer has none (the XML is then refused).
    pub vat_number: String,
    /// L (goods), T (triangular), S (services).
    pub code: String,
    /// Net of credit notes; may be negative.
    pub amount: String,
    /// Why the row cannot be filed (the XML is refused): "vat_missing",
    /// "vat_invalid" or "xi_services" (a Northern Ireland number for
    /// services). None when it can.
    pub problem: Option<String>,
}
