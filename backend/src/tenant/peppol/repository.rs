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

use crate::common::error::RepositoryResult;
use crate::common::peppol::PeppolFinding;
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::peppol::build::TaxFacts;
use crate::tenant::peppol::model::{
    CustomerPeppolCheck, ImportDraft, ImportOutcome, OwnerFacts, PeppolCustomer, PeppolDocument,
    PeppolSettings,
};
use crate::tenant::purchase_invoices::dto::PurchaseDraftLine;
use crate::tenant::purchase_invoices::repository::insert_lines;
use crate::tenant::sales::document::{address_by_id, address_parts, seller_copy};
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool};
use uuid::Uuid;

pub const IMPORT_NO_EXPENSE_ACCOUNT: &str =
    "Nincs költségszámla: adjon meg egyet a szállítónál vagy a számlázási beállításokban";
pub const IMPORT_CREDITED_NOT_FOUND: &str =
    "A jóváírt számla nem található a szállító végleges beszerzési számlái között: {0}";
pub const IMPORT_CREDIT_TAX: &str =
    "A jóváírás adókulcsa nem szerepel a jóváírt beszerzési számlán";
pub const IMPORT_DUPLICATE: &str = "Ennél a szállítónál már van ilyen számú bizonylat: {0}";

const DOCUMENT_COLUMNS: &str = "id, direction, document_type, invoice_id, purchase_invoice_id,
    provider, provider_document_id, counterparty_id, status, errors, import_error, xml,
    created_at";

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait PeppolRepository: Send + Sync {
    async fn settings(&self) -> RepositoryResult<PeppolSettings>;
    /// The own company as it is now.
    async fn owner(&self) -> RepositoryResult<OwnerFacts>;
    async fn save_company(
        &self,
        provider: String,
        company_ref: String,
        verification_url: Option<String>,
    ) -> RepositoryResult<()>;
    async fn customer(&self, id: Uuid) -> RepositoryResult<Option<PeppolCustomer>>;
    async fn save_customer_check(
        &self,
        id: Uuid,
        peppol_id: Option<String>,
        on_peppol: bool,
    ) -> RepositoryResult<CustomerPeppolCheck>;
    /// All tax rates (also inactive ones: old invoices use them).
    async fn taxes(&self) -> RepositoryResult<Vec<TaxFacts>>;
    async fn invoice_date(&self, id: Uuid) -> RepositoryResult<Option<NaiveDate>>;
    /// The current address of a customer (`address_parts`).
    async fn customer_address(&self, id: Uuid) -> RepositoryResult<Value>;
    /// Starts a send attempt (status queued); None when the invoice has an
    /// attempt that did not fail.
    async fn start_send(
        &self,
        invoice_id: Uuid,
        provider: String,
        recipient: Option<String>,
        document_type: String,
        xml: String,
        sub: Option<Uuid>,
    ) -> RepositoryResult<Option<Uuid>>;
    /// The outcome of an attempt.
    async fn update_send(
        &self,
        id: Uuid,
        provider_document_id: Option<String>,
        status: String,
        errors: Vec<PeppolFinding>,
    ) -> RepositoryResult<()>;
    /// Stores an attempt that failed before it could be handed over.
    async fn record_failed(
        &self,
        invoice_id: Uuid,
        provider: String,
        document_type: String,
        errors: Vec<PeppolFinding>,
        sub: Option<Uuid>,
    ) -> RepositoryResult<()>;
    /// Claims a queued attempt for handing over (status sending); false
    /// when another run has it or it is no longer queued.
    async fn claim_send(&self, id: Uuid) -> RepositoryResult<bool>;
    /// Gives a claimed attempt back (status queued), e.g. when the provider
    /// could not be reached.
    async fn release_send(&self, id: Uuid) -> RepositoryResult<()>;
    /// Attempts left in sending for longer than `minutes` (a run that
    /// stopped) become queued again; returns how many.
    async fn recover_stale_sends(&self, minutes: i32) -> RepositoryResult<u64>;
    /// Attempts of `provider` that are queued or sent.
    async fn open_sends(&self, provider: String) -> RepositoryResult<Vec<PeppolDocument>>;
    async fn is_known(
        &self,
        provider: String,
        provider_document_id: String,
    ) -> RepositoryResult<bool>;
    /// Stores a received document (status received); None when it was
    /// stored before.
    #[allow(clippy::too_many_arguments)]
    async fn insert_received(
        &self,
        provider: String,
        provider_document_id: String,
        sender: Option<String>,
        document_type: String,
        xml: String,
        errors: Vec<PeppolFinding>,
        ubl_total: Option<BigDecimal>,
    ) -> RepositoryResult<Option<Uuid>>;
    async fn get(&self, id: Uuid) -> RepositoryResult<Option<PeppolDocument>>;
    /// Received invoices and credit notes that are not a draft (any more),
    /// oldest first; other kinds of documents are not listed.
    async fn inbox(&self) -> RepositoryResult<Vec<PeppolDocument>>;
    /// Makes the draft purchase invoice, in one transaction.
    async fn import(
        &self,
        id: Uuid,
        draft: ImportDraft,
        sub: Uuid,
    ) -> RepositoryResult<ImportOutcome>;
    async fn import_failed(&self, id: Uuid, reason: String) -> RepositoryResult<()>;
    /// A user to record background work under: the oldest one.
    async fn first_user(&self) -> RepositoryResult<Option<Uuid>>;
}

