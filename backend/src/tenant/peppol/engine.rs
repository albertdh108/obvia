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

//! The Peppol work that needs no user: status refresh, inbox fetch and
//! import. Used by the routes and by the background task.

use crate::common::peppol::{
    DOCTYPE_CREDIT_NOTE, DOCTYPE_INVOICE, DeliveryState, PeppolError, PeppolFinding,
    PeppolProvider,
};
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::peppol::build::{import_lines, import_notes, is_reverse_charge};
use crate::tenant::peppol::identifiers::{Participant, sender_vat_numbers};
use crate::tenant::peppol::model::{
    ImportDraft, ImportFile, ImportOutcome, ImportSupplier, PeppolDocument,
};
use crate::tenant::peppol::repository::PeppolRepository;
use crate::tenant::peppol::ubl_read::{ReadDocument, read};
use crate::tenant::peppol::ubl_write::UblKind;
use crate::tenant::purchase_invoices::service::{MAX_ATTACHMENT, clean_file_name, sniff};
use serde::Serialize;
use uuid::Uuid;

pub const PROVIDER_UNAVAILABLE: &str =
    "A Peppol-szolgáltató most nem érhető el; próbálja újra később";
pub const IMPORT_UNREADABLE: &str = "A dokumentum nem olvasható: {0}";
pub const NO_USER: &str = "Nincs felhasználó, akinek a nevére a dokumentum rögzíthető";

/// The status of an attempt for a delivery state.
pub fn status_of(state: DeliveryState) -> &'static str {
    match state {
        DeliveryState::Pending => "sent",
        DeliveryState::Delivered => "delivered",
        DeliveryState::Failed => "failed",
    }
}

pub fn doctype_of(document_type: &str) -> &'static str {
    if document_type == "credit_note" {
        DOCTYPE_CREDIT_NOTE
    } else {
        DOCTYPE_INVOICE
    }
}

pub fn unavailable(e: PeppolError) -> AccountingServiceError {
    tracing::warn!("Peppol: {e}");
    AccountingServiceError::Rule(PROVIDER_UNAVAILABLE)
}

/// `POST /api/peppol/refresh`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct RefreshResult {
    /// Attempts whose status changed.
    pub updated: usize,
}

/// `POST /api/peppol/fetch`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct FetchResult {
    /// New documents read from the provider.
    pub received: usize,
    /// Of those, made into a draft purchase invoice.
    pub imported: usize,
}

pub struct Engine<'a> {
    pub repo: &'a dyn PeppolRepository,
    pub provider: &'a dyn PeppolProvider,
}

