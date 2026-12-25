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

//! UBL 2.1 invoices and credit notes (Peppol BIS Billing 3.0) as draft
//! purchase invoices: the same way as a document received over Peppol.
//! Each file is kept as a received document of provider `upload` (its
//! sha256 as the document id, so the same file is never imported twice),
//! read by the Peppol reader, turned into lines with the company's taxes
//! and imported by the Peppol repository: the supplier is found by its
//! Peppol id or VAT number, or created; the XML and its embedded files
//! are attached to the draft.

use super::{Ctx, Done, Importer, Outcome, Problem, Row, db_problem, fill};
use crate::messages::{UBL_ALREADY, UBL_TOTALS};
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use obvia::tenant::peppol::build::{TaxFacts, import_lines};
use obvia::tenant::peppol::engine::IMPORT_UNREADABLE;
use obvia::tenant::peppol::engine::import_draft;
use obvia::tenant::peppol::model::{ImportOutcome, PeppolDocument};
use obvia::tenant::peppol::repository::import_on;
use obvia::tenant::peppol::ubl_read::read;
use obvia::tenant::peppol::ubl_write::UblKind;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

/// The provider of documents brought in by the data import.
pub const PROVIDER: &str = "upload";

pub struct Ubl {
    taxes: Vec<TaxFacts>,
    own_country: String,
}

impl Ubl {
    pub async fn new(conn: &mut PgConnection) -> Result<Self, Problem> {
        let taxes = sqlx::query_as::<_, TaxFacts>(
            "SELECT id, tax_category as category,
                 CASE WHEN is_rate_applicable THEN rate END as rate,
                 CASE WHEN supply_kind = 'margin' THEN 'VATEX-EU-F'
                      ELSE exemption_reason_code END as exemption_reason_code,
                 legal_text, country_code, is_default,
                 (deleted_at IS NULL AND status = 'active') as usable
             FROM taxes ORDER BY created_at, id",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db_problem)?;
        let own_country = obvia::countries::company_country(conn)
            .await
            .map_err(db_problem)?
            .unwrap_or_else(|| "BE".into());
        Ok(Ubl { taxes, own_country })
    }
}

/// The payable amount of a draft purchase invoice, as the purchase
/// invoice screen compares it with the UBL.
async fn payable(conn: &mut PgConnection, id: Uuid) -> sqlx::Result<BigDecimal> {
    sqlx::query_scalar(
        "SELECT CASE WHEN p.reverse_charge THEN t.total_net ELSE (t.total_net + t.total_vat)::NUMERIC(15, 2) END
         FROM purchase_invoices p
         CROSS JOIN LATERAL (
             SELECT coalesce(sum(g.base), 0)::NUMERIC(15, 2) as total_net,
                    coalesce(sum(g.vat), 0)::NUMERIC(15, 2) as total_vat
             FROM (SELECT sum(l.net) as base, round(sum(l.net) * coalesce(l.vat_rate, 0) / 100, 2) as vat
                   FROM purchase_invoice_lines l WHERE l.purchase_invoice_id = p.id
                   GROUP BY l.tax_id, l.vat_rate) g) t
         WHERE p.id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
}

#[async_trait]
impl Importer for Ubl {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>> {
        let file = row.text("file").unwrap_or_default().to_string();
        let xml = row.values.get("xml").cloned().unwrap_or_default();
        let doc = read(&xml).map_err(|e| {
            vec![
                Problem::error(Some("file"), fill(IMPORT_UNREADABLE, &[&e.to_string()]))
                    .with_value(&file),
            ]
        })?;
        let digest = crate::handler::hex(&Sha256::digest(xml.as_bytes()));
        let document_type = if doc.kind == UblKind::CreditNote {
            "credit_note"
        } else {
            "invoice"
        };
        let existing: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, purchase_invoice_id FROM peppol_documents
             WHERE direction = 'in' AND provider = $1 AND provider_document_id = $2",
        )
        .bind(PROVIDER)
        .bind(&digest)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| vec![db_problem(e)])?;
        let id = match existing {
            Some((_, Some(_))) => {
                return Ok(Done { outcome: Outcome::Unchanged, warnings: vec![Problem::warning(Some("file"), UBL_ALREADY).with_value(&file)] });
            }
            Some((id, None)) => id,
            None => sqlx::query_scalar(
                "INSERT INTO peppol_documents (direction, document_type, provider, provider_document_id,
                     status, xml, ubl_total, created_by_id)
                 VALUES ('in', $1, $2, $3, 'received', $4, $5, $6) RETURNING id",
            )
            .bind(document_type)
            .bind(PROVIDER)
            .bind(&digest)
            .bind(&xml)
            .bind(&doc.payable)
            .bind(ctx.user)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| vec![db_problem(e)])?,
        };
        let lines = import_lines(&doc, &self.taxes, &self.own_country)
            .map_err(|reason| vec![Problem::error(Some("file"), reason).with_value(&file)])?;
        let stored = PeppolDocument {
            id,
            direction: "in".into(),
            document_type: document_type.into(),
            invoice_id: None,
            purchase_invoice_id: None,
            provider: PROVIDER.into(),
            provider_document_id: Some(digest),
            counterparty_id: None,
            status: "received".into(),
            errors: serde_json::json!([]),
            import_error: None,
            xml: xml.clone(),
            created_at: chrono::Utc::now(),
        };
        let draft = import_draft(&doc, &stored, lines);
        let purchase = match import_on(conn, id, draft, ctx.user)
            .await
            .map_err(|e| vec![db_problem(e)])?
        {
            ImportOutcome::Imported(purchase) => purchase,
            ImportOutcome::AlreadyImported => return Ok(Done::from(Outcome::Unchanged)),
            ImportOutcome::Problem(reason) => {
                return Err(vec![Problem::error(Some("file"), reason).with_value(&file)]);
            }
        };
        let total = payable(conn, purchase)
            .await
            .map_err(|e| vec![db_problem(e)])?;
        let mut done = Done::from(Outcome::Created);
        if total != doc.payable {
            // As on the purchase invoice screen: shown, to correct the
            // draft before it is finalized.
            done.warnings.push(
                Problem::warning(
                    Some("file"),
                    fill(UBL_TOTALS, &[&(&total - &doc.payable).to_plain_string()]),
                )
                .with_value(&doc.number),
            );
        }
        Ok(done)
    }
}