async fn customer_on(
    conn: &mut PgConnection,
    id: Uuid,
) -> RepositoryResult<Option<PeppolCustomer>> {
    #[derive(FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        customer_type: String,
        vat_number: Option<String>,
        billing_address: Option<Uuid>,
    }
    let Some(row) = sqlx::query_as::<_, Row>(
        "SELECT id, name, customer_type, vat_number, billing_address
         FROM customers WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let address_parts = address_by_id(conn, row.billing_address)
        .await?
        .map(|a| address_parts(&a))
        .unwrap_or(Value::Null);
    Ok(Some(PeppolCustomer {
        id: row.id,
        name: row.name,
        customer_type: row.customer_type,
        vat_number: row.vat_number,
        address_parts,
    }))
}

/// The supplier of a received document: by Peppol identifier, else by VAT
/// number; created when not found.
async fn supplier_on(
    conn: &mut PgConnection,
    draft: &ImportDraft,
    sub: Uuid,
) -> RepositoryResult<(Uuid, Option<Uuid>)> {
    let s = &draft.supplier;
    let found: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, expense_account_id FROM customers
         WHERE deleted_at IS NULL
           AND (($1::TEXT IS NOT NULL AND peppol_id = $1)
                OR upper(regexp_replace(coalesce(vat_number, ''), '[^A-Za-z0-9]', '', 'g'))
                   = ANY($2))
         ORDER BY (peppol_id IS NOT DISTINCT FROM $1) DESC, is_supplier DESC, created_at
         LIMIT 1",
    )
    .bind(&s.peppol_id)
    .bind(&s.vat_numbers)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((id, account)) = found {
        sqlx::query(
            "UPDATE customers SET is_supplier = true,
                 peppol_id = coalesce(peppol_id, $2),
                 on_peppol = CASE WHEN $2::TEXT IS NULL THEN on_peppol ELSE true END
             WHERE id = $1",
        )
        .bind(id)
        .bind(&s.peppol_id)
        .execute(&mut *conn)
        .await?;
        return Ok((id, account));
    }
    // A billing address when the document has a usable one.
    let country_known: bool = match &s.country {
        Some(code) => {
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM countries WHERE code = $1)")
                .bind(code)
                .fetch_one(&mut *conn)
                .await?
        }
        None => false,
    };
    let address_id: Option<Uuid> = match (&s.postal_code, &s.city) {
        (Some(postal_code), Some(city)) if country_known => Some(
            sqlx::query_scalar(
                "INSERT INTO address (type, country_code, postal_code, settlement,
                     name_of_public_space, door, created_by_id)
                 VALUES ('billing', $1, $2, $3, $4, $5, $6) RETURNING id",
            )
            .bind(&s.country)
            .bind(postal_code.chars().take(20).collect::<String>())
            .bind(city.chars().take(255).collect::<String>())
            .bind(
                s.street
                    .as_ref()
                    .map(|v| v.chars().take(255).collect::<String>()),
            )
            .bind(
                s.additional
                    .as_ref()
                    .map(|v| v.chars().take(20).collect::<String>()),
            )
            .bind(sub)
            .fetch_one(&mut *conn)
            .await?,
        ),
        _ => None,
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO customers (name, status, customer_type, created_by_id, billing_address,
             vat_number, is_customer, is_supplier, iban, bic, peppol_id, on_peppol,
             peppol_checked_at)
         VALUES ($1, 'active', 'legal', $2, $3, $4, false, true, $5, $6, $7,
             $7::TEXT IS NOT NULL, CASE WHEN $7::TEXT IS NULL THEN NULL ELSE now() END)
         RETURNING id",
    )
    .bind(s.name.chars().take(255).collect::<String>())
    .bind(sub)
    .bind(address_id)
    .bind(&s.vat_number)
    .bind(&s.iban)
    .bind(&s.bic)
    .bind(&s.peppol_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok((id, None))
}

