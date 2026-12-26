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

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

/// `GET /api/peppol/status`.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PeppolStatus {
    /// The company switched Peppol on (invoicing settings).
    pub enabled: bool,
    /// `recommand`, or `local` when the installation has no provider.
    pub provider: String,
    /// Test environment of the provider: nothing goes over the real network.
    pub playground: bool,
    /// The company is registered with this provider.
    pub company_registered: bool,
    /// `scheme:value`, from the own VAT number and country.
    pub own_peppol_id: Option<String>,
    /// Where the owner proves the company's identity at the provider.
    pub verification_url: Option<String>,
}

/// The Peppol part of the invoicing settings.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct PeppolSettings {
    pub enabled: bool,
    pub provider: Option<String>,
    pub company_ref: Option<String>,
    pub verification_url: Option<String>,
    pub default_expense_account_id: Option<Uuid>,
}

impl PeppolSettings {
    /// The company ref, when it belongs to `provider`.
    pub fn company_ref_for(&self, provider: &str) -> Option<&str> {
        match (&self.provider, &self.company_ref) {
            (Some(p), Some(r)) if p == provider && !r.is_empty() => Some(r),
            _ => None,
        }
    }
}

/// The own company, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnerFacts {
    /// Like the seller copy of an invoice (name, vat_number, email,
    /// address_parts).
    pub copy: Value,
}

/// A customer as Peppol needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct PeppolCustomer {
    pub id: Uuid,
    pub name: String,
    pub customer_type: String,
    pub vat_number: Option<String>,
    /// `address_parts` of the billing address (Null when none).
    pub address_parts: Value,
}

/// `POST /api/peppol/verify_customer`, and the Peppol fields of a customer.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct CustomerPeppolCheck {
    pub on_peppol: Option<bool>,
    pub peppol_id: Option<String>,
    pub peppol_checked_at: Option<DateTime<Utc>>,
}

/// A row of `peppol_documents`.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct PeppolDocument {
    pub id: Uuid,
    pub direction: String,
    pub document_type: String,
    pub invoice_id: Option<Uuid>,
    pub purchase_invoice_id: Option<Uuid>,
    pub provider: String,
    pub provider_document_id: Option<String>,
    pub counterparty_id: Option<String>,
    pub status: String,
    pub errors: Value,
    pub import_error: Option<String>,
    pub xml: String,
    pub created_at: DateTime<Utc>,
}

/// `GET /api/peppol/inbox`: a received document that is not a draft yet.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct InboxEntry {
    pub id: Uuid,
    pub received_at: DateTime<Utc>,
    /// The sender, `scheme:value`.
    pub counterparty_id: Option<String>,
    pub supplier_name: Option<String>,
    /// The supplier's number of the document.
    pub document_number: Option<String>,
    /// Why it could not be taken over (in the user's language).
    pub reason: Option<String>,
}

/// The supplier of a received document.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ImportSupplier {
    pub name: String,
    pub peppol_id: Option<String>,
    /// Compact VAT numbers that identify it (see `sender_vat_numbers`).
    pub vat_numbers: Vec<String>,
    pub vat_number: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub street: Option<String>,
    pub additional: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
}

/// A file to attach to the draft.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportFile {
    pub file_name: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

/// Everything to make the draft purchase invoice of a received document.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportDraft {
    pub supplier: ImportSupplier,
    /// invoice or credit_note.
    pub kind: String,
    pub supplier_number: String,
    /// Credit notes: the supplier's number of the credited invoice.
    pub credited_number: Option<String>,
    pub invoice_date: chrono::NaiveDate,
    pub due_date: chrono::NaiveDate,
    pub reverse_charge: bool,
    pub notes: String,
    /// The PaymentID of the document: the communication of its payments.
    pub payment_reference: Option<String>,
    pub lines: Vec<crate::tenant::peppol::build::ImportLine>,
    pub files: Vec<ImportFile>,
    /// DocumentCurrencyCode (BT-5): the currency of the draft.
    pub currency_code: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportOutcome {
    /// The id of the new draft purchase invoice.
    Imported(Uuid),
    /// Imported before (another run was first).
    AlreadyImported,
    /// Why not, as a Hungarian catalog text (kept on the document).
    Problem(String),
}
