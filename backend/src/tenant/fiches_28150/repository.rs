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
use crate::tenant::fiches_28150::model::{Beneficiary, BeneficiaryData};
use crate::tenant::fiches_28150::rules::{
    BeneficiaryFacts, Contact, Debtor, FicheAddress, PurchaseDoc, mask_national_number,
};
use crate::tenant::sales::document::address_by_id;
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

/// Saving the 281.50 data of a contact.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveOutcome {
    Saved(Box<Beneficiary>),
    NotFound,
    /// Only suppliers get a fiche.
    NotSupplier,
}

/// Everything the report of a year is computed from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportData {
    pub debtor: Debtor,
    pub contact: Contact,
    pub beneficiaries: Vec<BeneficiaryFacts>,
    pub docs: Vec<PurchaseDoc>,
    /// Per document, the net per box.
    pub box_nets: HashMap<Uuid, Vec<(String, BigDecimal)>>,
    /// Per document, the bank allocations dated in the year.
    pub paid: HashMap<Uuid, BigDecimal>,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait Fiches28150Repository: Send + Sync {
    /// None: no such contact. The national register number only with
    /// `full` (the edit form); otherwise masked.
    async fn beneficiary(
        &self,
        customer_id: Uuid,
        full: bool,
    ) -> RepositoryResult<Option<Beneficiary>>;
    /// Sets (Some) or unsets (None) the 281.50 flag of a supplier.
    async fn save_beneficiary(
        &self,
        customer_id: Uuid,
        data: Option<BeneficiaryData>,
        user_id: Uuid,
    ) -> RepositoryResult<SaveOutcome>;
    async fn report_data(&self, year: i32, user_id: Uuid) -> RepositoryResult<ReportData>;
}

#[derive(FromRow)]
struct BeneficiaryRow {
    customer_id: Uuid,
    is_supplier: bool,
    is_beneficiary: bool,
    customer_type: String,
    first_name: Option<String>,
    last_name: Option<String>,
    national_number: Option<String>,
    birth_date: Option<NaiveDate>,
    birth_place: Option<String>,
    profession: Option<String>,
    updated_at: Option<DateTime<Utc>>,
}

pub async fn beneficiary_on(
    conn: &mut PgConnection,
    customer_id: Uuid,
    full: bool,
) -> RepositoryResult<Option<Beneficiary>> {
    let row = sqlx::query_as::<_, BeneficiaryRow>(
        "SELECT c.id as customer_id, c.is_supplier, b.customer_id IS NOT NULL as is_beneficiary,
             c.customer_type, b.first_name, b.last_name, b.national_number, b.birth_date,
             b.birth_place, b.profession, b.updated_at
         FROM customers c
         LEFT JOIN fiche_28150_beneficiaries b ON b.customer_id = c.id
         WHERE c.id = $1 AND c.deleted_at IS NULL",
    )
    .bind(customer_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(|r| Beneficiary {
        customer_id: r.customer_id,
        is_supplier: r.is_supplier,
        is_beneficiary: r.is_beneficiary,
        customer_type: r.customer_type,
        first_name: r.first_name.unwrap_or_default(),
        last_name: r.last_name.unwrap_or_default(),
        national_number_masked: r.national_number.as_deref().map(mask_national_number),
        national_number: r.national_number.filter(|_| full),
        birth_date: r.birth_date,
        birth_place: r.birth_place.unwrap_or_default(),
        profession: r.profession.unwrap_or_default(),
        updated_at: r.updated_at,
    }))
}

