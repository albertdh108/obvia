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
    DOCTYPE_CREDIT_NOTE, DOCTYPE_INVOICE, DeliveryState, InboxItem, PeppolError, PeppolFinding,
    PeppolProvider, PeppolResult,
};
use crate::common::upload::clean_file_name;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::peppol::build::{import_lines, import_notes, is_reverse_charge};
use crate::tenant::peppol::identifiers::{Participant, sender_vat_numbers};
use crate::tenant::peppol::model::{
    ImportDraft, ImportFile, ImportOutcome, ImportSupplier, PeppolDocument,
};
use crate::tenant::peppol::repository::PeppolRepository;
use crate::tenant::peppol::ubl_read::{ReadDocument, read};
use crate::tenant::peppol::ubl_write::UblKind;
use crate::tenant::purchase_invoices::service::{MAX_ATTACHMENT, sniff};
use serde::Serialize;
use uuid::Uuid;

pub const PROVIDER_UNAVAILABLE: &str =
    "A Peppol-szolgáltató most nem érhető el; próbálja újra később";
pub const IMPORT_UNREADABLE: &str = "A dokumentum nem olvasható: {0}";
pub const IMPORT_FAILED: &str = "A beszerzési számla nem jött létre: {0}";
pub const IMPORT_NO_XML: &str = "A dokumentum XML nélkül érkezett; rögzítse kézzel";
pub const NO_USER: &str = "Nincs felhasználó, akinek a nevére a dokumentum rögzíthető";

/// A claimed attempt older than this is taken as abandoned (the provider
/// answers within its 60 s time-out).
pub const STALE_SENDING_MINUTES: i32 = 15;

/// The stored type of a received document: invoice and credit note are
/// taken over; anything else (responses, reports, unknown) is `other`.
pub fn received_type(
    kind: Option<&str>,
    xml: &str,
    parsed: &Result<ReadDocument, crate::tenant::peppol::ubl_read::ReadError>,
) -> &'static str {
    match kind {
        Some("invoice") => "invoice",
        Some("creditNote") => "credit_note",
        Some(_) => "other",
        // The provider does not say: from the XML. A broken invoice still
        // counts as one, so its reason is shown.
        None => match parsed {
            Ok(d) if d.kind == UblKind::CreditNote => "credit_note",
            Ok(_) => "invoice",
            Err(crate::tenant::peppol::ubl_read::ReadError::NotAnInvoice) => "other",
            Err(_) if xml.trim().is_empty() => "other",
            Err(_) => "invoice",
        },
    }
}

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

