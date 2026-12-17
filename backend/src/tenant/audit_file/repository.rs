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

//! The books of a fiscal year, or a period of it, as an XAF audit file.

use crate::common::error::RepositoryResult;
use crate::tenant::audit_file::xaf::{
    Account, Address, AuditFile, Company, Journal, Line, Party, Transaction, Vat, VatCode,
    fiscal_year_label, months, period_of,
};
use crate::tenant::purchase_invoices::repository::{lines_on, totals_of};
use crate::tenant::sales::calc::VatLine;
use crate::tenant::sales::model::document_totals;
use crate::tenant::sales::repository::{LineTable, get_lines};
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
#[cfg(test)]
use mockall::automock;
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

/// What to export: a fiscal year, or the dates `from` to `to` of it.
#[derive(Clone, Debug, PartialEq)]
pub struct XafRequest {
    pub fiscal_year_id: Uuid,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// The country of the company (its pack).
    pub country: String,
    pub currency: String,
    pub rgs_version: Option<String>,
    pub software_version: String,
    pub created: NaiveDate,
}

#[derive(Clone, Debug, PartialEq)]
pub enum XafOutcome {
    File(Box<AuditFile>),
    YearNotFound,
    /// The period does not lie within the fiscal year.
    PeriodOutside,
    /// Results of earlier years to carry to equity, and no account for
    /// them (the carried-forward account of the settings, or one with an
    /// RGS code of BEivOre).
    NoResultAccount,
}

#[cfg_attr(test, automock)]
#[async_trait]
pub trait AuditFileRepository: Send + Sync {
    async fn audit_file(&self, request: XafRequest) -> RepositoryResult<XafOutcome>;
}

#[async_trait]
impl AuditFileRepository for PgPool {
    async fn audit_file(&self, request: XafRequest) -> RepositoryResult<XafOutcome> {
        let mut conn = self.acquire().await?;
        audit_file_on(&mut conn, &request).await
    }
}

#[derive(FromRow)]
struct Year {
    start_date: NaiveDate,
    end_date: NaiveDate,
}

#[derive(FromRow)]
struct AddressRow {
    street: Option<String>,
    house_number: Option<String>,
    building: Option<String>,
    settlement: Option<String>,
    postal_code: Option<String>,
    country_code: Option<String>,
}

impl AddressRow {
    fn address(&self) -> Option<Address> {
        let text = |v: &Option<String>| v.clone().filter(|t| !t.trim().is_empty());
        let address = Address {
            street: text(&self.street),
            number: text(&self.house_number),
            number_extension: text(&self.building),
            city: text(&self.settlement),
            postal_code: text(&self.postal_code),
            country: text(&self.country_code),
        };
        (address != Address::default()).then_some(address)
    }
}

const ADDRESS_COLUMNS: &str = "ad.name_of_public_space AS street, ad.house_number, ad.building,
     ad.settlement, ad.postal_code, ad.country_code";

#[derive(FromRow)]
struct OwnerRow {
    name: String,
    vat_number: Option<String>,
    registration_number: Option<String>,
    #[sqlx(flatten)]
    address: AddressRow,
}

#[derive(FromRow)]
struct PartyRow {
    id: Uuid,
    name: String,
    email: Option<String>,
    vat_number: Option<String>,
    registration_number: Option<String>,
    is_customer: bool,
    is_supplier: bool,
    opening: BigDecimal,
    closing: BigDecimal,
    #[sqlx(flatten)]
    address: AddressRow,
}

#[derive(FromRow)]
struct AccountRow {
    code: String,
    name: String,
    reference_code: Option<String>,
}

#[derive(FromRow)]
struct TaxRow {
    id: Uuid,
    rate: Option<BigDecimal>,
    description: String,
    country_code: String,
    tax_category: String,
    pay_account: Option<String>,
}

#[derive(FromRow)]
struct JournalRow {
    id: Uuid,
    code: String,
    name: String,
    journal_type: String,
    account: Option<String>,
}

