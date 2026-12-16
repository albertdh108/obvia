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

use crate::common::AppStateInterface;
use crate::common::i18n::tr;
use crate::common::peppol::{CompanyRegistration, PeppolError, PeppolProvider, provider};
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::invoices::model::InvoiceFull;
use crate::tenant::peppol::build::{Extras, build_document, own_participant, party_from_copy};
use crate::tenant::peppol::checks::{
    SELLER_ADDRESS_MISSING, SELLER_NAME_MISSING, SELLER_VAT_MISSING, check,
};
use crate::tenant::peppol::engine::{
    Engine, FetchResult, PROVIDER_UNAVAILABLE, RefreshResult, findings_of, registered_as,
    unavailable,
};
use crate::tenant::peppol::identifiers::{Participant, candidates, legal_registration};
use crate::tenant::peppol::model::{
    CustomerPeppolCheck, ImportOutcome, InboxEntry, PeppolDocument, PeppolStatus,
};
use crate::tenant::peppol::ubl_read::read;
use crate::tenant::peppol::ubl_write::write;
use crate::tenant::sales::document::{CUSTOMER_NOT_FOUND, NOT_ISSUED};
use crate::tenant::sales::print::file_name;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use uuid::Uuid;

pub const PEPPOL_OFF: &str = "A Peppol nincs bekapcsolva (Beállítások / Számlázás)";
pub const COMPANY_NOT_REGISTERED: &str =
    "A cég még nincs regisztrálva a Peppol-szolgáltatónál (Beállítások / Számlázás)";
pub const ALREADY_SENT: &str = "Ez a dokumentum már el lett küldve Peppolon";
pub const NOT_BUSINESS: &str = "Peppolon csak cégnek küldhető számla";
pub const NOT_ON_PEPPOL: &str = "A vevő nem érhető el Peppolon; küldje el a PDF-et e-mailben";
pub const DOCUMENT_NOT_FOUND: &str = "A Peppol-dokumentum nem található";
pub const ALREADY_IMPORTED: &str = "Ez a dokumentum már beszerzési számla lett";
pub const PROVIDER_REFUSED: &str = "A Peppol-szolgáltató elutasította: {0}";

/// `POST /api/peppol/retry_import`.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct RetryResult {
    pub imported: bool,
    /// The new draft purchase invoice.
    pub purchase_invoice_id: Option<Uuid>,
    /// Why it could still not be taken over.
    pub reason: Option<String>,
}

/// A send ready to go: the document, its UBL and where it goes.
struct Prepared {
    full: InvoiceFull,
    company_ref: String,
    recipient: Option<Participant>,
    xml: String,
    /// The provider could not say where the customer is registered: the
    /// recipient is the preferred identifier, not yet confirmed.
    lookup_down: bool,
}