impl Engine<'_> {
    /// The company ref when Peppol is on and the company is registered with
    /// this provider.
    async fn active_company(&self) -> AccountingServiceResult<Option<String>> {
        let settings = self.repo.settings().await?;
        Ok(settings
            .enabled
            .then(|| settings.company_ref_for(self.provider.name()).map(str::to_string))
            .flatten())
    }

    /// Hands an attempt to the provider and stores the outcome. An
    /// unreachable provider leaves it queued (sent again later with the
    /// same idempotency key).
    pub async fn transmit(
        &self,
        company_ref: &str,
        document: &PeppolDocument,
    ) -> AccountingServiceResult<bool> {
        let recipient = document.counterparty_id.clone().unwrap_or_default();
        match self
            .provider
            .send_xml(
                company_ref,
                &recipient,
                &document.xml,
                doctype_of(&document.document_type),
                &document.id.to_string(),
            )
            .await
        {
            Ok(result) => {
                self.repo
                    .update_send(
                        document.id,
                        Some(result.provider_document_id),
                        status_of(result.state).into(),
                        result.findings,
                    )
                    .await?;
                Ok(true)
            }
            Err(PeppolError::Refused(findings)) => {
                self.repo
                    .update_send(document.id, None, "failed".into(), findings)
                    .await?;
                Ok(true)
            }
            Err(e @ PeppolError::Unavailable(_)) => {
                tracing::warn!("Peppol send of {} postponed: {e}", document.id);
                Ok(false)
            }
        }
    }

    /// Updates the open attempts; queued ones are handed over again.
    /// Running it twice changes nothing more.
    pub async fn refresh(&self) -> AccountingServiceResult<RefreshResult> {
        let Some(company_ref) = self.active_company().await? else {
            return Ok(RefreshResult::default());
        };
        let mut updated = 0;
        for document in self.repo.open_sends(self.provider.name().into()).await? {
            match &document.provider_document_id {
                None => {
                    if self.transmit(&company_ref, &document).await? {
                        updated += 1;
                    }
                }
                Some(provider_id) => match self.provider.document_state(provider_id).await {
                    Ok(state) => {
                        let status = status_of(state.state);
                        if status != document.status {
                            self.repo
                                .update_send(document.id, None, status.into(), state.findings)
                                .await?;
                            updated += 1;
                        }
                    }
                    Err(e) => tracing::warn!("Peppol status of {}: {e}", document.id),
                },
            }
        }
        Ok(RefreshResult { updated })
    }

    /// Reads the provider inbox: stores each new document, marks it read
    /// and makes a draft of it. A document already stored is only marked
    /// read again, so a run that stopped halfway is safe to repeat.
    pub async fn fetch(&self, sub: Option<Uuid>) -> AccountingServiceResult<FetchResult> {
        let Some(company_ref) = self.active_company().await? else {
            return Ok(FetchResult::default());
        };
        let name = self.provider.name();
        let items = self
            .provider
            .inbox(&company_ref)
            .await
            .map_err(unavailable)?;
        let mut result = FetchResult::default();
        for item in items {
            if self.repo.is_known(name.into(), item.id.clone()).await? {
                if let Err(e) = self.provider.mark_read(&item.id).await {
                    tracing::warn!("Peppol mark read {}: {e}", item.id);
                }
                continue;
            }
            let document = match self.provider.fetch_document(&item.id).await {
                Ok(document) => document,
                Err(e) => {
                    tracing::warn!("Peppol fetch {}: {e}", item.id);
                    continue;
                }
            };
            let parsed = read(&document.xml).ok();
            let document_type = match parsed.as_ref().map(|d| d.kind) {
                Some(UblKind::Invoice) => "invoice",
                Some(UblKind::CreditNote) => "credit_note",
                None => "other",
            };
            let sender = Some(document.sender_id.clone()).filter(|s| !s.is_empty());
            let inserted = self
                .repo
                .insert_received(
                    name.into(),
                    document.id.clone(),
                    sender,
                    document_type.into(),
                    document.xml.clone(),
                    document.findings.clone(),
                    parsed.as_ref().map(|d| d.payable.clone()),
                )
                .await?;
            if let Err(e) = self.provider.mark_read(&document.id).await {
                tracing::warn!("Peppol mark read {}: {e}", document.id);
            }
            let Some(id) = inserted else { continue };
            result.received += 1;
            if let Some(stored) = self.repo.get(id).await?
                && let ImportOutcome::Imported(_) = self.import(&stored, sub).await?
            {
                result.imported += 1;
            }
        }
        Ok(result)
    }

    /// Makes the draft purchase invoice of a received document, or keeps
    /// the reason why not on the document.
    pub async fn import(
        &self,
        document: &PeppolDocument,
        sub: Option<Uuid>,
    ) -> AccountingServiceResult<ImportOutcome> {
        let sub = match sub {
            Some(sub) => sub,
            None => self
                .repo
                .first_user()
                .await?
                .ok_or(AccountingServiceError::Rule(NO_USER))?,
        };
        let outcome = match read(&document.xml) {
            Err(e) => ImportOutcome::Problem(IMPORT_UNREADABLE.replace("{0}", &e.to_string())),
            Ok(doc) => {
                let owner = self.repo.owner().await?.copy;
                let own_country = owner
                    .get("address_parts")
                    .and_then(|p| p.get("country_code"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("BE")
                    .to_string();
                let taxes = self.repo.taxes().await?;
                match import_lines(&doc, &taxes, &own_country) {
                    Err(reason) => ImportOutcome::Problem(reason),
                    Ok(lines) => {
                        let draft = import_draft(&doc, document, lines);
                        self.repo.import(document.id, draft, sub).await?
                    }
                }
            }
        };
        if let ImportOutcome::Problem(reason) = &outcome {
            self.repo.import_failed(document.id, reason.clone()).await?;
        }
        Ok(outcome)
    }
}

/// The draft of a parsed document.
pub fn import_draft(
    doc: &ReadDocument,
    stored: &PeppolDocument,
    lines: Vec<crate::tenant::peppol::build::ImportLine>,
) -> ImportDraft {
    let sender = stored.counterparty_id.as_deref().and_then(Participant::parse);
    let seller = &doc.seller;
    let peppol_id = sender.as_ref().map(|p| p.to_string()).or_else(|| {
        seller
            .endpoint
            .as_ref()
            .map(|(scheme, value)| format!("{scheme}:{value}"))
    });
    let endpoint = peppol_id.as_deref().and_then(Participant::parse);
    let vat_number = seller.vat_number.as_ref().map(|v| {
        v.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_uppercase()
    });
    let mut files: Vec<ImportFile> = doc
        .attachments
        .iter()
        .filter(|a| !a.data.is_empty() && a.data.len() <= MAX_ATTACHMENT)
        .filter_map(|a| {
            sniff(&a.data).map(|content_type| ImportFile {
                file_name: clean_file_name(&a.file_name),
                content_type: content_type.into(),
                data: a.data.clone(),
            })
        })
        .collect();
    if stored.xml.len() <= MAX_ATTACHMENT {
        files.push(ImportFile {
            file_name: clean_file_name(&format!("{}.xml", doc.number.replace(['/', '\\'], "-"))),
            content_type: "application/xml".into(),
            data: stored.xml.as_bytes().to_vec(),
        });
    }
    let kind = match doc.kind {
        UblKind::Invoice => "invoice",
        UblKind::CreditNote => "credit_note",
    };
    ImportDraft {
        supplier: ImportSupplier {
            name: if seller.name.trim().is_empty() {
                peppol_id.clone().unwrap_or_default()
            } else {
                seller.name.trim().to_string()
            },
            vat_numbers: sender_vat_numbers(vat_number.as_deref(), endpoint.as_ref()),
            peppol_id,
            vat_number,
            iban: doc.iban.as_ref().map(|i| i.replace(' ', "").to_uppercase()),
            bic: doc.bic.as_ref().map(|b| b.trim().to_uppercase()),
            street: seller.street.clone(),
            additional: seller.additional_street.clone(),
            postal_code: seller.postal_code.clone(),
            city: seller.city.clone(),
            country: Some(seller.country.trim().to_uppercase()).filter(|c| c.len() == 2),
        },
        kind: kind.into(),
        supplier_number: doc.number.chars().take(100).collect(),
        credited_number: doc.preceding_invoice.clone(),
        invoice_date: doc.issue_date,
        due_date: doc.due_date.unwrap_or(doc.issue_date),
        reverse_charge: is_reverse_charge(doc),
        notes: import_notes(doc),
        lines,
        files,
    }
}

/// Own findings as stored on an attempt: a field or rule and a text.
pub fn findings_of(error: &AccountingServiceError) -> Vec<PeppolFinding> {
    use crate::common::i18n::tr;
    match error {
        AccountingServiceError::Rule(message) => vec![PeppolFinding {
            code: None,
            message: tr(message),
        }],
        AccountingServiceError::Fields(serde_json::Value::Object(fields)) => fields
            .iter()
            .map(|(field, message)| PeppolFinding {
                code: Some(field.clone()),
                message: tr(message.as_str().unwrap_or_default()),
            })
            .collect(),
        other => vec![PeppolFinding {
            code: None,
            message: other.to_string(),
        }],
    }
}
