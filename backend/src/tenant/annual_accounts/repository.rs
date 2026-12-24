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
use crate::tenant::annual_accounts::dto::{CheckedCompany, CheckedSave};
use crate::tenant::annual_accounts::figures::{AccountTotal, Books};
use crate::tenant::annual_accounts::model::{FiscalYearRef, PreviousYear, StoredAccount, YearData};
use crate::tenant::annual_accounts::xbrl::{CompanyData, Officer, PreviousFiling};
use crate::tenant::fiches_28150::rules::{FicheAddress, enterprise_number};
use crate::tenant::sales::document::address_by_id;
use async_trait::async_trait;
use chrono::{Days, NaiveDate};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::BTreeMap;
use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait AnnualAccountsRepository: Send + Sync {
    /// The company and its officers as they are now.
    async fn company(&self) -> RepositoryResult<(CompanyData, Vec<Officer>)>;
    async fn save_company(&self, company: CheckedCompany) -> RepositoryResult<()>;
    /// `None` when the fiscal year does not exist.
    async fn year_data(&self, fiscal_year_id: Uuid) -> RepositoryResult<Option<YearData>>;
    /// Saves the annual account and copies the company data into it.
    /// `false` when the fiscal year does not exist.
    async fn save(&self, input: CheckedSave, sub: Uuid) -> RepositoryResult<bool>;
    /// Keeps (or with `None` forgets) what was read from last year's file.
    async fn save_previous_filing(
        &self,
        fiscal_year_id: Uuid,
        model: String,
        filing: Option<(String, PreviousFiling)>,
        sub: Uuid,
    ) -> RepositoryResult<bool>;
}

#[derive(FromRow)]
struct Owner {
    name: String,
    vat_number: Option<String>,
    email: String,
    website: Option<String>,
    billing_address: Option<Uuid>,
}

#[derive(FromRow)]
struct LegalData {
    legal_form: String,
    court: String,
    last_deed_date: Option<NaiveDate>,
}

#[derive(FromRow)]
struct OfficerRow {
    kind: String,
    name: String,
    first_name: String,
    enterprise_number: String,
    function: String,
    mandate_start: Option<NaiveDate>,
    mandate_end: Option<NaiveDate>,
    street: String,
    number: String,
    r#box: String,
    postal_code: String,
    city: String,
    country: String,
}

