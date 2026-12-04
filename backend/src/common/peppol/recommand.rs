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

//! Recommand (https://docs.recommand.eu), a Belgian open source access
//! point with a REST API. Authentication: HTTP Basic with the API key id
//! and secret. Playground keys work against the same address and send
//! nothing over the real network.

use super::*;
use crate::common::config::PeppolConfig;
use async_trait::async_trait;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};
use std::time::Duration;

pub struct RecommandProvider {
    config: PeppolConfig,
    client: Client,
}

impl RecommandProvider {
    pub fn new(config: PeppolConfig) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { config, client }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        idempotency_key: Option<&str>,
    ) -> PeppolResult<Value> {
        let mut request = self
            .client
            .request(method, self.url(path))
            .basic_auth(&self.config.key_id, Some(&self.config.secret));
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .map_err(|e| PeppolError::Unavailable(e.to_string()))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| PeppolError::Unavailable(e.to_string()))?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status.is_success() && value.get("success") != Some(&Value::Bool(false)) {
            return Ok(value);
        }
        let code = value
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or_default();
        // The same key is still running or ended without an answer, or the
        // send may have gone out all the same: not a refusal. The attempt
        // stays queued and is repeated under the same key.
        if status == StatusCode::CONFLICT && code.starts_with("idempotency_") {
            return Err(PeppolError::Unavailable(format!("HTTP 409 {code}")));
        }
        if status == StatusCode::UNPROCESSABLE_ENTITY
            && value.get("outcomeUnknown") == Some(&Value::Bool(true))
        {
            return Err(PeppolError::Unavailable("HTTP 422 outcome unknown".into()));
        }
        match status {
            StatusCode::BAD_REQUEST
            | StatusCode::UNPROCESSABLE_ENTITY
            | StatusCode::NOT_FOUND
            | StatusCode::CONFLICT => Err(PeppolError::Refused(refusal_findings(&value))),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(PeppolError::Unavailable(
                "the provider refused the API key".into(),
            )),
            _ => Err(PeppolError::Unavailable(format!("HTTP {status}"))),
        }
    }
}

/// The reasons in an error answer: `errors` per field, schema details,
/// and a failed delivery.
pub(crate) fn refusal_findings(value: &Value) -> Vec<PeppolFinding> {
    let mut findings = Vec::new();
    if let Some(errors) = value.get("errors").and_then(Value::as_object) {
        for (field, messages) in errors {
            for message in messages.as_array().into_iter().flatten() {
                if let Some(message) = message.as_str() {
                    findings.push(PeppolFinding {
                        code: (!field.is_empty() && field != "root").then(|| field.clone()),
                        message: message.to_string(),
                    });
                }
            }
        }
    }
    if let Some(failure) = value.get("deliveryFailure") {
        findings.push(PeppolFinding {
            code: failure
                .get("category")
                .and_then(Value::as_str)
                .map(str::to_string),
            message: failure
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("delivery failed")
                .to_string(),
        });
    }
    if findings.is_empty() {
        findings.push(PeppolFinding {
            code: None,
            message: "refused by the provider".into(),
        });
    }
    findings
}

/// The delivery state of a sent document and the reasons of failed
/// deliveries.
pub(crate) fn delivery(value: &Value) -> DocumentState {
    let mut findings = Vec::new();
    for delivery in value
        .get("deliveries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(failure) = delivery.get("failure").filter(|f| !f.is_null()) {
            findings.push(PeppolFinding {
                code: failure
                    .get("providerCode")
                    .and_then(Value::as_str)
                    .or_else(|| failure.get("category").and_then(Value::as_str))
                    .map(str::to_string),
                message: failure
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("delivery failed")
                    .to_string(),
            });
        }
    }
    let state = match value.get("deliveryStatus").and_then(Value::as_str) {
        Some("delivered") => DeliveryState::Delivered,
        Some("failed") => DeliveryState::Failed,
        Some(_) => DeliveryState::Pending,
        None if value.get("sentOverPeppol") == Some(&Value::Bool(false)) => {
            if findings.is_empty() {
                findings.push(PeppolFinding {
                    code: None,
                    message: "not sent over Peppol".into(),
                });
            }
            DeliveryState::Failed
        }
        None => DeliveryState::Pending,
    };
    DocumentState { state, findings }
}

