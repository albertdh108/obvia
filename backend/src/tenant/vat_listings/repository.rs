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
use crate::tenant::vat_listings::model::{ClientListingRow, IntraListingRow};
use crate::tenant::vat_return::pack::{Pack, form_grid, party_country};
use crate::tenant::vat_return::period::{declarant_on, file_period};
use crate::tenant::vat_return::record::pack_on;
use crate::tenant::vat_return::xml::{
    self, IntraClient, ListedClient, XmlError, amount, be_vat_digits,
};
use crate::tenant::vat_returns::model::XmlFile;
use crate::tenant::vat_returns::repository::XmlOutcome;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
#[cfg(test)]
use mockall::automock;
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

#[cfg_attr(test, automock)]
#[async_trait]
pub trait VatListingsRepository: Send + Sync {
    /// None: the company's country has no listings here.
    async fn clients(&self, year: i32) -> RepositoryResult<Option<Vec<ClientListingRow>>>;
    async fn clients_xml(&self, year: i32) -> RepositoryResult<XmlOutcome>;
    async fn intra(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> RepositoryResult<Option<Vec<IntraListingRow>>>;
    async fn intra_xml(&self, start: NaiveDate, end: NaiveDate) -> RepositoryResult<XmlOutcome>;
}

/// Sum per customer and stored grid of the sales documents posted in the
/// period: (customer, name, VAT number, address country, grid, amount).
type CustomerGrid = (
    Uuid,
    String,
    Option<String>,
    Option<String>,
    String,
    BigDecimal,
);

async fn sales_grids(
    conn: &mut PgConnection,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<Vec<CustomerGrid>> {
    Ok(sqlx::query_as::<_, CustomerGrid>(
        "SELECT l.customer_id, c.name, c.vat_number, a.country_code, g.grid, sum(g.amount)
         FROM accounting_line_vat_grids g
         JOIN accounting_entry_lines l ON l.id = g.line_id
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN invoices i ON i.journal_entry_id = e.id
         JOIN customers c ON c.id = l.customer_id
         LEFT JOIN address a ON a.id = c.billing_address
         WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
         GROUP BY l.customer_id, c.name, c.vat_number, a.country_code, g.grid",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *conn)
    .await?)
}

/// The client listing of a calendar year: customers with a Belgian VAT
/// number and a turnover of more than the threshold (250 euro).
pub async fn clients_on(
    conn: &mut PgConnection,
    pack: &Pack,
    year: i32,
) -> RepositoryResult<Vec<ClientListingRow>> {
    let (Some(start), Some(end)) = (
        NaiveDate::from_ymd_opt(year, 1, 1),
        NaiveDate::from_ymd_opt(year, 12, 31),
    ) else {
        return Ok(Vec::new());
    };
    let form = &pack.form;
    let in_list = |list: &[String], grid: &str| list.iter().any(|g| g == form_grid(grid));
    let mut per: BTreeMap<Uuid, (String, String, BigDecimal, BigDecimal)> = BTreeMap::new();
    for (customer, name, vat_number, _, grid, value) in sales_grids(conn, start, end).await? {
        let Some(digits) = vat_number.as_deref().and_then(be_vat_digits) else {
            continue;
        };
        let entry = per.entry(customer).or_insert_with(|| {
            (
                name,
                format!("BE{digits}"),
                BigDecimal::zero(),
                BigDecimal::zero(),
            )
        });
        if in_list(&form.client_listing_base, &grid) {
            entry.2 += &value;
        } else if in_list(&form.client_listing_credit, &grid) {
            entry.2 -= &value;
        } else if in_list(&form.client_listing_vat, &grid) {
            entry.3 += &value;
        } else if in_list(&form.client_listing_credit_vat, &grid) {
            entry.3 -= &value;
        }
    }
    let threshold = BigDecimal::from_str(&form.client_listing_threshold).unwrap_or_default();
    let mut rows: Vec<ClientListingRow> = per
        .into_iter()
        .filter(|(_, (_, _, turnover, _))| turnover > &threshold)
        .map(
            |(customer_id, (name, vat_number, turnover, vat))| ClientListingRow {
                customer_id,
                name,
                vat_number,
                turnover: amount(&turnover),
                vat: amount(&vat),
            },
        )
        .collect();
    rows.sort_by(|a, b| a.vat_number.cmp(&b.vat_number));
    Ok(rows)
}

/// The intra-Community listing of a period: per customer and code, the
/// supplies minus the credit notes of the period; zero sums are left out.
pub async fn intra_on(
    conn: &mut PgConnection,
    pack: &Pack,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<Vec<IntraListingRow>> {
    let form = &pack.form;
    let mut per: BTreeMap<(Uuid, String), (String, String, BigDecimal)> = BTreeMap::new();
    for (customer, name, vat_number, country, grid, value) in sales_grids(conn, start, end).await? {
        let Some(code) = form.intra_listing.get(&grid) else {
            continue;
        };
        let signed = if form.intra_listing_credit.contains(&grid) {
            -value
        } else {
            value
        };
        let number: String = vat_number
            .as_deref()
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_uppercase();
        let display = match party_country(Some(&number), country.as_deref()) {
            Some(prefix) if !number.is_empty() && !number.starts_with(&prefix) => {
                format!("{prefix}{number}")
            }
            _ => number,
        };
        let entry = per
            .entry((customer, code.clone()))
            .or_insert_with(|| (name, display, BigDecimal::zero()));
        entry.2 += &signed;
    }
    let mut rows: Vec<IntraListingRow> = per
        .into_iter()
        .filter(|(_, (_, _, sum))| !sum.is_zero())
        .map(
            |((customer_id, code), (name, vat_number, sum))| IntraListingRow {
                customer_id,
                name,
                vat_number,
                code,
                amount: amount(&sum),
            },
        )
        .collect();
    rows.sort_by(|a, b| (&a.vat_number, &a.code).cmp(&(&b.vat_number, &b.code)));
    Ok(rows)
}

fn decimal(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).unwrap_or_default()
}

#[async_trait]
impl VatListingsRepository for PgPool {
    async fn clients(&self, year: i32) -> RepositoryResult<Option<Vec<ClientListingRow>>> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn).await? else {
            return Ok(None);
        };
        Ok(Some(clients_on(&mut conn, pack, year).await?))
    }

    async fn clients_xml(&self, year: i32) -> RepositoryResult<XmlOutcome> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn).await? else {
            return Ok(XmlOutcome::NoPack);
        };
        let rows = clients_on(&mut conn, pack, year).await?;
        let clients: Vec<ListedClient> = rows
            .iter()
            .map(|r| ListedClient {
                vat_number: r.vat_number.trim_start_matches("BE").to_string(),
                turnover: decimal(&r.turnover),
                vat: decimal(&r.vat),
            })
            .collect();
        let declarant = declarant_on(&mut conn).await?;
        Ok(match xml::client_listing(&declarant, year, &clients) {
            Ok(content) => XmlOutcome::File(XmlFile {
                file_name: format!("klantenlisting-{year}.xml"),
                content,
            }),
            Err(e) => XmlOutcome::Xml(e),
        })
    }

    async fn intra(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> RepositoryResult<Option<Vec<IntraListingRow>>> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn).await? else {
            return Ok(None);
        };
        Ok(Some(intra_on(&mut conn, pack, start, end).await?))
    }

    async fn intra_xml(&self, start: NaiveDate, end: NaiveDate) -> RepositoryResult<XmlOutcome> {
        let mut conn = self.acquire().await?;
        let Some(pack) = pack_on(&mut conn).await? else {
            return Ok(XmlOutcome::NoPack);
        };
        let Some(period) = file_period(start, end) else {
            return Ok(XmlOutcome::Xml(XmlError::Period));
        };
        let rows = intra_on(&mut conn, pack, start, end).await?;
        let mut clients = Vec::with_capacity(rows.len());
        for r in &rows {
            let letters: String = r.vat_number.chars().take(2).collect();
            if r.vat_number.len() < 3 || !letters.chars().all(|c| c.is_ascii_uppercase()) {
                return Ok(XmlOutcome::Xml(XmlError::ClientVat));
            }
            clients.push(IntraClient {
                country: letters,
                vat_number: r.vat_number[2..].to_string(),
                code: r.code.clone(),
                amount: decimal(&r.amount),
            });
        }
        let declarant = declarant_on(&mut conn).await?;
        let name = match period {
            xml::Period::Quarter(q, y) => format!("intracommunautaire-opgave-{y}-Q{q}.xml"),
            xml::Period::Month(m, y) => format!("intracommunautaire-opgave-{y}-{m:02}.xml"),
        };
        Ok(match xml::intra_listing(&declarant, period, &clients) {
            Ok(content) => XmlOutcome::File(XmlFile {
                file_name: name,
                content,
            }),
            Err(e) => XmlOutcome::Xml(e),
        })
    }
}