#[derive(FromRow)]
struct EntryRow {
    id: Uuid,
    journal_id: Uuid,
    number: i32,
    display: String,
    entry_date: NaiveDate,
    description: String,
    user_name: Option<String>,
    invoice_id: Option<Uuid>,
    invoice_kind: Option<String>,
    invoice_number: Option<String>,
    invoice_date: Option<NaiveDate>,
    purchase_id: Option<Uuid>,
    purchase_kind: Option<String>,
    purchase_number: Option<String>,
    supplier_number: Option<String>,
    purchase_date: Option<NaiveDate>,
    reverse_charge: Option<bool>,
}

#[derive(FromRow)]
struct LineRow {
    entry_id: Uuid,
    line_no: i32,
    code: String,
    description: String,
    amount: BigDecimal,
    customer_id: Option<Uuid>,
}

/// A balance sheet account: RGS codes start with B (balance) or W
/// (result); without one, the Dutch classes 0 to 3 are on the balance.
pub fn is_balance(code: &str, rgs: Option<&str>) -> bool {
    match rgs.and_then(|r| r.chars().next()) {
        Some('B') => true,
        Some('W') => false,
        _ => matches!(code.chars().next(), Some('0'..='3')),
    }
}

/// A short VAT code: category and rate (`S21`, `Z0`, `AE`), with the
/// country for a tax of another country; `-2`, `-3` when taken.
fn vat_id(tax: &TaxRow, country: &str, taken: &mut HashSet<String>) -> String {
    let mut id = tax.tax_category.trim().to_uppercase();
    if let Some(rate) = &tax.rate {
        id.push_str(&rate.normalized().to_string());
    }
    if !tax.country_code.eq_ignore_ascii_case(country) {
        id = format!("{id}-{}", tax.country_code.to_uppercase());
    }
    let id: String = id.chars().take(30).collect();
    let mut candidate = id.clone();
    let mut n = 2;
    while !taken.insert(candidate.clone()) {
        candidate = format!("{id}-{n}");
        n += 1;
    }
    candidate
}

/// The VAT of a document per tax, debit positive: what is owed on a sale
/// is a credit, what is claimed on a purchase a debit; credit notes the
/// other way round.
fn document_vat(breakdown: &[VatLine], credit: bool, ids: &BTreeMap<Uuid, String>) -> Vec<Vat> {
    breakdown
        .iter()
        .filter_map(|line| {
            let id = ids.get(&line.tax_id)?;
            let amount = if credit {
                -line.vat.clone()
            } else {
                line.vat.clone()
            };
            Some(Vat {
                id: id.clone(),
                percent: line.rate.clone().unwrap_or_default(),
                amount,
            })
        })
        .collect()
}

fn party_id(id: Uuid) -> String {
    id.simple().to_string()
}