/// Makes the draft purchase invoice of a received document inside the
/// caller's transaction; the caller commits only on
/// [`ImportOutcome::Imported`] (a problem leaves a supplier it created
/// behind otherwise). Also used by the UBL upload of the data import
/// (`obvia-migration`).
pub async fn import_on(
    conn: &mut PgConnection,
    id: Uuid,
    draft: ImportDraft,
    sub: Uuid,
) -> RepositoryResult<ImportOutcome> {
    // Locked: two runs never import the same document.
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM peppol_documents WHERE id = $1 AND direction = 'in' FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let linked: Option<Uuid> =
        sqlx::query_scalar("SELECT purchase_invoice_id FROM peppol_documents WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    match status.as_deref() {
        None => return Err(sqlx::Error::RowNotFound.into()),
        // Imported and its draft still there; one whose draft was
        // deleted may be imported again.
        Some("imported") if linked.is_some() => return Ok(ImportOutcome::AlreadyImported),
        Some(_) => {}
    }
    let (supplier_id, supplier_account) = supplier_on(&mut *conn, &draft, sub).await?;
    let settings = settings_on(&mut *conn).await?;
    let Some(account) = supplier_account.or(settings.default_expense_account_id) else {
        return Ok(ImportOutcome::Problem(IMPORT_NO_EXPENSE_ACCOUNT.into()));
    };
    let credited: Option<Uuid> = match &draft.credited_number {
        Some(number) if draft.kind == "credit_note" => {
            let found: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM purchase_invoices
                 WHERE supplier_id = $1 AND kind = 'invoice' AND status = 'final'
                   AND supplier_number = $2",
            )
            .bind(supplier_id)
            .bind(number)
            .fetch_optional(&mut *conn)
            .await?;
            match found {
                Some(id) => Some(id),
                None => {
                    return Ok(ImportOutcome::Problem(
                        IMPORT_CREDITED_NOT_FOUND.replace("{0}", number),
                    ));
                }
            }
        }
        _ if draft.kind == "credit_note" => {
            return Ok(ImportOutcome::Problem(
                IMPORT_CREDITED_NOT_FOUND.replace("{0}", "-"),
            ));
        }
        _ => None,
    };
    if let Some(credited) = credited {
        let taxes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT tax_id FROM purchase_invoice_lines WHERE purchase_invoice_id = $1",
        )
        .bind(credited)
        .fetch_all(&mut *conn)
        .await?;
        if draft.lines.iter().any(|l| !taxes.contains(&l.tax_id)) {
            return Ok(ImportOutcome::Problem(IMPORT_CREDIT_TAX.into()));
        }
    }
    let duplicate: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM purchase_invoices
                        WHERE supplier_id = $1 AND kind = $2 AND supplier_number = $3)",
    )
    .bind(supplier_id)
    .bind(&draft.kind)
    .bind(&draft.supplier_number)
    .fetch_one(&mut *conn)
    .await?;
    if duplicate {
        return Ok(ImportOutcome::Problem(
            IMPORT_DUPLICATE.replace("{0}", &draft.supplier_number),
        ));
    }
    // Another currency than the company's: only when it is switched on
    // (the draft then takes the rate of its date at finalizing).
    let company = crate::tenant::document_currency::company_currency(conn).await?;
    if draft.currency_code != company {
        let on = match crate::modules::hooks::currency_rates() {
            Some(rates) => {
                rates.active(conn).await?
                    && rates.currency_active(conn, &draft.currency_code).await?
            }
            None => false,
        };
        if !on {
            return Ok(ImportOutcome::Problem(
                crate::tenant::peppol::build::IMPORT_CURRENCY_OFF
                    .replace("{0}", &draft.currency_code),
            ));
        }
    }
    let purchase_id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date,
             due_date, reverse_charge, notes, credited_invoice_id, created_by_id,
             payment_reference, currency_code)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
    )
    .bind(&draft.kind)
    .bind(supplier_id)
    .bind(&draft.supplier_number)
    .bind(draft.invoice_date)
    .bind(draft.due_date.max(draft.invoice_date))
    .bind(draft.reverse_charge)
    .bind(&draft.notes)
    .bind(credited)
    .bind(sub)
    .bind(&draft.payment_reference)
    .bind(&draft.currency_code)
    .fetch_one(&mut *conn)
    .await?;
    let lines: Vec<PurchaseDraftLine> = draft
        .lines
        .iter()
        .map(|l| PurchaseDraftLine {
            description: l.description.clone(),
            quantity: l.quantity.clone(),
            unit_price: l.unit_price.clone(),
            tax_id: l.tax_id,
            deductible_percent: BigDecimal::from(100),
            expense_account_id: account,
            net: l.net.clone(),
            purchase_order_line_id: None,
            keep_order_link: false,
        })
        .collect();
    insert_lines(&mut *conn, purchase_id, &lines, credited).await?;
    for file in &draft.files {
        sqlx::query(
            "INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name,
                 content_type, size, sha256, data, created_by_id)
             VALUES ($1, $2, $3, $4, encode(sha256($5), 'hex'), $5, $6)",
        )
        .bind(purchase_id)
        .bind(&file.file_name)
        .bind(&file.content_type)
        .bind(i32::try_from(file.data.len())?)
        .bind(&file.data)
        .bind(sub)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query(
        "UPDATE peppol_documents SET status = 'imported', purchase_invoice_id = $2,
             import_error = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(purchase_id)
    .execute(&mut *conn)
    .await?;
    Ok(ImportOutcome::Imported(purchase_id))
}