pub trait PeppolService {
    fn peppol_status(&self) -> impl Future<Output = AccountingServiceResult<PeppolStatus>> + Send;
    fn register_company(
        &self,
    ) -> impl Future<Output = AccountingServiceResult<PeppolStatus>> + Send;
    fn verify_customer(
        &self,
        customer_id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<CustomerPeppolCheck>> + Send;
    /// Sends a final invoice or credit note; refuses with the reason.
    fn send_invoice(
        &self,
        invoice_id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    /// Sends right after making final: a problem is kept on the document
    /// as a failed attempt instead of refusing.
    fn send_after_finalize(
        &self,
        invoice_id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn refresh(&self) -> impl Future<Output = AccountingServiceResult<RefreshResult>> + Send;
    fn fetch(&self) -> impl Future<Output = AccountingServiceResult<FetchResult>> + Send;
    fn inbox(&self) -> impl Future<Output = AccountingServiceResult<Vec<InboxEntry>>> + Send;
    fn retry_import(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<RetryResult>> + Send;
    /// The UBL and its file name.
    fn xml(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<(String, String)>> + Send;
}

/// The own company as the provider registers it, or the missing fields.
pub fn registration(owner: &Value) -> Result<CompanyRegistration, Value> {
    let party = party_from_copy(owner, None, None);
    let mut fields = Map::new();
    if party.name.trim().is_empty() {
        fields.insert("seller_name".into(), SELLER_NAME_MISSING.into());
    }
    let (Some(street), Some(postal_code), Some(city)) =
        (&party.street, &party.postal_code, &party.city)
    else {
        fields.insert("seller_address".into(), SELLER_ADDRESS_MISSING.into());
        return Err(Value::Object(fields));
    };
    if party.country.len() != 2 {
        fields.insert("seller_address".into(), SELLER_ADDRESS_MISSING.into());
    }
    if party.vat_number.is_none() {
        fields.insert("seller_vat_number".into(), SELLER_VAT_MISSING.into());
    }
    if !fields.is_empty() {
        return Err(Value::Object(fields));
    }
    let legal = legal_registration(&party.country, party.ids());
    Ok(CompanyRegistration {
        name: party.name.clone(),
        address: [Some(street.clone()), party.additional_street.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        postal_code: postal_code.clone(),
        city: city.clone(),
        country: party.country.clone(),
        enterprise_number_scheme: legal.as_ref().map(|l| l.scheme.clone()),
        enterprise_number: legal.map(|l| l.value),
        vat_number: party.vat_number.clone(),
    })
}

fn refused(findings: &[crate::common::peppol::PeppolFinding]) -> AccountingServiceError {
    let text = findings
        .iter()
        .map(|f| match &f.code {
            Some(code) => format!("{code}: {}", f.message),
            None => f.message.clone(),
        })
        .collect::<Vec<_>>()
        .join("; ");
    AccountingServiceError::Fields(json!({ "provider": PROVIDER_REFUSED.replace("{0}", &text) }))
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    fn peppol_provider(&self) -> Arc<dyn PeppolProvider> {
        provider(self.module().config())
    }

    /// Builds and checks the UBL of a final document and finds the
    /// recipient on Peppol.
    async fn prepare_send(
        &self,
        invoice_id: Uuid,
        provider: &dyn PeppolProvider,
    ) -> AccountingServiceResult<Prepared> {
        let tenant = self.active_tenant()?;
        let repo = self.module().peppol_repo(tenant)?;
        let settings = repo.settings().await?;
        if !settings.enabled {
            return Err(AccountingServiceError::Rule(PEPPOL_OFF));
        }
        let Some(company_ref) = settings
            .company_ref_for(provider.name())
            .map(str::to_string)
        else {
            return Err(AccountingServiceError::Rule(COMPANY_NOT_REGISTERED));
        };
        let full = self
            .module()
            .invoices_repo(tenant)?
            .get_full(invoice_id)
            .await?;
        let i = &full.invoice;
        if i.is_draft() {
            return Err(AccountingServiceError::Rule(NOT_ISSUED));
        }
        if i.customer_type == "natural" {
            return Err(AccountingServiceError::Rule(NOT_BUSINESS));
        }
        let taxes = repo.taxes().await?;
        let credited_date = match i.credited_invoice_id {
            Some(id) => repo.invoice_date(id).await?,
            None => None,
        };
        let owner = repo.owner().await?.copy;
        let seller_parts = owner.get("address_parts").cloned();
        let buyer_parts = repo.customer_address(i.customer_id).await?;
        let null = Value::Null;
        let buyer_copy = full.customer_copy.as_ref().unwrap_or(&null);
        let buyer = party_from_copy(buyer_copy, Some(&buyer_parts), None);
        let found = candidates(&buyer.country, buyer.ids());
        // First the own checks, with the preferred identifier.
        let draft = build_document(
            &full,
            Extras {
                taxes: &taxes,
                credited_date,
                seller_parts: seller_parts.as_ref(),
                buyer_parts: Some(&buyer_parts),
                recipient: found.first(),
                pdf: None,
            },
        );
        let errors = check(&draft);
        if !errors.is_empty() {
            return Err(AccountingServiceError::Fields(Value::Object(errors)));
        }
        // Then the identifier the customer is registered under.
        let (recipient, lookup_down) = match registered_as(provider, &found).await {
            Ok(recipient) => {
                repo.save_customer_check(
                    i.customer_id,
                    recipient.as_ref().or(found.first()).map(|p| p.to_string()),
                    recipient.is_some(),
                )
                .await?;
                if recipient.is_none() {
                    return Err(AccountingServiceError::Rule(NOT_ON_PEPPOL));
                }
                (recipient, false)
            }
            // Not known: the customer check stays as it was.
            Err(e) => {
                tracing::warn!("Peppol lookup: {e}");
                (found.first().cloned(), true)
            }
        };
        let (pdf, _) = self.invoice_pdf(&full).await?;
        let document = build_document(
            &full,
            Extras {
                taxes: &taxes,
                credited_date,
                seller_parts: seller_parts.as_ref(),
                buyer_parts: Some(&buyer_parts),
                recipient: recipient.as_ref(),
                pdf: Some((file_name(&i.kind, i.display_number.as_deref()), pdf)),
            },
        );
        Ok(Prepared {
            xml: write(&document),
            full,
            company_ref,
            recipient,
            lookup_down,
        })
    }

    /// Stores the attempt and hands it over.
    async fn send_prepared(
        &self,
        prepared: Prepared,
        provider: &dyn PeppolProvider,
    ) -> AccountingServiceResult<()> {
        let repo = self.module().peppol_repo(self.active_tenant()?)?;
        let i = &prepared.full.invoice;
        let Some(id) = repo
            .start_send(
                i.id,
                provider.name().into(),
                prepared.recipient.as_ref().map(|p| p.to_string()),
                i.kind.clone(),
                prepared.xml,
                Some(self.claims()?.sub()),
            )
            .await?
        else {
            return Err(AccountingServiceError::Rule(ALREADY_SENT));
        };
        if prepared.lookup_down {
            // Stays queued; the next status refresh hands it over.
            return Ok(());
        }
        let document = repo
            .get(id)
            .await?
            .ok_or(crate::common::error::RepositoryError::from(
                sqlx::Error::RowNotFound,
            ))?;
        Engine {
            repo: &*repo,
            provider,
        }
        .transmit(&prepared.company_ref, &document)
        .await?;
        Ok(())
    }

    fn engine_parts(
        &self,
    ) -> AccountingServiceResult<(
        Arc<dyn crate::tenant::peppol::repository::PeppolRepository + Send + Sync>,
        Arc<dyn PeppolProvider>,
    )> {
        Ok((
            self.module().peppol_repo(self.active_tenant()?)?,
            self.peppol_provider(),
        ))
    }
}

fn inbox_entry(document: &PeppolDocument) -> InboxEntry {
    let parsed = read(&document.xml).ok();
    InboxEntry {
        id: document.id,
        received_at: document.created_at,
        counterparty_id: document.counterparty_id.clone(),
        supplier_name: parsed
            .as_ref()
            .map(|d| d.seller.name.clone())
            .filter(|n| !n.is_empty()),
        document_number: parsed.map(|d| d.number),
        reason: document.import_error.as_deref().map(tr),
    }
}

impl<'a, T> PeppolService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn peppol_status(&self) -> AccountingServiceResult<PeppolStatus> {
        let (repo, provider) = self.engine_parts()?;
        let settings = repo.settings().await?;
        let owner = repo.owner().await?.copy;
        let company_ref = settings.company_ref_for(provider.name());
        Ok(PeppolStatus {
            enabled: settings.enabled,
            provider: provider.name().into(),
            playground: provider.playground(),
            company_registered: company_ref.is_some(),
            own_peppol_id: own_participant(&owner, None).map(|p| p.to_string()),
            verification_url: company_ref.and(settings.verification_url.clone()),
        })
    }

    async fn register_company(&self) -> AccountingServiceResult<PeppolStatus> {
        let (repo, provider) = self.engine_parts()?;
        let settings = repo.settings().await?;
        let registered = match settings.company_ref_for(provider.name()) {
            // Registered before: only a fresh verification link.
            Some(company_ref) => {
                let url = provider
                    .verification_url(company_ref)
                    .await
                    .map_err(unavailable)?;
                (company_ref.to_string(), url)
            }
            None => {
                let owner = repo.owner().await?.copy;
                let company = registration(&owner).map_err(AccountingServiceError::Fields)?;
                match provider.register_company(&company).await {
                    Ok(r) => (r.id, r.verification_url),
                    Err(PeppolError::Refused(findings)) => return Err(refused(&findings)),
                    Err(e) => return Err(unavailable(e)),
                }
            }
        };
        repo.save_company(provider.name().into(), registered.0, registered.1)
            .await?;
        self.peppol_status().await
    }

    async fn verify_customer(
        &self,
        customer_id: Uuid,
    ) -> AccountingServiceResult<CustomerPeppolCheck> {
        let (repo, provider) = self.engine_parts()?;
        let Some(customer) = repo.customer(customer_id).await? else {
            return Err(AccountingServiceError::Rule(CUSTOMER_NOT_FOUND));
        };
        let party = party_from_copy(
            &json!({ "name": customer.name, "vat_number": customer.vat_number,
                "registration_number": customer.registration_number }),
            Some(&customer.address_parts),
            None,
        );
        let found = if customer.customer_type == "natural" {
            Vec::new()
        } else {
            candidates(&party.country, party.ids())
        };
        let on_peppol = registered_as(&*provider, &found)
            .await
            .map_err(unavailable)?;
        Ok(repo
            .save_customer_check(
                customer_id,
                on_peppol.as_ref().or(found.first()).map(|p| p.to_string()),
                on_peppol.is_some(),
            )
            .await?)
    }

    async fn send_invoice(&self, invoice_id: Uuid) -> AccountingServiceResult<InvoiceFull> {
        let provider = self.peppol_provider();
        let prepared = self.prepare_send(invoice_id, &*provider).await?;
        if prepared.lookup_down {
            return Err(AccountingServiceError::Rule(PROVIDER_UNAVAILABLE));
        }
        self.send_prepared(prepared, &*provider).await?;
        Ok(self
            .module()
            .invoices_repo(self.active_tenant()?)?
            .get_full(invoice_id)
            .await?)
    }

    async fn send_after_finalize(&self, invoice_id: Uuid) -> AccountingServiceResult<()> {
        let provider = self.peppol_provider();
        let outcome = match self.prepare_send(invoice_id, &*provider).await {
            Ok(prepared) => self.send_prepared(prepared, &*provider).await,
            Err(e) => Err(e),
        };
        let Err(error) = outcome else {
            return Ok(());
        };
        if matches!(error, AccountingServiceError::Rule(ALREADY_SENT)) {
            return Ok(());
        }
        // Kept as a failed attempt, shown on the document.
        let repo = self.module().peppol_repo(self.active_tenant()?)?;
        let kind = self
            .module()
            .invoices_repo(self.active_tenant()?)?
            .get_full(invoice_id)
            .await?
            .invoice
            .kind;
        repo.record_failed(
            invoice_id,
            provider.name().into(),
            kind,
            findings_of(&error),
            Some(self.claims()?.sub()),
        )
        .await?;
        Ok(())
    }

    async fn refresh(&self) -> AccountingServiceResult<RefreshResult> {
        let (repo, provider) = self.engine_parts()?;
        Engine {
            repo: &*repo,
            provider: &*provider,
        }
        .refresh()
        .await
    }

    async fn fetch(&self) -> AccountingServiceResult<FetchResult> {
        let (repo, provider) = self.engine_parts()?;
        Engine {
            repo: &*repo,
            provider: &*provider,
        }
        .fetch(Some(self.claims()?.sub()))
        .await
    }

    async fn inbox(&self) -> AccountingServiceResult<Vec<InboxEntry>> {
        let (repo, _) = self.engine_parts()?;
        Ok(repo.inbox().await?.iter().map(inbox_entry).collect())
    }

    async fn retry_import(&self, id: Uuid) -> AccountingServiceResult<RetryResult> {
        let (repo, provider) = self.engine_parts()?;
        let Some(document) = repo.get(id).await?.filter(|d| d.direction == "in") else {
            return Err(AccountingServiceError::Rule(DOCUMENT_NOT_FOUND));
        };
        if document.status == "imported" && document.purchase_invoice_id.is_some() {
            return Err(AccountingServiceError::Rule(ALREADY_IMPORTED));
        }
        let outcome = Engine {
            repo: &*repo,
            provider: &*provider,
        }
        .import(&document, Some(self.claims()?.sub()))
        .await?;
        Ok(match outcome {
            ImportOutcome::Imported(purchase_id) => RetryResult {
                imported: true,
                purchase_invoice_id: Some(purchase_id),
                reason: None,
            },
            ImportOutcome::AlreadyImported => {
                return Err(AccountingServiceError::Rule(ALREADY_IMPORTED));
            }
            ImportOutcome::Problem(reason) => RetryResult {
                imported: false,
                purchase_invoice_id: None,
                reason: Some(tr(&reason)),
            },
        })
    }

    async fn xml(&self, id: Uuid) -> AccountingServiceResult<(String, String)> {
        let (repo, _) = self.engine_parts()?;
        let Some(document) = repo.get(id).await?.filter(|d| !d.xml.is_empty()) else {
            return Err(AccountingServiceError::Rule(DOCUMENT_NOT_FOUND));
        };
        let number = read(&document.xml)
            .map(|d| d.number)
            .unwrap_or_else(|_| document.id.to_string());
        let name = format!(
            "{}-{}.xml",
            document.document_type.replace('_', "-"),
            number.replace(['/', '\\', '"'], "-")
        );
        Ok((document.xml, name))
    }
}