fn validation_findings(document: &Value) -> Vec<PeppolFinding> {
    document
        .get("validation")
        .and_then(|v| v.get("errors"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| e.get("errorLevel").and_then(Value::as_str) != Some("WARNING"))
        .map(|e| PeppolFinding {
            code: e
                .get("ruleCode")
                .and_then(Value::as_str)
                .map(str::to_string),
            message: e
                .get("errorMessage")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
        .collect()
}

fn text(value: &Value, key: &str) -> PeppolResult<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| PeppolError::Unavailable(format!("answer without {key}")))
}

#[async_trait]
impl PeppolProvider for RecommandProvider {
    fn name(&self) -> &'static str {
        "recommand"
    }

    fn playground(&self) -> bool {
        self.config.playground
    }

    async fn register_company(
        &self,
        company: &CompanyRegistration,
    ) -> PeppolResult<RegisteredCompany> {
        let answer = self
            .call(
                Method::POST,
                "/api/v1/companies",
                Some(json!({
                    "name": company.name,
                    "address": company.address,
                    "postalCode": company.postal_code,
                    "city": company.city,
                    "country": company.country,
                    "enterpriseNumberScheme": company.enterprise_number_scheme,
                    "enterpriseNumber": company.enterprise_number,
                    "vatNumber": company.vat_number,
                })),
                None,
            )
            .await?;
        let registered = answer.get("company").cloned().unwrap_or(Value::Null);
        let verified = registered.get("isVerified") == Some(&Value::Bool(true));
        Ok(RegisteredCompany {
            id: text(&registered, "id")?,
            verification_url: (!verified)
                .then(|| text(&answer, "verificationUrl").ok())
                .flatten(),
        })
    }

    async fn verification_url(&self, company_ref: &str) -> PeppolResult<Option<String>> {
        let company = self
            .call(
                Method::GET,
                &format!("/api/v1/companies/{company_ref}"),
                None,
                None,
            )
            .await?;
        if company.pointer("/company/isVerified") == Some(&Value::Bool(true)) {
            return Ok(None);
        }
        let answer = self
            .call(
                Method::POST,
                &format!("/api/v1/companies/{company_ref}/verify"),
                Some(json!({})),
                None,
            )
            .await?;
        Ok(text(&answer, "verificationUrl").ok())
    }

    async fn verify_participant(&self, participant: &str) -> PeppolResult<ParticipantCheck> {
        let answer = self
            .call(
                Method::POST,
                "/api/v1/verify",
                Some(json!({ "peppolAddress": participant })),
                None,
            )
            .await?;
        Ok(ParticipantCheck {
            on_peppol: answer.get("isValid") == Some(&Value::Bool(true)),
            company_name: answer
                .get("companyName")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    async fn send_xml(
        &self,
        company_ref: &str,
        recipient: &str,
        xml: &str,
        doctype_id: &str,
        idempotency_key: &str,
    ) -> PeppolResult<SendResult> {
        let answer = self
            .call(
                Method::POST,
                &format!("/api/v1/{company_ref}/send"),
                Some(json!({
                    "recipient": recipient,
                    "documentType": "xml",
                    "document": xml,
                    "doctypeId": doctype_id,
                    "processId": PROCESS_BILLING,
                })),
                Some(idempotency_key),
            )
            .await?;
        let state = delivery(&answer);
        Ok(SendResult {
            provider_document_id: text(&answer, "id")?,
            state: state.state,
            findings: state.findings,
        })
    }

    async fn document_state(&self, document_id: &str) -> PeppolResult<DocumentState> {
        let answer = self
            .call(
                Method::GET,
                &format!("/api/v1/documents/{document_id}"),
                None,
                None,
            )
            .await?;
        Ok(delivery(answer.get("document").unwrap_or(&answer)))
    }

    async fn inbox(&self, company_ref: &str) -> PeppolResult<Vec<InboxItem>> {
        let answer = self
            .call(
                Method::GET,
                &format!("/api/v1/inbox?companyId={company_ref}"),
                None,
                None,
            )
            .await?;
        Ok(answer
            .get("documents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|d| d.get("direction").and_then(Value::as_str) != Some("outgoing"))
            .filter_map(|d| {
                Some(InboxItem {
                    id: d.get("id")?.as_str()?.to_string(),
                    sender_id: d
                        .get("senderId")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    kind: d.get("type").and_then(Value::as_str).map(str::to_string),
                })
            })
            .collect())
    }

    async fn fetch_document(&self, document_id: &str) -> PeppolResult<ReceivedDocument> {
        let answer = self
            .call(
                Method::GET,
                &format!("/api/v1/documents/{document_id}"),
                None,
                None,
            )
            .await?;
        let document = answer.get("document").unwrap_or(&answer);
        Ok(ReceivedDocument {
            id: text(document, "id")?,
            sender_id: document
                .get("senderId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            // Null for documents without an XML body: kept with a reason,
            // not fetched again and again.
            xml: document
                .get("xml")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            kind: document
                .get("type")
                .and_then(Value::as_str)
                .map(str::to_string),
            findings: validation_findings(document),
        })
    }

    async fn mark_read(&self, document_id: &str) -> PeppolResult<()> {
        self.call(
            Method::POST,
            &format!("/api/v1/documents/{document_id}/mark-as-read"),
            Some(json!({ "read": true })),
            None,
        )
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Path, Query};
    use axum::http::HeaderMap;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use std::collections::HashMap;

    /// A small stand-in for the Recommand API on a local port.
    async fn fake_api() -> String {
        async fn send(
            Path(company): Path<String>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> (axum::http::StatusCode, Json<Value>) {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            if auth != "Basic a2V5OnNlY3JldA==" {
                return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({})));
            }
            if body["recipient"] == "0208:0000000097" {
                return (
                    axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({
                        "success": false,
                        "errors": {"root": ["Recipient not found"]},
                        "deliveryFailure": {"category": "recipient_not_found", "channel": "peppol"}
                    })),
                );
            }
            if body["recipient"] == "0208:0000000196" {
                return (
                    axum::http::StatusCode::CONFLICT,
                    Json(json!({"success": false, "code": "idempotency_in_progress"})),
                );
            }
            if body["recipient"] == "0208:0000000295" {
                return (
                    axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({
                        "success": false, "outcomeUnknown": true,
                        "deliveryFailure": {"category": "transport", "channel": "peppol"}
                    })),
                );
            }
            assert_eq!(body["documentType"], "xml");
            assert!(headers.contains_key("idempotency-key"));
            (
                axum::http::StatusCode::OK,
                Json(json!({
                    "success": true, "sentOverPeppol": true, "sentOverEmail": false,
                    "emailRecipients": [], "teamId": "t", "companyId": company,
                    "id": "doc_1", "peppolMessageId": "m", "envelopeId": "e",
                    "deliveryStatus": "pending", "deliveries": []
                })),
            )
        }
        async fn verify(Json(body): Json<Value>) -> Json<Value> {
            Json(json!({
                "success": true,
                "isValid": body["peppolAddress"] == "0208:0123456749",
                "companyName": "Voorbeeld NV"
            }))
        }
        async fn inbox(Query(q): Query<HashMap<String, String>>) -> Json<Value> {
            assert_eq!(q.get("companyId").map(String::as_str), Some("c_1"));
            Json(json!({"success": true, "documents": [
                {"id": "in_1", "senderId": "0208:0987654321", "direction": "incoming"}
            ]}))
        }
        async fn document(Path(id): Path<String>) -> Json<Value> {
            Json(json!({"success": true, "document": {
                "id": id, "senderId": "0208:0987654321", "xml": "<Invoice/>",
                "deliveryStatus": "failed",
                "deliveries": [{"failure": {"category": "recipient_rejected",
                    "message": "Rejected", "providerCode": "TXE-1"}}],
                "validation": {"result": "invalid", "errors": [
                    {"ruleCode": "BR-01", "errorMessage": "Missing", "errorLevel": "ERROR"},
                    {"ruleCode": "W-1", "errorMessage": "Hint", "errorLevel": "WARNING"}
                ]}
            }}))
        }
        let app = Router::new()
            .route("/api/v1/{company}/send", post(send))
            .route("/api/v1/verify", post(verify))
            .route("/api/v1/inbox", get(inbox))
            .route("/api/v1/documents/{id}", get(document))
            .route(
                "/api/v1/documents/{id}/mark-as-read",
                post(|| async { Json(json!({"success": true})) }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}")
    }

    fn provider(base_url: String) -> RecommandProvider {
        RecommandProvider::new(PeppolConfig {
            provider: "recommand".into(),
            key_id: "key".into(),
            secret: "secret".into(),
            base_url,
            playground: true,
        })
    }

    #[tokio::test]
    async fn test_send_verify_inbox_and_states() {
        let p = provider(fake_api().await);
        let sent = p
            .send_xml(
                "c_1",
                "0208:0123456749",
                "<Invoice/>",
                DOCTYPE_INVOICE,
                "key-1",
            )
            .await
            .unwrap();
        assert_eq!(sent.provider_document_id, "doc_1");
        assert_eq!(sent.state, DeliveryState::Pending);

        let refused = p
            .send_xml(
                "c_1",
                "0208:0000000097",
                "<Invoice/>",
                DOCTYPE_INVOICE,
                "key-2",
            )
            .await
            .unwrap_err();
        let PeppolError::Refused(findings) = refused else {
            panic!("expected a refusal")
        };
        assert_eq!(findings[0].message, "Recipient not found");
        assert_eq!(findings[1].code.as_deref(), Some("recipient_not_found"));

        assert!(
            p.verify_participant("0208:0123456749")
                .await
                .unwrap()
                .on_peppol
        );
        assert!(
            !p.verify_participant("0208:0000000097")
                .await
                .unwrap()
                .on_peppol
        );

        let inbox = p.inbox("c_1").await.unwrap();
        assert_eq!(inbox.len(), 1);
        let document = p.fetch_document(&inbox[0].id).await.unwrap();
        assert_eq!(document.xml, "<Invoice/>");
        assert_eq!(document.findings.len(), 1, "warnings are left out");
        let state = p.document_state("doc_1").await.unwrap();
        assert_eq!(state.state, DeliveryState::Failed);
        assert_eq!(state.findings[0].code.as_deref(), Some("TXE-1"));
        p.mark_read("in_1").await.unwrap();
    }

    #[tokio::test]
    async fn test_wrong_key_is_unavailable_not_refused() {
        let mut p = provider(fake_api().await);
        p.config.secret = "wrong".into();
        let error = p
            .send_xml("c_1", "0208:0123456749", "<Invoice/>", DOCTYPE_INVOICE, "k")
            .await
            .unwrap_err();
        assert!(matches!(error, PeppolError::Unavailable(_)));
    }

    #[tokio::test]
    async fn test_unknown_outcome_is_unavailable_not_refused() {
        let p = provider(fake_api().await);
        for recipient in ["0208:0000000196", "0208:0000000295"] {
            let error = p
                .send_xml("c_1", recipient, "<Invoice/>", DOCTYPE_INVOICE, "k")
                .await
                .unwrap_err();
            assert!(matches!(error, PeppolError::Unavailable(_)), "{recipient}");
        }
    }
}