pub async fn audit_file_on(
    conn: &mut PgConnection,
    request: &XafRequest,
) -> RepositoryResult<XafOutcome> {
    let Some(year) = sqlx::query_as::<_, Year>(
        "SELECT start_date, end_date FROM accounting_fiscal_years WHERE id = $1",
    )
    .bind(request.fiscal_year_id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(XafOutcome::YearNotFound);
    };
    let from = request.from.unwrap_or(year.start_date);
    let to = request.to.unwrap_or(year.end_date);
    if from < year.start_date || to > year.end_date || from > to {
        return Ok(XafOutcome::PeriodOutside);
    }
    let periods = months(year.start_date, year.end_date);

    let owner = sqlx::query_as::<_, OwnerRow>(AssertSqlSafe(format!(
        "SELECT o.name, o.vat_number, o.registration_number, {ADDRESS_COLUMNS}
         FROM owner_profile o LEFT JOIN address ad ON ad.id = o.billing_address
         ORDER BY o.created_at LIMIT 1"
    )))
    .fetch_optional(&mut *conn)
    .await?;
    let company = match owner {
        Some(o) => {
            let vat = o
                .vat_number
                .clone()
                .unwrap_or_default()
                .replace([' ', '.'], "");
            let prefix: String = vat.chars().take(2).collect();
            Company {
                commerce_nr: o
                    .registration_number
                    .clone()
                    .filter(|r| !r.trim().is_empty()),
                name: o.name.clone(),
                tax_country: if prefix.len() == 2 && prefix.chars().all(|c| c.is_ascii_alphabetic())
                {
                    prefix.to_uppercase()
                } else {
                    request.country.clone()
                },
                tax_id: vat,
                address: o.address.address(),
            }
        }
        None => Company {
            tax_country: request.country.clone(),
            ..Default::default()
        },
    };

    // Balances by the rule of the annual accounts: before the start, or an
    // opening balance from earlier software; never the opening entries of
    // the year-end closing, which repeat the balances.
    let parties = sqlx::query_as::<_, PartyRow>(AssertSqlSafe(format!(
        "SELECT c.id, c.name, c.email, c.vat_number, c.registration_number, c.is_customer,
             c.is_supplier,
             coalesce(sum(m.amount) FILTER (WHERE m.entry_date < $1 OR m.kind = 'opening_balance'), 0)
                 ::NUMERIC(15, 2) AS opening,
             coalesce(sum(m.amount), 0)::NUMERIC(15, 2) AS closing,
             {ADDRESS_COLUMNS}
         FROM customers c
         LEFT JOIN address ad ON ad.id = c.billing_address
         LEFT JOIN (SELECT l.customer_id, l.debit - l.credit AS amount, e.entry_date, e.kind
                    FROM accounting_entry_lines l
                    JOIN accounting_entries e ON e.id = l.entry_id
                    WHERE e.status = 'posted' AND e.entry_date <= $2
                      AND e.kind IS DISTINCT FROM 'opening') m ON m.customer_id = c.id
         GROUP BY c.id, ad.id
         HAVING c.deleted_at IS NULL OR count(m.customer_id) > 0
         ORDER BY c.name, c.id"
    )))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|p| {
        let vat = p.vat_number.clone().filter(|v| !v.trim().is_empty());
        let prefix = vat
            .as_deref()
            .map(|v| v.trim().chars().take(2).collect::<String>())
            .filter(|c| c.chars().all(|ch| ch.is_ascii_alphabetic()));
        Party {
            id: party_id(p.id),
            name: p.name.clone(),
            email: p.email.clone().filter(|e| !e.trim().is_empty()),
            commerce_nr: p.registration_number.clone().filter(|r| !r.trim().is_empty()),
            tax_country: prefix,
            tax_id: vat,
            kind: match (p.is_customer, p.is_supplier) {
                (true, true) => "B",
                (false, true) => "S",
                _ => "C",
            },
            opening: p.opening.clone(),
            closing: p.closing.clone(),
            address: p.address.address(),
        }
    })
    .collect();

    let accounts = sqlx::query_as::<_, AccountRow>(
        "SELECT a.code, a.name, a.reference_code FROM accounting_accounts a
         WHERE a.allows_posting
            OR EXISTS (SELECT 1 FROM accounting_entry_lines l WHERE l.account_id = a.id)
         ORDER BY a.code",
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|a| Account {
        balance: is_balance(&a.code, a.reference_code.as_deref()),
        id: a.code,
        name: a.name,
        rgs: a.reference_code.filter(|r| !r.trim().is_empty()),
    })
    .collect();

    let (vat_account, deductible_account): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT va.code, da.code FROM invoicing_settings s
         LEFT JOIN accounting_accounts va ON va.id = s.vat_account_id
         LEFT JOIN accounting_accounts da ON da.id = s.deductible_vat_account_id
         LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default();
    let taxes = sqlx::query_as::<_, TaxRow>(
        "SELECT t.id, t.rate, t.description, t.country_code, t.tax_category, a.code AS pay_account
         FROM taxes t LEFT JOIN accounting_accounts a ON a.id = t.account_id
         WHERE t.deleted_at IS NULL
            OR EXISTS (SELECT 1 FROM invoice_lines l WHERE l.tax_id = t.id)
            OR EXISTS (SELECT 1 FROM purchase_invoice_lines l WHERE l.tax_id = t.id)
         ORDER BY t.country_code, t.tax_category, t.rate DESC NULLS LAST, t.id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut taken = HashSet::new();
    let mut tax_ids = BTreeMap::new();
    let mut vat_codes = Vec::new();
    for tax in &taxes {
        let id = vat_id(tax, &request.country, &mut taken);
        tax_ids.insert(tax.id, id.clone());
        vat_codes.push(VatCode {
            id,
            name: tax.description.clone(),
            to_pay: tax.pay_account.clone().or_else(|| vat_account.clone()),
            to_claim: deductible_account.clone(),
        });
    }

    // The opening balance of the period: balance sheet accounts with all
    // they had before it (or an opening balance from earlier software),
    // result accounts only with what this fiscal year had before it. The
    // results of earlier years go to equity, on the result line.
    let rows = sqlx::query_as::<_, (String, Option<String>, BigDecimal, BigDecimal)>(
        "SELECT a.code, a.reference_code,
             coalesce(sum(l.debit - l.credit) FILTER (WHERE e.entry_date >= $3), 0)
                 ::NUMERIC(15, 2),
             coalesce(sum(l.debit - l.credit) FILTER (WHERE e.entry_date < $3), 0)
                 ::NUMERIC(15, 2)
         FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         JOIN accounting_accounts a ON a.id = l.account_id
         WHERE e.status = 'posted' AND e.entry_date <= $2
           AND e.kind IS DISTINCT FROM 'opening'
           AND (e.entry_date < $1 OR e.kind = 'opening_balance')
         GROUP BY a.code, a.reference_code
         ORDER BY a.code",
    )
    .bind(from)
    .bind(to)
    .bind(year.start_date)
    .fetch_all(&mut *conn)
    .await?;
    let mut opening: Vec<(String, BigDecimal)> = Vec::new();
    let mut earlier_results = BigDecimal::zero();
    for (code, rgs, this_year, before) in rows {
        if is_balance(&code, rgs.as_deref()) {
            opening.push((code, this_year + before));
        } else {
            opening.push((code, this_year));
            earlier_results += before;
        }
    }
    if !earlier_results.is_zero() {
        let account: Option<String> = sqlx::query_scalar(
            "SELECT coalesce(
                 (SELECT a.code FROM invoicing_settings s
                  JOIN accounting_accounts a ON a.id = s.carried_forward_account_id LIMIT 1),
                 (SELECT code FROM accounting_accounts WHERE reference_code LIKE 'BEivOre%'
                  ORDER BY code LIMIT 1))",
        )
        .fetch_one(&mut *conn)
        .await?;
        let Some(account) = account else {
            return Ok(XafOutcome::NoResultAccount);
        };
        match opening.iter_mut().find(|(code, _)| *code == account) {
            Some((_, amount)) => *amount += &earlier_results,
            None => {
                opening.push((account, earlier_results));
                opening.sort_by(|a, b| a.0.cmp(&b.0));
            }
        }
    }

    let journals = sqlx::query_as::<_, JournalRow>(
        "SELECT j.id, j.code, j.name, j.journal_type, a.code AS account
         FROM accounting_journals j LEFT JOIN accounting_accounts a ON a.id = j.account_id
         ORDER BY j.code",
    )
    .fetch_all(&mut *conn)
    .await?;
    let entries = sqlx::query_as::<_, EntryRow>(
        "SELECT e.id, e.journal_id, e.number,
             j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, 5, '0') AS display,
             e.entry_date, e.description,
             nullif(trim(coalesce(u.first_name, '') || ' ' || coalesce(u.last_name, '')), '')
                 AS user_name,
             i.id AS invoice_id, i.kind AS invoice_kind,
             i.year || '/' || lpad(i.number::TEXT, 5, '0') AS invoice_number,
             i.invoice_date,
             p.id AS purchase_id, p.kind AS purchase_kind,
             j.code || '/' || p.year || '/' || lpad(p.number::TEXT, 5, '0') AS purchase_number,
             p.supplier_number, p.invoice_date AS purchase_date, p.reverse_charge
         FROM accounting_entries e
         JOIN accounting_journals j ON j.id = e.journal_id
         JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
         LEFT JOIN users u ON u.id = e.posted_by_id
         LEFT JOIN invoices i ON i.journal_entry_id = e.id
         LEFT JOIN purchase_invoices p ON p.journal_entry_id = e.id
         WHERE e.status = 'posted' AND e.fiscal_year_id = $1
           AND e.entry_date BETWEEN $2 AND $3
           AND e.kind IS DISTINCT FROM 'opening'
           AND e.kind IS DISTINCT FROM 'opening_balance'
         ORDER BY j.code, e.number",
    )
    .bind(request.fiscal_year_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let entry_ids: Vec<Uuid> = entries.iter().map(|e| e.id).collect();
    let mut lines: BTreeMap<Uuid, Vec<LineRow>> = BTreeMap::new();
    for line in sqlx::query_as::<_, LineRow>(
        "SELECT l.entry_id, l.line_no, a.code, l.description,
             (l.debit - l.credit)::NUMERIC(15, 2) AS amount, l.customer_id
         FROM accounting_entry_lines l JOIN accounting_accounts a ON a.id = l.account_id
         WHERE l.entry_id = ANY($1)
         ORDER BY l.entry_id, l.line_no",
    )
    .bind(&entry_ids)
    .fetch_all(&mut *conn)
    .await?
    {
        lines.entry(line.entry_id).or_default().push(line);
    }

    let mut transactions: BTreeMap<Uuid, Vec<Transaction>> = BTreeMap::new();
    for entry in &entries {
        let (doc_ref, invoice, eff_date, vat) = if let Some(id) = entry.invoice_id {
            let rows = get_lines(conn, LineTable::Invoice, id).await?;
            let credit = entry.invoice_kind.as_deref() != Some("credit_note");
            let number = entry
                .invoice_number
                .clone()
                .unwrap_or_else(|| entry.display.clone());
            (
                number.clone(),
                Some(number),
                entry.invoice_date.unwrap_or(entry.entry_date),
                document_vat(&document_totals(&rows).breakdown, credit, &tax_ids),
            )
        } else if let Some(id) = entry.purchase_id {
            let rows = lines_on(conn, id).await?;
            let totals = totals_of(&rows, entry.reverse_charge.unwrap_or(false));
            let credit = entry.purchase_kind.as_deref() == Some("credit_note");
            let number = entry
                .purchase_number
                .clone()
                .unwrap_or_else(|| entry.display.clone());
            let invoice = entry
                .supplier_number
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| number.clone());
            (
                number,
                Some(invoice),
                entry.purchase_date.unwrap_or(entry.entry_date),
                document_vat(&totals.vat.breakdown, credit, &tax_ids),
            )
        } else {
            (entry.display.clone(), None, entry.entry_date, Vec::new())
        };
        let rows = lines.remove(&entry.id).unwrap_or_default();
        // The VAT of a document goes with the line of the customer or
        // supplier (the first line when there is none).
        let vat_line = rows
            .iter()
            .position(|l| l.customer_id.is_some())
            .unwrap_or(0);
        let mut vat = Some(vat).filter(|v| !v.is_empty());
        let lines = rows
            .iter()
            .enumerate()
            .map(|(index, l)| Line {
                nr: l.line_no.to_string(),
                account: l.code.clone(),
                doc_ref: doc_ref.clone(),
                eff_date,
                description: if l.description.trim().is_empty() {
                    entry.description.clone()
                } else {
                    l.description.clone()
                },
                amount: l.amount.clone(),
                party: l.customer_id.map(party_id),
                invoice: l.customer_id.and(invoice.clone()),
                vat: if index == vat_line {
                    vat.take().unwrap_or_default()
                } else {
                    Vec::new()
                },
            })
            .collect();
        transactions
            .entry(entry.journal_id)
            .or_default()
            .push(Transaction {
                nr: entry.number.to_string(),
                description: entry.description.clone(),
                period: period_of(&periods, entry.entry_date),
                date: entry.entry_date,
                user: entry.user_name.clone(),
                lines,
            });
    }
    let journals = journals
        .into_iter()
        .map(|j| {
            let kind = match j.journal_type.as_str() {
                "sale" => "S",
                "purchase" => "P",
                "financial" => "B",
                _ => "M",
            };
            Journal {
                id: j.code,
                name: j.name,
                kind: Some(kind),
                offset_account: if kind == "B" { j.account } else { None },
                transactions: transactions.remove(&j.id).unwrap_or_default(),
            }
        })
        .collect();

    Ok(XafOutcome::File(Box::new(AuditFile {
        fiscal_year: fiscal_year_label(year.start_date, year.end_date),
        start: year.start_date,
        end: year.end_date,
        currency: request.currency.clone(),
        created: request.created,
        software_version: request.software_version.clone(),
        rgs_version: request.rgs_version.clone(),
        company,
        parties,
        accounts,
        vat_codes,
        periods,
        opening: opening
            .into_iter()
            .filter(|(_, amount)| !amount.is_zero())
            .collect(),
        journals,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_balance_or_result() {
        assert!(is_balance("1300", Some("BVorDebHad")));
        assert!(!is_balance("1300", Some("WOmzNop")));
        assert!(is_balance("0100", None));
        assert!(!is_balance("8000", None));
        assert!(!is_balance("4000", Some("")));
    }

    #[test]
    fn test_vat_ids() {
        let tax = |category: &str, rate: Option<&str>, country: &str| TaxRow {
            id: Uuid::now_v7(),
            rate: rate.map(|r| r.parse().unwrap()),
            description: String::new(),
            country_code: country.into(),
            tax_category: category.into(),
            pay_account: None,
        };
        let mut taken = HashSet::new();
        assert_eq!(
            vat_id(&tax("S", Some("21.00"), "NL"), "NL", &mut taken),
            "S21"
        );
        assert_eq!(
            vat_id(&tax("S", Some("9.00"), "NL"), "NL", &mut taken),
            "S9"
        );
        assert_eq!(vat_id(&tax("AE", None, "NL"), "NL", &mut taken), "AE");
        assert_eq!(
            vat_id(&tax("S", Some("21"), "NL"), "NL", &mut taken),
            "S21-2"
        );
        assert_eq!(
            vat_id(&tax("S", Some("21"), "BE"), "NL", &mut taken),
            "S21-BE"
        );
    }

    #[test]
    fn test_document_vat_directions() {
        let tax = Uuid::now_v7();
        let ids = BTreeMap::from([(tax, "S21".to_string())]);
        let breakdown = vec![VatLine {
            tax_id: tax,
            rate: Some("21".parse().unwrap()),
            base: "100".parse().unwrap(),
            vat: "21".parse().unwrap(),
        }];
        let sale = document_vat(&breakdown, true, &ids);
        assert_eq!(sale[0].amount, "-21".parse::<BigDecimal>().unwrap());
        let purchase = document_vat(&breakdown, false, &ids);
        assert_eq!(purchase[0].amount, "21".parse::<BigDecimal>().unwrap());
        assert!(document_vat(&breakdown, true, &BTreeMap::new()).is_empty());
    }
}