async fn save_on(
    conn: &mut PgConnection,
    customer_id: Uuid,
    data: Option<BeneficiaryData>,
    user_id: Uuid,
) -> RepositoryResult<SaveOutcome> {
    let contact: Option<(bool, String)> = sqlx::query_as(
        "SELECT is_supplier, customer_type FROM customers
         WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(customer_id)
    .fetch_optional(&mut *conn)
    .await?;
    let natural = match (&contact, &data) {
        (None, _) => return Ok(SaveOutcome::NotFound),
        (Some((false, _)), Some(_)) => return Ok(SaveOutcome::NotSupplier),
        (Some((_, kind)), _) => kind == "natural",
    };
    // Only a natural person keeps personal data.
    let data = data.map(|data| {
        if natural {
            data
        } else {
            BeneficiaryData {
                profession: data.profession,
                ..BeneficiaryData::default()
            }
        }
    });
    match data {
        None => {
            sqlx::query("DELETE FROM fiche_28150_beneficiaries WHERE customer_id = $1")
                .bind(customer_id)
                .execute(&mut *conn)
                .await?;
        }
        Some(data) => {
            sqlx::query(
                "INSERT INTO fiche_28150_beneficiaries
                     (customer_id, first_name, last_name, national_number, birth_date,
                      birth_place, profession, created_by_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (customer_id) DO UPDATE SET
                     first_name = EXCLUDED.first_name, last_name = EXCLUDED.last_name,
                     national_number = EXCLUDED.national_number,
                     birth_date = EXCLUDED.birth_date, birth_place = EXCLUDED.birth_place,
                     profession = EXCLUDED.profession, updated_at = now()",
            )
            .bind(customer_id)
            .bind(&data.first_name)
            .bind(&data.last_name)
            .bind(&data.national_number)
            .bind(data.birth_date)
            .bind(&data.birth_place)
            .bind(&data.profession)
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(beneficiary_on(conn, customer_id, true)
        .await?
        .map_or(SaveOutcome::NotFound, |b| SaveOutcome::Saved(Box::new(b))))
}

async fn fiche_address(
    conn: &mut PgConnection,
    id: Option<Uuid>,
) -> RepositoryResult<Option<FicheAddress>> {
    Ok(address_by_id(conn, id)
        .await?
        .filter(|a| a.deleted_at.is_none())
        .map(|a| FicheAddress::from_address(&a)))
}

pub async fn report_data_on(
    conn: &mut PgConnection,
    year: i32,
    user_id: Uuid,
) -> RepositoryResult<ReportData> {
    let (Some(start), Some(end)) = (
        NaiveDate::from_ymd_opt(year, 1, 1),
        NaiveDate::from_ymd_opt(year, 12, 31),
    ) else {
        return Ok(ReportData::default());
    };

    #[derive(FromRow)]
    struct Owner {
        name: String,
        vat_number: Option<String>,
        billing_address: Option<Uuid>,
    }
    let owner = sqlx::query_as::<_, Owner>(
        "SELECT name, vat_number, billing_address FROM owner_profile ORDER BY id LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    let debtor = match owner {
        Some(owner) => Debtor {
            address: fiche_address(conn, owner.billing_address).await?,
            name: owner.name,
            vat_number: owner.vat_number,
        },
        None => Debtor::default(),
    };

    #[derive(FromRow)]
    struct User {
        first_name: Option<String>,
        last_name: Option<String>,
        email: String,
        phone: Option<String>,
    }
    let contact = sqlx::query_as::<_, User>(
        "SELECT first_name, last_name, email, phone FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?
    .map(|u| Contact {
        first_name: u.first_name.unwrap_or_default(),
        last_name: u.last_name.unwrap_or_default(),
        email: u.email,
        phone: u.phone.unwrap_or_default(),
        language: String::new(),
    })
    .unwrap_or_default();

    #[derive(FromRow)]
    struct Facts {
        customer_id: Uuid,
        name: String,
        customer_type: String,
        vat_number: Option<String>,
        billing_address: Option<Uuid>,
        first_name: String,
        last_name: String,
        national_number: Option<String>,
        birth_date: Option<NaiveDate>,
        birth_place: String,
        profession: String,
    }
    let facts = sqlx::query_as::<_, Facts>(
        "SELECT c.id as customer_id, c.name, c.customer_type, c.vat_number, c.billing_address,
             b.first_name, b.last_name, b.national_number, b.birth_date, b.birth_place,
             b.profession
         FROM fiche_28150_beneficiaries b
         JOIN customers c ON c.id = b.customer_id
         ORDER BY lower(c.name), c.id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut beneficiaries = Vec::with_capacity(facts.len());
    for f in facts {
        beneficiaries.push(BeneficiaryFacts {
            address: fiche_address(conn, f.billing_address).await?,
            customer_id: f.customer_id,
            name: f.name,
            customer_type: f.customer_type,
            vat_number: f.vat_number.filter(|v| !v.trim().is_empty()),
            first_name: f.first_name,
            last_name: f.last_name,
            national_number: f.national_number,
            birth_date: f.birth_date,
            birth_place: f.birth_place,
            profession: f.profession,
        });
    }

    // The final documents of the beneficiaries whose invoice (with its
    // credit notes) got a payment or refund dated in the year.
    #[derive(FromRow)]
    struct Doc {
        id: Uuid,
        group_id: Uuid,
        supplier_id: Uuid,
        is_credit_note: bool,
        amount: BigDecimal,
        vat_number: Option<String>,
        under_vat_rules: bool,
    }
    let docs: Vec<PurchaseDoc> = sqlx::query_as::<_, Doc>(
        "WITH paid_groups AS (
             SELECT DISTINCT coalesce(p.credited_invoice_id, p.id) as group_id
             FROM bank_allocations a
             JOIN purchase_invoices p ON p.id = a.purchase_invoice_id
             JOIN bank_statement_lines bl ON bl.id = a.line_id
             JOIN bank_statements s ON s.id = bl.statement_id
             WHERE s.status = 'posted' AND bl.entry_date BETWEEN $1 AND $2
         )
         SELECT p.id, coalesce(p.credited_invoice_id, p.id) as group_id, p.supplier_id,
             p.kind = 'credit_note' as is_credit_note,
             CASE WHEN p.reverse_charge THEN p.total_net ELSE p.total END as amount,
             nullif(btrim(p.supplier ->> 'vat_number'), '') as vat_number,
             (p.reverse_charge OR EXISTS (
                 SELECT 1 FROM purchase_invoice_lines l
                 WHERE l.purchase_invoice_id = p.id AND l.vat_rate > 0)) as under_vat_rules
         FROM purchase_invoices p
         JOIN fiche_28150_beneficiaries b ON b.customer_id = p.supplier_id
         WHERE p.status = 'final' AND p.invoice_date <= $2
           AND coalesce(p.credited_invoice_id, p.id) IN (SELECT group_id FROM paid_groups)
         ORDER BY p.id",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|d| PurchaseDoc {
        id: d.id,
        group_id: d.group_id,
        supplier_id: d.supplier_id,
        is_credit_note: d.is_credit_note,
        amount: d.amount,
        vat_number: d.vat_number,
        under_vat_rules: d.under_vat_rules,
    })
    .collect();
    let ids: Vec<Uuid> = docs.iter().map(|d| d.id).collect();

    let mut box_nets: HashMap<Uuid, Vec<(String, BigDecimal)>> = HashMap::new();
    let nets: Vec<(Uuid, String, BigDecimal)> = sqlx::query_as(
        "SELECT l.purchase_invoice_id, a.fiche_28150_box, sum(l.net)
         FROM purchase_invoice_lines l
         JOIN accounting_accounts a ON a.id = l.expense_account_id
         WHERE a.fiche_28150_box IS NOT NULL AND l.purchase_invoice_id = ANY($1)
         GROUP BY l.purchase_invoice_id, a.fiche_28150_box",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for (id, code, net) in nets {
        box_nets.entry(id).or_default().push((code, net));
    }

    let paid: HashMap<Uuid, BigDecimal> = sqlx::query_as::<_, (Uuid, BigDecimal)>(
        "SELECT a.purchase_invoice_id, sum(a.amount)
         FROM bank_allocations a
         JOIN bank_statement_lines bl ON bl.id = a.line_id
         JOIN bank_statements s ON s.id = bl.statement_id
         WHERE s.status = 'posted' AND bl.entry_date BETWEEN $1 AND $2
           AND a.purchase_invoice_id = ANY($3)
         GROUP BY a.purchase_invoice_id",
    )
    .bind(start)
    .bind(end)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();

    Ok(ReportData {
        debtor,
        contact,
        beneficiaries,
        docs,
        box_nets,
        paid,
    })
}

#[async_trait]
impl Fiches28150Repository for PgPool {
    async fn beneficiary(
        &self,
        customer_id: Uuid,
        full: bool,
    ) -> RepositoryResult<Option<Beneficiary>> {
        let mut conn = self.acquire().await?;
        beneficiary_on(&mut conn, customer_id, full).await
    }

    async fn save_beneficiary(
        &self,
        customer_id: Uuid,
        data: Option<BeneficiaryData>,
        user_id: Uuid,
    ) -> RepositoryResult<SaveOutcome> {
        let mut tx = self.begin().await?;
        let outcome = save_on(&mut tx, customer_id, data, user_id).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    async fn report_data(&self, year: i32, user_id: Uuid) -> RepositoryResult<ReportData> {
        let mut tx = self.begin().await?;
        let data = report_data_on(&mut tx, year, user_id).await?;
        tx.commit().await?;
        Ok(data)
    }
}