#[async_trait]
impl PeppolRepository for PgPool {
    async fn settings(&self) -> RepositoryResult<PeppolSettings> {
        Ok(sqlx::query_as::<_, PeppolSettings>(
            "SELECT peppol_enabled as enabled, peppol_provider as provider,
                 peppol_company_ref as company_ref, peppol_verification_url as verification_url,
                 default_expense_account_id
             FROM invoicing_settings ORDER BY id LIMIT 1",
        )
        .fetch_one(self)
        .await?)
    }

    async fn owner(&self) -> RepositoryResult<OwnerFacts> {
        let mut conn = self.acquire().await?;
        let settings = settings_on(&mut conn).await?;
        Ok(OwnerFacts {
            copy: seller_copy(&mut conn, &settings).await?,
        })
    }

    async fn save_company(
        &self,
        provider: String,
        company_ref: String,
        verification_url: Option<String>,
    ) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE invoicing_settings SET peppol_provider = $1, peppol_company_ref = $2,
                 peppol_verification_url = $3, updated_at = now()",
        )
        .bind(provider)
        .bind(company_ref)
        .bind(verification_url)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn customer(&self, id: Uuid) -> RepositoryResult<Option<PeppolCustomer>> {
        let mut conn = self.acquire().await?;
        customer_on(&mut conn, id).await
    }

    async fn save_customer_check(
        &self,
        id: Uuid,
        peppol_id: Option<String>,
        on_peppol: bool,
    ) -> RepositoryResult<CustomerPeppolCheck> {
        Ok(sqlx::query_as::<_, CustomerPeppolCheck>(
            "UPDATE customers SET peppol_id = $2, on_peppol = $3, peppol_checked_at = now()
             WHERE id = $1
             RETURNING on_peppol, peppol_id, peppol_checked_at",
        )
        .bind(id)
        .bind(peppol_id)
        .bind(on_peppol)
        .fetch_one(self)
        .await?)
    }

    async fn taxes(&self) -> RepositoryResult<Vec<TaxFacts>> {
        Ok(sqlx::query_as::<_, TaxFacts>(
            "SELECT id, tax_category as category,
                 CASE WHEN is_rate_applicable THEN rate END as rate,
                 -- The margin scheme (art. 58 par. 4 WBTW): always
                 -- VATEX-EU-F, the Peppol code for second-hand goods.
                 CASE WHEN supply_kind = 'margin' THEN 'VATEX-EU-F'
                      ELSE exemption_reason_code END as exemption_reason_code,
                 legal_text, country_code, is_default,
                 (deleted_at IS NULL AND status = 'active') as usable
             FROM taxes ORDER BY created_at, id",
        )
        .fetch_all(self)
        .await?)
    }

    async fn invoice_date(&self, id: Uuid) -> RepositoryResult<Option<NaiveDate>> {
        Ok(
            sqlx::query_scalar("SELECT invoice_date FROM invoices WHERE id = $1")
                .bind(id)
                .fetch_optional(self)
                .await?,
        )
    }

    async fn customer_address(&self, id: Uuid) -> RepositoryResult<Value> {
        let mut conn = self.acquire().await?;
        let billing: Option<Uuid> =
            sqlx::query_scalar("SELECT billing_address FROM customers WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
                .flatten();
        Ok(address_by_id(&mut conn, billing)
            .await?
            .map(|a| address_parts(&a))
            .unwrap_or(Value::Null))
    }

    async fn start_send(
        &self,
        invoice_id: Uuid,
        provider: String,
        recipient: Option<String>,
        document_type: String,
        xml: String,
        sub: Option<Uuid>,
    ) -> RepositoryResult<Option<Uuid>> {
        // The partial unique index keeps a second live attempt out, also
        // when two requests come at the same time.
        Ok(sqlx::query_scalar(
            "INSERT INTO peppol_documents (direction, document_type, invoice_id, provider,
                 counterparty_id, status, xml, created_by_id)
             VALUES ('out', $2, $1, $3, $4, 'queued', $5, $6)
             ON CONFLICT (invoice_id) WHERE direction = 'out' AND status <> 'failed' DO NOTHING
             RETURNING id",
        )
        .bind(invoice_id)
        .bind(document_type)
        .bind(provider)
        .bind(recipient)
        .bind(xml)
        .bind(sub)
        .fetch_optional(self)
        .await?)
    }

    async fn update_send(
        &self,
        id: Uuid,
        provider_document_id: Option<String>,
        status: String,
        errors: Vec<PeppolFinding>,
    ) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE peppol_documents
             SET provider_document_id = coalesce($2, provider_document_id), status = $3,
                 errors = $4, updated_at = now()
             WHERE id = $1 AND direction = 'out'",
        )
        .bind(id)
        .bind(provider_document_id)
        .bind(status)
        .bind(json!(errors))
        .execute(self)
        .await?;
        Ok(())
    }

    async fn record_failed(
        &self,
        invoice_id: Uuid,
        provider: String,
        document_type: String,
        errors: Vec<PeppolFinding>,
        sub: Option<Uuid>,
    ) -> RepositoryResult<()> {
        sqlx::query(
            "INSERT INTO peppol_documents (direction, document_type, invoice_id, provider,
                 status, xml, errors, created_by_id)
             VALUES ('out', $2, $1, $3, 'failed', '', $4, $5)",
        )
        .bind(invoice_id)
        .bind(document_type)
        .bind(provider)
        .bind(json!(errors))
        .bind(sub)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn claim_send(&self, id: Uuid) -> RepositoryResult<bool> {
        let claimed: Option<Uuid> = sqlx::query_scalar(
            "UPDATE peppol_documents SET status = 'sending', updated_at = now()
             WHERE id = $1 AND direction = 'out' AND status = 'queued'
             RETURNING id",
        )
        .bind(id)
        .fetch_optional(self)
        .await?;
        Ok(claimed.is_some())
    }

    async fn release_send(&self, id: Uuid) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE peppol_documents SET status = 'queued', updated_at = now()
             WHERE id = $1 AND status = 'sending'",
        )
        .bind(id)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn recover_stale_sends(&self, minutes: i32) -> RepositoryResult<u64> {
        Ok(sqlx::query(
            "UPDATE peppol_documents SET status = 'queued', updated_at = now()
             WHERE direction = 'out' AND status = 'sending'
               AND updated_at < now() - make_interval(mins => $1)",
        )
        .bind(minutes)
        .execute(self)
        .await?
        .rows_affected())
    }

    async fn open_sends(&self, provider: String) -> RepositoryResult<Vec<PeppolDocument>> {
        Ok(sqlx::query_as::<_, PeppolDocument>(AssertSqlSafe(format!(
            "SELECT {DOCUMENT_COLUMNS} FROM peppol_documents
             WHERE direction = 'out' AND provider = $1 AND status IN ('queued', 'sent')
             ORDER BY created_at"
        )))
        .bind(provider)
        .fetch_all(self)
        .await?)
    }

    async fn is_known(
        &self,
        provider: String,
        provider_document_id: String,
    ) -> RepositoryResult<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM peppol_documents
                            WHERE provider = $1 AND provider_document_id = $2)",
        )
        .bind(provider)
        .bind(provider_document_id)
        .fetch_one(self)
        .await?)
    }

    async fn insert_received(
        &self,
        provider: String,
        provider_document_id: String,
        sender: Option<String>,
        document_type: String,
        xml: String,
        errors: Vec<PeppolFinding>,
        ubl_total: Option<BigDecimal>,
    ) -> RepositoryResult<Option<Uuid>> {
        Ok(sqlx::query_scalar(
            "INSERT INTO peppol_documents (direction, document_type, provider,
                 provider_document_id, counterparty_id, status, errors, xml, ubl_total)
             VALUES ('in', $1, $2, $3, $4, 'received', $5, $6, $7)
             ON CONFLICT (provider, provider_document_id) DO NOTHING
             RETURNING id",
        )
        .bind(document_type)
        .bind(provider)
        .bind(provider_document_id)
        .bind(sender)
        .bind(json!(errors))
        .bind(xml)
        .bind(ubl_total)
        .fetch_optional(self)
        .await?)
    }

    async fn get(&self, id: Uuid) -> RepositoryResult<Option<PeppolDocument>> {
        Ok(sqlx::query_as::<_, PeppolDocument>(AssertSqlSafe(format!(
            "SELECT {DOCUMENT_COLUMNS} FROM peppol_documents WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(self)
        .await?)
    }

    async fn inbox(&self) -> RepositoryResult<Vec<PeppolDocument>> {
        Ok(sqlx::query_as::<_, PeppolDocument>(AssertSqlSafe(format!(
            "SELECT {DOCUMENT_COLUMNS} FROM peppol_documents
             WHERE direction = 'in' AND document_type <> 'other'
               AND (status = 'received' OR purchase_invoice_id IS NULL)
             ORDER BY created_at, id"
        )))
        .fetch_all(self)
        .await?)
    }

    async fn import(
        &self,
        id: Uuid,
        draft: ImportDraft,
        sub: Uuid,
    ) -> RepositoryResult<ImportOutcome> {
        let mut tx = self.begin().await?;
        let outcome = import_on(&mut tx, id, draft, sub).await?;
        if matches!(outcome, ImportOutcome::Imported(_)) {
            tx.commit().await?;
        }
        Ok(outcome)
    }

    async fn import_failed(&self, id: Uuid, reason: String) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE peppol_documents SET import_error = $2, updated_at = now()
             WHERE id = $1 AND direction = 'in'
               AND (status = 'received' OR purchase_invoice_id IS NULL)",
        )
        .bind(id)
        .bind(reason)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn first_user(&self) -> RepositoryResult<Option<Uuid>> {
        Ok(
            sqlx::query_scalar("SELECT id FROM users ORDER BY created_at, id LIMIT 1")
                .fetch_optional(self)
                .await?,
        )
    }
}