pub async fn company_on(conn: &mut PgConnection) -> RepositoryResult<(CompanyData, Vec<Officer>)> {
    let owner = sqlx::query_as::<_, Owner>(
        "SELECT name, vat_number, email, website, billing_address
         FROM owner_profile ORDER BY id LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    let legal = sqlx::query_as::<_, LegalData>(
        "SELECT legal_form, court, last_deed_date FROM company_legal_data WHERE id = 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    let mut company = CompanyData::default();
    if let Some(owner) = owner {
        let address = address_by_id(conn, owner.billing_address)
            .await?
            .filter(|a| a.deleted_at.is_none())
            .map(|a| FicheAddress::from_address(&a))
            .unwrap_or_default();
        company = CompanyData {
            name: owner.name,
            enterprise_number: enterprise_number(owner.vat_number.as_deref())
                .unwrap_or_default()
                .chars()
                .filter(char::is_ascii_digit)
                .collect(),
            email: owner.email,
            website: owner.website.unwrap_or_default(),
            street: address.street,
            number: address.number,
            r#box: address.box_number,
            postal_code: address.postal_code,
            city: address.city,
            country: if address.country_code.is_empty() {
                "BE".into()
            } else {
                address.country_code
            },
            ..CompanyData::default()
        };
    }
    if let Some(legal) = legal {
        company.legal_form = legal.legal_form;
        company.court = legal.court;
        company.last_deed_date = legal.last_deed_date;
    }
    let officers = sqlx::query_as::<_, OfficerRow>(
        "SELECT kind, name, first_name, enterprise_number, function, mandate_start,
                mandate_end, street, number, box, postal_code, city, country
         FROM company_officers ORDER BY position, created_at",
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| Officer {
        kind: r.kind,
        name: r.name,
        first_name: r.first_name,
        enterprise_number: r.enterprise_number,
        function: r.function,
        mandate_start: r.mandate_start,
        mandate_end: r.mandate_end,
        street: r.street,
        number: r.number,
        r#box: r.r#box,
        postal_code: r.postal_code,
        city: r.city,
        country: r.country,
    })
    .collect();
    Ok((company, officers))
}

/// The account totals of a year: balance at the start (with an opening
/// balance from earlier software), debits and credits of the year. Opening
/// entries of the year-end closing repeat the balances and are left out.
pub async fn books_on(conn: &mut PgConnection, year: &FiscalYearRef) -> RepositoryResult<Books> {
    let accounts = sqlx::query_as::<_, AccountTotal>(
        "SELECT a.code, a.name,
                coalesce(sum(l.debit - l.credit)
                         FILTER (WHERE e.entry_date < $1 OR e.kind = 'opening_balance'), 0)
                    ::NUMERIC(15, 2) AS before,
                coalesce(sum(l.debit)
                         FILTER (WHERE e.entry_date >= $1
                                 AND e.kind IS DISTINCT FROM 'opening_balance'), 0)
                    ::NUMERIC(15, 2) AS debit,
                coalesce(sum(l.credit)
                         FILTER (WHERE e.entry_date >= $1
                                 AND e.kind IS DISTINCT FROM 'opening_balance'), 0)
                    ::NUMERIC(15, 2) AS credit
         FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE e.status = 'posted' AND e.entry_date <= $2
           AND e.kind IS DISTINCT FROM 'opening'
         GROUP BY a.code, a.name
         ORDER BY a.code",
    )
    .bind(year.start_date)
    .bind(year.end_date)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Books {
        accounts,
        closed: year.closed(),
    })
}

async fn fiscal_year(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<Option<FiscalYearRef>> {
    Ok(sqlx::query_as::<_, FiscalYearRef>(
        "SELECT id, name, start_date, end_date, status FROM accounting_fiscal_years WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?)
}

const STORED: &str =
    "SELECT id, model, meeting_date, no_employees, manual_current, manual_previous,
        previous_filing, previous_filing_name, previous_start, previous_end,
        previous_identical, company, officers, updated_at
 FROM annual_accounts WHERE fiscal_year_id = $1";

pub async fn year_data_on(
    conn: &mut PgConnection,
    fiscal_year_id: Uuid,
) -> RepositoryResult<Option<YearData>> {
    let Some(year) = fiscal_year(conn, fiscal_year_id).await? else {
        return Ok(None);
    };
    let books = books_on(conn, &year).await?;
    let stored = sqlx::query_as::<_, StoredAccount>(STORED)
        .bind(fiscal_year_id)
        .fetch_optional(&mut *conn)
        .await?;
    let mut previous = None;
    if let Some(day_before) = year.start_date.checked_sub_days(Days::new(1)) {
        let prev_year = sqlx::query_as::<_, FiscalYearRef>(
            "SELECT y.id, y.name, y.start_date, y.end_date, y.status
             FROM accounting_fiscal_years y
             WHERE y.end_date = $1
               AND EXISTS (SELECT 1 FROM accounting_entries e
                           WHERE e.status = 'posted' AND e.entry_date BETWEEN y.start_date AND y.end_date
                             AND e.kind IS DISTINCT FROM 'opening')",
        )
        .bind(day_before)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(prev_year) = prev_year {
            let prev_books = books_on(conn, &prev_year).await?;
            let manual: Option<Json<BTreeMap<String, String>>> = sqlx::query_scalar(
                "SELECT manual_current FROM annual_accounts WHERE fiscal_year_id = $1",
            )
            .bind(prev_year.id)
            .fetch_optional(&mut *conn)
            .await?;
            previous = Some(PreviousYear {
                year: prev_year,
                books: prev_books,
                manual: manual.map(|m| m.0).unwrap_or_default(),
            });
        }
    }
    let (company, officers) = company_on(conn).await?;
    Ok(Some(YearData {
        year,
        books,
        previous,
        stored,
        company,
        officers,
    }))
}

#[async_trait]
impl AnnualAccountsRepository for PgPool {
    async fn company(&self) -> RepositoryResult<(CompanyData, Vec<Officer>)> {
        let mut conn = self.acquire().await?;
        company_on(&mut conn).await
    }

    async fn save_company(&self, input: CheckedCompany) -> RepositoryResult<()> {
        let officers = &input.officers;
        let mut tx = self.begin().await?;
        sqlx::query(
            "INSERT INTO company_legal_data (id, legal_form, court, last_deed_date, updated_at)
             VALUES (1, $1, $2, $3, now())
             ON CONFLICT (id) DO UPDATE
                 SET legal_form = $1, court = $2, last_deed_date = $3, updated_at = now()",
        )
        .bind(&input.legal_form)
        .bind(&input.court)
        .bind(input.last_deed_date)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM company_officers")
            .execute(&mut *tx)
            .await?;
        for (i, o) in officers.iter().enumerate() {
            sqlx::query(
                "INSERT INTO company_officers
                     (position, kind, name, first_name, enterprise_number, function,
                      mandate_start, mandate_end, street, number, box, postal_code, city, country)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(i as i32)
            .bind(&o.kind)
            .bind(&o.name)
            .bind(&o.first_name)
            .bind(&o.enterprise_number)
            .bind(&o.function)
            .bind(o.mandate_start)
            .bind(o.mandate_end)
            .bind(&o.street)
            .bind(&o.number)
            .bind(&o.r#box)
            .bind(&o.postal_code)
            .bind(&o.city)
            .bind(&o.country)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn year_data(&self, fiscal_year_id: Uuid) -> RepositoryResult<Option<YearData>> {
        let mut conn = self.acquire().await?;
        year_data_on(&mut conn, fiscal_year_id).await
    }

    async fn save(&self, input: CheckedSave, sub: Uuid) -> RepositoryResult<bool> {
        let mut tx = self.begin().await?;
        if fiscal_year(&mut tx, input.fiscal_year_id).await?.is_none() {
            return Ok(false);
        }
        let (company, officers) = company_on(&mut tx).await?;
        sqlx::query(
            "INSERT INTO annual_accounts
                 (fiscal_year_id, model, meeting_date, no_employees, manual_current,
                  manual_previous, company, officers, created_by_id, previous_start,
                  previous_end, previous_identical)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (fiscal_year_id) DO UPDATE SET
                 model = $2, meeting_date = $3, no_employees = $4, manual_current = $5,
                 manual_previous = $6, company = $7, officers = $8, previous_start = $10,
                 previous_end = $11, previous_identical = $12, updated_at = now()",
        )
        .bind(input.fiscal_year_id)
        .bind(input.model.code())
        .bind(input.meeting_date)
        .bind(input.no_employees)
        .bind(Json(&input.current))
        .bind(Json(&input.previous))
        .bind(Json(&company))
        .bind(Json(&officers))
        .bind(sub)
        .bind(input.previous_start)
        .bind(input.previous_end)
        .bind(input.previous_identical)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn save_previous_filing(
        &self,
        fiscal_year_id: Uuid,
        model: String,
        filing: Option<(String, PreviousFiling)>,
        sub: Uuid,
    ) -> RepositoryResult<bool> {
        let mut tx = self.begin().await?;
        if fiscal_year(&mut tx, fiscal_year_id).await?.is_none() {
            return Ok(false);
        }
        let (company, officers) = company_on(&mut tx).await?;
        let (name, filing) = match filing {
            Some((name, filing)) => (Some(name), Some(Json(filing))),
            None => (None, None),
        };
        sqlx::query(
            "INSERT INTO annual_accounts
                 (fiscal_year_id, model, previous_filing, previous_filing_name, company,
                  officers, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (fiscal_year_id) DO UPDATE SET
                 previous_filing = $3, previous_filing_name = $4, updated_at = now()",
        )
        .bind(fiscal_year_id)
        .bind(&model)
        .bind(filing)
        .bind(name)
        .bind(Json(&company))
        .bind(Json(&officers))
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }
}