/// The first of `found` the customer is registered under on Peppol, in
/// order. An error means the provider could not answer: nothing is known.
pub async fn registered_as(
    provider: &dyn PeppolProvider,
    found: &[Participant],
) -> PeppolResult<Option<Participant>> {
    for candidate in found {
        if provider
            .verify_participant(&candidate.to_string())
            .await?
            .on_peppol
        {
            return Ok(Some(candidate.clone()));
        }
    }
    Ok(None)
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
            .then(|| {
                settings
                    .company_ref_for(self.provider.name())
                    .map(str::to_string)
            })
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
        // Claimed first: a second run (button and background task at the
        // same time) leaves it alone.
        if !self.repo.claim_send(document.id).await? {
            return Ok(false);
        }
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
                self.repo.release_send(document.id).await?;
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
        self.repo.recover_stale_sends(STALE_SENDING_MINUTES).await?;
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
        let items = self
            .provider
            .inbox(&company_ref)
            .await
            .map_err(unavailable)?;
        let mut result = FetchResult::default();
        for item in items {
            // One document's problem does not stop the others.
            match self.fetch_one(&item, sub).await {
                Ok((received, imported)) => {
                    result.received += usize::from(received);
                    result.imported += usize::from(imported);
                }
                Err(e) => tracing::warn!("Peppol inbox document {}: {e}", item.id),
            }
        }
        Ok(result)
    }

    /// One inbox document: (newly stored, made a draft).
    async fn fetch_one(
        &self,
        item: &InboxItem,
        sub: Option<Uuid>,
    ) -> AccountingServiceResult<(bool, bool)> {
        let name = self.provider.name();
        if self.repo.is_known(name.into(), item.id.clone()).await? {
            if let Err(e) = self.provider.mark_read(&item.id).await {
                tracing::warn!("Peppol mark read {}: {e}", item.id);
            }
            return Ok((false, false));
        }
        let document = self
            .provider
            .fetch_document(&item.id)
            .await
            .map_err(unavailable)?;
        let parsed = read(&document.xml);
        let kind = document.kind.clone().or_else(|| item.kind.clone());
        let document_type = received_type(kind.as_deref(), &document.xml, &parsed);
        let sender = Some(document.sender_id.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| Some(item.sender_id.clone()).filter(|s| !s.is_empty()));
        let inserted = self
            .repo
            .insert_received(
                name.into(),
                document.id.clone(),
                sender,
                document_type.into(),
                document.xml.clone(),
                document.findings.clone(),
                parsed.as_ref().ok().map(|d| d.payable.clone()),
            )
            .await?;
        if let Err(e) = self.provider.mark_read(&document.id).await {
            tracing::warn!("Peppol mark read {}: {e}", document.id);
        }
        let Some(id) = inserted else {
            return Ok((false, false));
        };
        // Other kinds (responses, reports) are kept but not taken over.
        if document_type == "other" {
            return Ok((true, false));
        }
        let Some(stored) = self.repo.get(id).await? else {
            return Ok((true, false));
        };
        let imported = match self.import(&stored, sub).await {
            Ok(ImportOutcome::Imported(_)) => true,
            Ok(_) => false,
            Err(e) => {
                // Kept with the reason; the user retries from the inbox.
                tracing::warn!("Peppol import of {id}: {e}");
                self.repo
                    .import_failed(id, IMPORT_FAILED.replace("{0}", &e.to_string()))
                    .await?;
                false
            }
        };
        Ok((true, imported))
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
            Err(_) if document.xml.trim().is_empty() => {
                ImportOutcome::Problem(IMPORT_NO_XML.into())
            }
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
    let sender = stored
        .counterparty_id
        .as_deref()
        .and_then(Participant::parse);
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
        currency_code: doc.currency.trim().to_ascii_uppercase(),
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
        payment_reference: doc
            .payment_reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty() && r.chars().count() <= 35)
            .map(str::to_string),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::peppol::{
        CompanyRegistration, DocumentState, InboxItem, ParticipantCheck, PeppolResult,
        ReceivedDocument, RegisteredCompany, SendResult,
    };
    use crate::tenant::peppol::model::PeppolSettings;
    use crate::tenant::peppol::repository::MockPeppolRepository;
    use async_trait::async_trait;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::sync::Mutex;

    /// A provider that answers from fixed data and counts the sends.
    #[derive(Default)]
    struct Stub {
        sends: Mutex<Vec<String>>,
        read: Mutex<Vec<String>>,
        inbox: Vec<InboxItem>,
        /// XML of every fetched document (None: `<Order/>`).
        xml: Option<String>,
        kind: Option<String>,
    }

    #[async_trait]
    impl PeppolProvider for Stub {
        fn name(&self) -> &'static str {
            "stub"
        }
        fn playground(&self) -> bool {
            true
        }
        async fn register_company(
            &self,
            _: &CompanyRegistration,
        ) -> PeppolResult<RegisteredCompany> {
            unreachable!()
        }
        async fn verification_url(&self, _: &str) -> PeppolResult<Option<String>> {
            Ok(None)
        }
        async fn verify_participant(&self, _: &str) -> PeppolResult<ParticipantCheck> {
            Ok(ParticipantCheck {
                on_peppol: true,
                company_name: None,
            })
        }
        async fn send_xml(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            idempotency_key: &str,
        ) -> PeppolResult<SendResult> {
            self.sends.lock().unwrap().push(idempotency_key.to_string());
            Ok(SendResult {
                provider_document_id: format!("p-{idempotency_key}"),
                state: DeliveryState::Pending,
                findings: Vec::new(),
            })
        }
        async fn document_state(&self, _: &str) -> PeppolResult<DocumentState> {
            Ok(DocumentState {
                state: DeliveryState::Delivered,
                findings: Vec::new(),
            })
        }
        async fn inbox(&self, _: &str) -> PeppolResult<Vec<InboxItem>> {
            Ok(self.inbox.clone())
        }
        async fn fetch_document(&self, id: &str) -> PeppolResult<ReceivedDocument> {
            Ok(ReceivedDocument {
                id: id.into(),
                sender_id: "0208:0987654321".into(),
                xml: self.xml.clone().unwrap_or_else(|| "<Order/>".into()),
                kind: self.kind.clone(),
                findings: Vec::new(),
            })
        }
        async fn mark_read(&self, id: &str) -> PeppolResult<()> {
            self.read.lock().unwrap().push(id.to_string());
            Ok(())
        }
    }

    fn settings(enabled: bool) -> PeppolSettings {
        PeppolSettings {
            enabled,
            provider: Some("stub".into()),
            company_ref: Some("company-1".into()),
            verification_url: None,
            default_expense_account_id: None,
        }
    }

    fn document(status: &str, provider_id: Option<&str>) -> PeppolDocument {
        PeppolDocument {
            id: Uuid::now_v7(),
            direction: "out".into(),
            document_type: "invoice".into(),
            invoice_id: Some(Uuid::now_v7()),
            purchase_invoice_id: None,
            provider: "stub".into(),
            provider_document_id: provider_id.map(str::to_string),
            counterparty_id: Some("0208:0876543270".into()),
            status: status.into(),
            errors: json!([]),
            import_error: None,
            xml: "<Invoice/>".into(),
            created_at: *crate::common::TEST_TIME,
        }
    }

    #[tokio::test]
    async fn test_refresh_hands_over_queued_and_updates_changed() {
        let queued = document("queued", None);
        let sent = document("sent", Some("p-1"));
        let delivered_already = document("delivered", Some("p-2"));
        let mut repo = MockPeppolRepository::new();
        repo.expect_settings().returning(|| Ok(settings(true)));
        repo.expect_recover_stale_sends()
            .withf(|m| *m == STALE_SENDING_MINUTES)
            .returning(|_| Ok(0));
        let queued_claim = queued.id;
        repo.expect_claim_send()
            .withf(move |id| *id == queued_claim)
            .times(1)
            .returning(|_| Ok(true));
        let open = vec![queued.clone(), sent.clone(), delivered_already];
        repo.expect_open_sends()
            .returning(move |_| Ok(open.clone()));
        let (queued_id, sent_id) = (queued.id, sent.id);
        repo.expect_update_send()
            .withf(move |id, pid, status, _| {
                (*id == queued_id
                    && pid.as_deref() == Some(&format!("p-{queued_id}"))
                    && status == "sent")
                    || (*id == sent_id && pid.is_none() && status == "delivered")
            })
            .times(2)
            .returning(|_, _, _, _| Ok(()));
        let provider = Stub::default();
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        assert_eq!(engine.refresh().await.unwrap().updated, 2);
        // The queued attempt went out with its own id as idempotency key.
        assert_eq!(*provider.sends.lock().unwrap(), vec![queued.id.to_string()]);
    }

    #[tokio::test]
    async fn test_nothing_happens_when_peppol_is_off() {
        let mut repo = MockPeppolRepository::new();
        repo.expect_settings().returning(|| Ok(settings(false)));
        let provider = Stub {
            inbox: vec![InboxItem {
                id: "in-1".into(),
                sender_id: "0208:0987654321".into(),
                kind: None,
            }],
            ..Default::default()
        };
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        assert_eq!(engine.refresh().await.unwrap(), RefreshResult::default());
        assert_eq!(engine.fetch(None).await.unwrap(), FetchResult::default());
        assert!(provider.read.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_fetch_stores_once_and_keeps_the_reason() {
        let provider = Stub {
            inbox: vec![InboxItem {
                id: "in-1".into(),
                sender_id: "0208:0987654321".into(),
                kind: None,
            }],
            ..Default::default()
        };
        let stored_id = Uuid::now_v7();
        let user = Uuid::now_v7();
        // First run: new, stored, marked read; not an invoice, so no draft.
        let mut repo = MockPeppolRepository::new();
        repo.expect_settings().returning(|| Ok(settings(true)));
        repo.expect_is_known().times(1).returning(|_, _| Ok(false));
        repo.expect_insert_received()
            .withf(|provider, id, sender, kind, _, _, total| {
                provider == "stub"
                    && id == "in-1"
                    && sender.as_deref() == Some("0208:0987654321")
                    && kind == "other"
                    && total.is_none()
            })
            .times(1)
            .returning(move |_, _, _, _, _, _, _| Ok(Some(stored_id)));
        // Not an invoice: kept, not taken over.
        repo.expect_get().never();
        repo.expect_import_failed().never();
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        let result = engine.fetch(Some(user)).await.unwrap();
        assert_eq!(
            result,
            FetchResult {
                received: 1,
                imported: 0
            }
        );
        // Second run: known, only marked read again.
        let mut repo = MockPeppolRepository::new();
        repo.expect_settings().returning(|| Ok(settings(true)));
        repo.expect_is_known().times(1).returning(|_, _| Ok(true));
        repo.expect_insert_received().never();
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        assert_eq!(
            engine.fetch(Some(user)).await.unwrap(),
            FetchResult::default()
        );
        assert_eq!(*provider.read.lock().unwrap(), vec!["in-1", "in-1"]);
    }

    /// A provider that cannot be reached.
    struct Down;

    #[async_trait]
    impl PeppolProvider for Down {
        fn name(&self) -> &'static str {
            "stub"
        }
        fn playground(&self) -> bool {
            true
        }
        async fn register_company(
            &self,
            _: &CompanyRegistration,
        ) -> PeppolResult<RegisteredCompany> {
            unreachable!()
        }
        async fn verification_url(&self, _: &str) -> PeppolResult<Option<String>> {
            unreachable!()
        }
        async fn verify_participant(&self, _: &str) -> PeppolResult<ParticipantCheck> {
            Err(PeppolError::Unavailable("down".into()))
        }
        async fn send_xml(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
        ) -> PeppolResult<SendResult> {
            Err(PeppolError::Unavailable("down".into()))
        }
        async fn document_state(&self, _: &str) -> PeppolResult<DocumentState> {
            unreachable!()
        }
        async fn inbox(&self, _: &str) -> PeppolResult<Vec<InboxItem>> {
            unreachable!()
        }
        async fn fetch_document(&self, _: &str) -> PeppolResult<ReceivedDocument> {
            unreachable!()
        }
        async fn mark_read(&self, _: &str) -> PeppolResult<()> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn test_claimed_attempt_is_not_sent_twice_and_outage_releases_it() {
        let queued = document("queued", None);
        // Another run has it: nothing is sent.
        let mut repo = MockPeppolRepository::new();
        repo.expect_claim_send().times(1).returning(|_| Ok(false));
        repo.expect_update_send().never();
        let provider = Stub::default();
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        assert!(!engine.transmit("company-1", &queued).await.unwrap());
        assert!(provider.sends.lock().unwrap().is_empty());
        // Provider down: claimed, then given back as queued.
        let mut repo = MockPeppolRepository::new();
        repo.expect_claim_send().times(1).returning(|_| Ok(true));
        let id = queued.id;
        repo.expect_release_send()
            .withf(move |i| *i == id)
            .times(1)
            .returning(|_| Ok(()));
        repo.expect_update_send().never();
        let engine = Engine {
            repo: &repo,
            provider: &Down,
        };
        assert!(!engine.transmit("company-1", &queued).await.unwrap());
    }

    fn received(id: Uuid, xml: &str) -> PeppolDocument {
        let mut d = document("received", Some("in-1"));
        d.id = id;
        d.direction = "in".into();
        d.document_type = "invoice".into();
        d.xml = xml.into();
        d
    }

    fn inbox_item(id: &str, kind: Option<&str>) -> InboxItem {
        InboxItem {
            id: id.into(),
            sender_id: "0208:0987654321".into(),
            kind: kind.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn test_document_without_xml_is_kept_with_a_reason() {
        let provider = Stub {
            inbox: vec![inbox_item("in-1", Some("invoice"))],
            xml: Some(String::new()),
            kind: Some("invoice".into()),
            ..Default::default()
        };
        let stored_id = Uuid::now_v7();
        let mut repo = MockPeppolRepository::new();
        repo.expect_settings().returning(|| Ok(settings(true)));
        repo.expect_is_known().returning(|_, _| Ok(false));
        repo.expect_insert_received()
            .withf(|_, _, _, kind, xml, _, _| kind == "invoice" && xml.is_empty())
            .returning(move |_, _, _, _, _, _, _| Ok(Some(stored_id)));
        repo.expect_get()
            .returning(move |id| Ok(Some(received(id, ""))));
        repo.expect_import_failed()
            .withf(move |id, reason| *id == stored_id && reason == IMPORT_NO_XML)
            .times(1)
            .returning(|_, _| Ok(()));
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        let result = engine.fetch(Some(Uuid::now_v7())).await.unwrap();
        assert_eq!(
            result,
            FetchResult {
                received: 1,
                imported: 0
            }
        );
        assert_eq!(*provider.read.lock().unwrap(), vec!["in-1"]);
    }

    #[tokio::test]
    async fn test_a_failing_import_is_recorded_and_the_next_document_still_comes() {
        let xml = crate::tenant::peppol::tests::FOREIGN.to_string();
        let provider = Stub {
            inbox: vec![
                inbox_item("in-1", Some("invoice")),
                inbox_item("in-2", Some("invoice")),
            ],
            xml: Some(xml.clone()),
            kind: Some("invoice".into()),
            ..Default::default()
        };
        let mut repo = MockPeppolRepository::new();
        repo.expect_settings().returning(|| Ok(settings(true)));
        repo.expect_is_known().returning(|_, _| Ok(false));
        repo.expect_insert_received()
            .times(2)
            .returning(|_, _, _, _, _, _, _| Ok(Some(Uuid::now_v7())));
        repo.expect_get()
            .returning(move |id| Ok(Some(received(id, &xml))));
        repo.expect_owner()
            .returning(|| Ok(crate::tenant::peppol::model::OwnerFacts { copy: json!({}) }));
        repo.expect_taxes().returning(|| {
            Ok(vec![crate::tenant::peppol::build::TaxFacts {
                id: Uuid::now_v7(),
                category: Some("S".into()),
                rate: Some(21.into()),
                exemption_reason_code: None,
                legal_text: None,
                country_code: Some("BE".into()),
                is_default: true,
                usable: true,
            }])
        });
        repo.expect_import()
            .times(2)
            .returning(|_, _, _| Err(sqlx::Error::PoolTimedOut.into()));
        repo.expect_import_failed()
            .withf(|_, reason| reason.starts_with("A beszerzési számla nem jött létre"))
            .times(2)
            .returning(|_, _| Ok(()));
        let engine = Engine {
            repo: &repo,
            provider: &provider,
        };
        let result = engine.fetch(Some(Uuid::now_v7())).await.unwrap();
        assert_eq!(
            result,
            FetchResult {
                received: 2,
                imported: 0
            }
        );
    }

    #[tokio::test]
    async fn test_lookup_outage_is_an_error_not_a_no() {
        let found = vec![
            Participant {
                scheme: "0208".into(),
                value: "0000000097".into(),
            },
            Participant {
                scheme: "9925".into(),
                value: "BE0000000097".into(),
            },
        ];
        // Provider down: unknown, so nothing may be stored as "not on Peppol".
        assert!(registered_as(&Down, &found).await.is_err());
        // Provider answers: the first identifier it knows.
        let provider = Stub::default();
        assert_eq!(
            registered_as(&provider, &found).await.unwrap(),
            Some(found[0].clone())
        );
        assert_eq!(registered_as(&Down, &[]).await.unwrap(), None);
    }
}
