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

//! Local stand-in for an access point, used when no provider is configured
//! and in tests. It sends nothing: every well-formed participant counts as
//! registered, every document as delivered, and the inbox stays empty.

use super::*;
use async_trait::async_trait;
use uuid::Uuid;

pub struct MockProvider;

/// `scheme:value` with a four-digit scheme and a value.
fn well_formed(participant: &str) -> bool {
    participant.split_once(':').is_some_and(|(scheme, value)| {
        scheme.len() == 4 && scheme.chars().all(|c| c.is_ascii_digit()) && !value.is_empty()
    })
}

#[async_trait]
impl PeppolProvider for MockProvider {
    fn name(&self) -> &'static str {
        "local"
    }
    fn playground(&self) -> bool {
        true
    }
    async fn register_company(
        &self,
        company: &CompanyRegistration,
    ) -> PeppolResult<RegisteredCompany> {
        Ok(RegisteredCompany {
            id: format!(
                "local-{}",
                company
                    .enterprise_number
                    .clone()
                    .or_else(|| company.vat_number.clone())
                    .unwrap_or_default()
            ),
            verification_url: None,
        })
    }
    async fn verification_url(&self, _company_ref: &str) -> PeppolResult<Option<String>> {
        Ok(None)
    }
    async fn verify_participant(&self, participant: &str) -> PeppolResult<ParticipantCheck> {
        Ok(ParticipantCheck {
            on_peppol: well_formed(participant),
            company_name: None,
        })
    }
    async fn send_xml(
        &self,
        _company_ref: &str,
        recipient: &str,
        _xml: &str,
        _doctype_id: &str,
        _idempotency_key: &str,
    ) -> PeppolResult<SendResult> {
        if !well_formed(recipient) {
            return Err(PeppolError::Refused(vec![PeppolFinding {
                code: None,
                message: format!("Invalid recipient {recipient}"),
            }]));
        }
        Ok(SendResult {
            provider_document_id: format!("local-{}", Uuid::now_v7()),
            state: DeliveryState::Delivered,
            findings: Vec::new(),
        })
    }
    async fn document_state(&self, _document_id: &str) -> PeppolResult<DocumentState> {
        Ok(DocumentState {
            state: DeliveryState::Delivered,
            findings: Vec::new(),
        })
    }
    async fn inbox(&self, _company_ref: &str) -> PeppolResult<Vec<InboxItem>> {
        Ok(Vec::new())
    }
    async fn fetch_document(&self, document_id: &str) -> PeppolResult<ReceivedDocument> {
        Err(PeppolError::Unavailable(format!(
            "no document {document_id} in the local stand-in"
        )))
    }
    async fn mark_read(&self, _document_id: &str) -> PeppolResult<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_checks_the_form_only() {
        let mock = MockProvider;
        assert!(
            mock.verify_participant("0208:0123456749")
                .await
                .unwrap()
                .on_peppol
        );
        assert!(
            !mock
                .verify_participant("BE0123456749")
                .await
                .unwrap()
                .on_peppol
        );
        let sent = mock
            .send_xml("c", "0208:0123456749", "<x/>", DOCTYPE_INVOICE, "k")
            .await
            .unwrap();
        assert_eq!(sent.state, DeliveryState::Delivered);
        assert!(
            mock.send_xml("c", "x", "<x/>", DOCTYPE_INVOICE, "k")
                .await
                .is_err()
        );
    }
}
