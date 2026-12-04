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
//! registered, every document as delivered. The inbox is empty, unless the
//! environment variable `PEPPOL_LOCAL_INBOX` names a folder: each `*.xml`
//! file there is then a received document (for trying out reception without
//! an access point); a document marked as read is renamed to `*.xml.read`.

use super::*;
use async_trait::async_trait;
use uuid::Uuid;

pub struct MockProvider;

const LOCAL_PREFIX: &str = "local-in-";

fn local_inbox() -> Option<std::path::PathBuf> {
    std::env::var_os("PEPPOL_LOCAL_INBOX").map(std::path::PathBuf::from)
}

/// The file of a local inbox document; only plain file names are accepted.
fn local_file(document_id: &str) -> Option<std::path::PathBuf> {
    let name = document_id.strip_prefix(LOCAL_PREFIX)?;
    if name.contains('/') || name.contains('\\') || name.starts_with('.') {
        return None;
    }
    Some(local_inbox()?.join(name))
}

/// `scheme:value` of the first `cbc:EndpointID` (the seller's) in `xml`.
fn sender_of(xml: &str) -> String {
    let Some(start) = xml.find("<cbc:EndpointID") else {
        return String::new();
    };
    let rest = &xml[start..];
    let scheme = rest
        .split_once("schemeID=\"")
        .and_then(|(_, r)| r.split_once('"'))
        .map(|(s, _)| s)
        .unwrap_or_default();
    let value = rest
        .split_once('>')
        .and_then(|(_, r)| r.split_once('<'))
        .map(|(v, _)| v.trim())
        .unwrap_or_default();
    format!("{scheme}:{value}")
}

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
        let Some(dir) = local_inbox() else {
            return Ok(Vec::new());
        };
        let entries = std::fs::read_dir(&dir)
            .map_err(|e| PeppolError::Unavailable(format!("local inbox: {e}")))?;
        let mut items = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".xml") {
                continue;
            }
            let xml = std::fs::read_to_string(entry.path()).unwrap_or_default();
            items.push(InboxItem {
                id: format!("{LOCAL_PREFIX}{name}"),
                sender_id: sender_of(&xml),
                kind: None,
            });
        }
        items.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(items)
    }
    async fn fetch_document(&self, document_id: &str) -> PeppolResult<ReceivedDocument> {
        let path = local_file(document_id).ok_or_else(|| {
            PeppolError::Unavailable(format!("no document {document_id} in the local stand-in"))
        })?;
        let xml = std::fs::read_to_string(&path)
            .map_err(|e| PeppolError::Unavailable(format!("local inbox: {e}")))?;
        Ok(ReceivedDocument {
            id: document_id.to_string(),
            sender_id: sender_of(&xml),
            xml,
            kind: None,
            findings: Vec::new(),
        })
    }
    async fn mark_read(&self, document_id: &str) -> PeppolResult<()> {
        if let Some(path) = local_file(document_id) {
            let mut read = path.clone().into_os_string();
            read.push(".read");
            std::fs::rename(&path, read)
                .map_err(|e| PeppolError::Unavailable(format!("local inbox: {e}")))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sender_of_reads_the_first_endpoint() {
        let xml = r#"<Invoice><cac:AccountingSupplierParty><cac:Party>
            <cbc:EndpointID schemeID="0208">0876543270</cbc:EndpointID></cac:Party>
            </cac:AccountingSupplierParty><cbc:EndpointID schemeID="0208">1</cbc:EndpointID></Invoice>"#;
        assert_eq!(sender_of(xml), "0208:0876543270");
        assert_eq!(sender_of("<Invoice/>"), "");
    }

    #[test]
    fn test_local_file_refuses_paths() {
        assert!(local_file("local-in-../x.xml").is_none());
        assert!(local_file("other-x.xml").is_none());
    }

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
