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

//! Connection to a Peppol access point provider. Obvia does not run its own
//! access point; it hands UBL documents to a provider over its API
//! (docs/peppol.md). Without a `[peppol]` section in the configuration a
//! local stand-in ([`mock::MockProvider`]) is used, which sends nothing.

pub mod mock;
pub mod recommand;

use crate::common::config::{AppConfig, PeppolConfig};
use async_trait::async_trait;
use std::sync::{Arc, LazyLock, Mutex};
use thiserror::Error;

/// Peppol BIS Billing 3.0 invoice document type.
pub const DOCTYPE_INVOICE: &str = "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2::Invoice##urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0::2.1";
/// Peppol BIS Billing 3.0 credit note document type.
pub const DOCTYPE_CREDIT_NOTE: &str = "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2::CreditNote##urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0::2.1";
/// Peppol BIS Billing 3.0 process.
pub const PROCESS_BILLING: &str = "urn:fdc:peppol.eu:2017:poacc:billing:01:1.0";

/// One finding of the provider or of a validation: a rule code when there
/// is one, and the text.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PeppolFinding {
    /// Rule or error code, e.g. `BR-CO-15` (`rule` in JSON).
    #[serde(rename = "rule")]
    pub code: Option<String>,
    pub message: String,
}

/// Where a sent document is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryState {
    /// Handed over; the receiving access point has not confirmed yet.
    Pending,
    Delivered,
    Failed,
}

/// The own company as it is registered with the provider.
#[derive(Clone, Debug, PartialEq)]
pub struct CompanyRegistration {
    pub name: String,
    /// Street and number.
    pub address: String,
    pub postal_code: String,
    pub city: String,
    /// ISO 3166-1 alpha-2.
    pub country: String,
    /// e.g. `0208`.
    pub enterprise_number_scheme: Option<String>,
    pub enterprise_number: Option<String>,
    pub vat_number: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegisteredCompany {
    /// The provider's id of the company.
    pub id: String,
    /// Where a representative proves the company's identity; none when the
    /// company is verified already.
    pub verification_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticipantCheck {
    pub on_peppol: bool,
    /// The name in the Peppol directory, when known.
    pub company_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SendResult {
    pub provider_document_id: String,
    pub state: DeliveryState,
    pub findings: Vec<PeppolFinding>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocumentState {
    pub state: DeliveryState,
    pub findings: Vec<PeppolFinding>,
}

/// A document waiting in the provider's inbox.
#[derive(Clone, Debug, PartialEq)]
pub struct InboxItem {
    pub id: String,
    pub sender_id: String,
    /// The provider's kind of document (`invoice`, `creditNote`, ...);
    /// None when the provider does not say.
    pub kind: Option<String>,
}

/// A received document with its XML.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedDocument {
    pub id: String,
    pub sender_id: String,
    /// Empty when the document has no XML body.
    pub xml: String,
    /// As in [`InboxItem`].
    pub kind: Option<String>,
    /// Findings of the provider's validation (EN 16931 / Peppol BIS).
    pub findings: Vec<PeppolFinding>,
}

#[derive(Clone, Debug, Error, PartialEq)]
pub enum PeppolError {
    /// The provider could not be reached or answered something unreadable.
    #[error("Peppol provider unavailable: {0}")]
    Unavailable(String),
    /// The provider refused the request, with its reasons.
    #[error("Peppol provider refused the request")]
    Refused(Vec<PeppolFinding>),
}

pub type PeppolResult<T> = Result<T, PeppolError>;

#[async_trait]
pub trait PeppolProvider: Send + Sync {
    /// Short name stored with the documents, e.g. `recommand`.
    fn name(&self) -> &'static str;
    /// True when nothing goes over the real network.
    fn playground(&self) -> bool;
    async fn register_company(
        &self,
        company: &CompanyRegistration,
    ) -> PeppolResult<RegisteredCompany>;
    /// A fresh verification link for a registered company.
    async fn verification_url(&self, company_ref: &str) -> PeppolResult<Option<String>>;
    /// Whether `participant` (`scheme:value`) can receive on Peppol.
    async fn verify_participant(&self, participant: &str) -> PeppolResult<ParticipantCheck>;
    /// Sends a complete UBL document. `idempotency_key` makes a repeated
    /// call (after a time-out) not send twice.
    async fn send_xml(
        &self,
        company_ref: &str,
        recipient: &str,
        xml: &str,
        doctype_id: &str,
        idempotency_key: &str,
    ) -> PeppolResult<SendResult>;
    async fn document_state(&self, document_id: &str) -> PeppolResult<DocumentState>;
    /// Unread received documents of the company.
    async fn inbox(&self, company_ref: &str) -> PeppolResult<Vec<InboxItem>>;
    async fn fetch_document(&self, document_id: &str) -> PeppolResult<ReceivedDocument>;
    async fn mark_read(&self, document_id: &str) -> PeppolResult<()>;
}

/// The provider built last, with the configuration it was built from.
type Cached = Option<(Option<PeppolConfig>, Arc<dyn PeppolProvider>)>;

static PROVIDER: LazyLock<Mutex<Cached>> = LazyLock::new(|| Mutex::new(None));

/// The provider of the installation, built once from the configuration.
pub fn provider(config: &AppConfig) -> Arc<dyn PeppolProvider> {
    let wanted = config.peppol().cloned();
    let mut cached = PROVIDER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cfg, provider)) = cached.as_ref()
        && *cfg == wanted
    {
        return provider.clone();
    }
    let provider: Arc<dyn PeppolProvider> = match &wanted {
        Some(cfg) if cfg.provider == "recommand" => {
            Arc::new(recommand::RecommandProvider::new(cfg.clone()))
        }
        Some(cfg) => {
            tracing::error!(
                "Unknown Peppol provider {:?}; using the local stand-in",
                cfg.provider
            );
            Arc::new(mock::MockProvider)
        }
        None => Arc::new(mock::MockProvider),
    };
    *cached = Some((wanted, provider.clone()));
    provider
}
