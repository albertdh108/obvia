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

use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::invoicing_settings::model::InvoicingSettings;
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryLineInput, JournalEntryUserInput,
};
use crate::tenant::journal_entries::model::JournalEntry;
use crate::tenant::journal_entries::repository::{insert_lines, number_and_post};
use crate::tenant::vat_return::pack::{CreditNotes, Filing, Pack, ReturnTotals};
use crate::tenant::vat_return::period::{
    declarant_on, file_period, grid_sums, period_end, period_start_of,
};
use crate::tenant::vat_return::record::{
    ENTRIES_WITHOUT_GRIDS, NO_GRIDS, has_vat_return, pack_on, regrade_period,
};
use crate::tenant::vat_return::xml::{self, XmlError, amount};
use crate::tenant::vat_returns::dto::EDITABLE_GRIDS;
use crate::tenant::vat_returns::model::{
    GridLine, VatReturnRow, VatReturnView, WholeEurosView, XmlFile,
};
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
#[cfg(test)]
use mockall::automock;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub enum CreateOutcome {
    Created(Uuid),
    /// The company's country has no VAT return here.
    NoPack,
    /// Not the first day of a month or quarter (per the settings).
    BadStart,
    /// The company is under the small business exemption (the Dutch KOR).
    SmallBusiness,
    /// Returns follow each other: only the period after the last one.
    NotNext,
    Exists,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateOutcome {
    Updated,
    Changed,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CloseOutcome {
    Closed,
    Changed,
    AlreadyClosed,
    EarlierOpen,
    NoPack,
    /// The company is under the small business exemption (the Dutch KOR).
    SmallBusiness,
    SettlementAccounts,
    /// A typed-in VAT grid the settlement books has no account (the pack's
    /// `manual_vat_accounts`, by code, is missing from the chart).
    ManualGridAccount(String),
    NoJournal,
    NoFiscalYear,
    /// Posted sales or purchase entries of the period have no grids (a tax
    /// the pack cannot map).
    EntriesWithoutGrids(u64),
    Xml(XmlError),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeleteOutcome {
    Deleted,
    Closed,
    /// Only the last return can go (returns follow each other).
    NotLast,
}

#[derive(Clone, Debug, PartialEq)]
pub enum XmlOutcome {
    File(XmlFile),
    NoPack,
    Xml(XmlError),
    /// The data of named customers must be corrected first (messages
    /// already translated).
    Invalid(Vec<String>),
}

#[cfg_attr(test, automock)]
#[async_trait]
pub trait VatReturnsRepository: Send + Sync {
    async fn list(&self) -> RepositoryResult<Vec<VatReturnView>>;
    async fn get(&self, id: Uuid) -> RepositoryResult<VatReturnView>;
    async fn create(&self, start: Option<NaiveDate>, sub: Uuid) -> RepositoryResult<CreateOutcome>;
    async fn update_manual(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        manual: BTreeMap<String, String>,
    ) -> RepositoryResult<UpdateOutcome>;
    async fn close(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<CloseOutcome>;
    async fn lines(&self, id: Uuid, grid: String) -> RepositoryResult<Vec<GridLine>>;
    /// The posted sales and purchase entries of the period without grids.
    async fn without_grids(&self, id: Uuid) -> RepositoryResult<Vec<GridLine>>;
    async fn xml(&self, id: Uuid) -> RepositoryResult<XmlOutcome>;
    async fn delete(&self, id: Uuid) -> RepositoryResult<DeleteOutcome>;
}

const ROW_SELECT: &str = "SELECT r.id, r.period_start, r.period_end, r.status, r.grids,
        r.manual_grids, r.settlement_entry_id,
        CASE WHEN e.number IS NULL THEN NULL
             ELSE j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, 5, '0') END
            as settlement_entry_display_number,
        r.closed_at, r.created_at, r.updated_at
    FROM vat_returns r
    LEFT JOIN accounting_entries e ON e.id = r.settlement_entry_id
    LEFT JOIN accounting_journals j ON j.id = e.journal_id
    LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id";

fn decimal_map(value: &Value) -> BTreeMap<String, BigDecimal> {
    value
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| {
                    let text = v.as_str()?;
                    Some((k.clone(), BigDecimal::from_str(text).ok()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The manual grids after an update: the editable grids (Belgium 61 and
/// 62) and every grid the update names are as entered, an empty one
/// removed (a form with a layout sends each of its grids, empty ones as
/// ""); every other stored grid is kept (grid 91 of an older return, no
/// longer editable, is not lost).
fn merge_manual(stored: &Value, entered: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut merged: BTreeMap<String, String> = stored
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| {
                    !EDITABLE_GRIDS.contains(&k.as_str()) && !entered.contains_key(k.as_str())
                })
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    merged.extend(entered.into_iter().filter(|(_, v)| !v.is_empty()));
    merged
}

fn text_map(grids: &BTreeMap<String, BigDecimal>) -> BTreeMap<String, String> {
    grids.iter().map(|(k, v)| (k.clone(), amount(v))).collect()
}

/// A typed-in VAT grid the settlement entry books (not one of
/// `not_booked`): its account (the pack's `manual_vat_accounts`, found by
/// code; `None`: missing) and whether it is due (else deductible).
struct ManualBooking {
    code: String,
    account: Option<Uuid>,
    due: bool,
}

async fn manual_bookings_on(
    conn: &mut PgConnection,
    pack: &Pack,
) -> RepositoryResult<Vec<ManualBooking>> {
    let accounts = crate::countries::setup::of_country(&pack.country)
        .map(|s| s.manual_vat_accounts.clone())
        .unwrap_or_default();
    let mut bookings = Vec::new();
    for code in &pack.form.manual {
        let due = pack.form.due.contains(code);
        if pack.form.not_booked.contains(code) || !(due || pack.form.deductible.contains(code)) {
            continue;
        }
        let account = match accounts.get(code) {
            Some(account_code) => {
                sqlx::query_scalar("SELECT id FROM accounting_accounts WHERE code = $1")
                    .bind(account_code)
                    .fetch_optional(&mut *conn)
                    .await?
            }
            None => None,
        };
        bookings.push(ManualBooking {
            code: code.clone(),
            account,
            due,
        });
    }
    Ok(bookings)
}

/// The VAT accounts the settlement entry clears: the accounts of the tax
/// rates and the VAT accounts of the settings, not the settlement accounts
/// and not the accounts of typed-in grids (`manual`: booked with the
/// amount of the grid).
async fn vat_accounts_on(
    conn: &mut PgConnection,
    settings: &InvoicingSettings,
    manual: &[Uuid],
) -> RepositoryResult<Vec<Uuid>> {
    let mut accounts: Vec<Uuid> =
        sqlx::query_scalar("SELECT DISTINCT account_id FROM taxes WHERE account_id IS NOT NULL")
            .fetch_all(&mut *conn)
            .await?;
    accounts.extend(settings.vat_account_id);
    accounts.extend(settings.deductible_vat_account_id);
    accounts.retain(|a| {
        Some(*a) != settings.vat_settlement_payable_account_id
            && Some(*a) != settings.vat_settlement_recoverable_account_id
            && !manual.contains(a)
    });
    accounts.sort();
    accounts.dedup();
    Ok(accounts)
}

/// What the books say is owed for the period: the credit balance of the
/// VAT accounts, those of the typed-in grids included, up to the period end
/// (negative: to recover), leaving out the return's own settlement entry.
async fn ledger_due_on(
    conn: &mut PgConnection,
    pack: &Pack,
    row: &VatReturnRow,
) -> RepositoryResult<BigDecimal> {
    let settings = settings_on(conn).await?;
    let manual: Vec<Uuid> = manual_bookings_on(conn, pack)
        .await?
        .iter()
        .filter_map(|b| b.account)
        .collect();
    let mut accounts = vat_accounts_on(conn, &settings, &manual).await?;
    accounts.extend(manual);
    let net: Option<BigDecimal> = sqlx::query_scalar(
        "SELECT sum(l.credit - l.debit) FROM accounting_entry_lines l
         JOIN accounting_entries e ON e.id = l.entry_id
         WHERE e.status = 'posted' AND e.entry_date <= $1 AND l.account_id = ANY($2)
           AND e.id IS DISTINCT FROM $3 AND e.kind IS DISTINCT FROM 'opening'",
    )
    .bind(row.period_end)
    .bind(&accounts)
    .bind(row.settlement_entry_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(net.unwrap_or_default())
}

async fn count_without_grids(conn: &mut PgConnection, row: &VatReturnRow) -> RepositoryResult<i64> {
    if row.status == "closed" {
        return Ok(0);
    }
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM ({ENTRIES_WITHOUT_GRIDS}) x"
    )))
    .bind(Some(row.period_start))
    .bind(Some(row.period_end))
    .fetch_one(&mut *conn)
    .await?)
}

/// The sums of a return: frozen when closed, live otherwise.
async fn totals_on(
    conn: &mut PgConnection,
    pack: &Pack,
    row: &VatReturnRow,
) -> RepositoryResult<ReturnTotals> {
    let manual = decimal_map(&row.manual_grids);
    let computed = if row.status == "closed" {
        decimal_map(&row.grids)
    } else {
        grid_sums(conn, row.period_start, row.period_end).await?
    };
    Ok(pack.totals(&computed, &manual))
}

/// The grids a return is shown with: the company's pack, or the Belgian
/// grids of its period when the pack has none (as before the packs), so a
/// return stays viewable.
async fn view_pack(conn: &mut PgConnection, row: &VatReturnRow) -> RepositoryResult<&'static Pack> {
    crate::countries::pack_for(conn)
        .await?
        .vat_return(row.period_start)
        .or_else(|| crate::countries::be::vat_return_pack(row.period_start))
        .ok_or(RepositoryError::VatRule(NO_GRIDS))
}

async fn view_on(conn: &mut PgConnection, row: VatReturnRow) -> RepositoryResult<VatReturnView> {
    let pack = view_pack(conn, &row).await?;
    let totals = totals_on(conn, pack, &row).await?;
    // The balance of the return without the manual grids the settlement
    // entry does not book (Belgium: 61 and 62): positive is to pay.
    let manual = decimal_map(&row.manual_grids);
    let not_booked = |codes: &[String]| -> BigDecimal {
        codes
            .iter()
            .filter(|c| pack.form.not_booked.contains(c))
            .filter_map(|c| manual.get(c))
            .fold(BigDecimal::zero(), |s, v| s + v)
    };
    let return_due = (&totals.due - not_booked(&pack.form.due))
        - (&totals.deductible - not_booked(&pack.form.deductible));
    let ledger_due = ledger_due_on(conn, pack, &row).await?;
    let entries_without_grids = count_without_grids(conn, &row).await?;
    let grid = |code: &str| {
        totals
            .grids
            .get(code)
            .map(amount)
            .unwrap_or_else(|| "0.00".into())
    };
    Ok(VatReturnView {
        id: row.id,
        period_start: row.period_start,
        period_end: row.period_end,
        total_due: grid(&pack.form.balance_due),
        total_refund: grid(&pack.form.balance_recoverable),
        total_xx: amount(&totals.due),
        total_yy: amount(&totals.deductible),
        ledger_balance: amount(&ledger_due),
        return_balance: amount(&return_due),
        balance_difference: amount(&(&ledger_due - &return_due)),
        entries_without_grids,
        country: pack.country.clone(),
        filing: match pack.filing {
            Filing::None => "none",
            Filing::Intervat => "intervat",
        }
        .to_string(),
        manual_codes: pack.form.manual.clone(),
        signed_manual: pack.credit_notes == CreditNotes::Negative,
        layout: pack.form.layout.clone(),
        whole_euros: pack.whole_euros(&totals).map(|w| WholeEurosView {
            grids: w
                .grids
                .iter()
                .map(|(k, v)| (k.clone(), v.to_plain_string()))
                .collect(),
            due: w.due.to_plain_string(),
            deductible: w.deductible.to_plain_string(),
            balance: w.balance.to_plain_string(),
        }),
        grids: text_map(&totals.grids),
        manual_grids: text_map(&decimal_map(&row.manual_grids)),
        status: row.status,
        settlement_entry_id: row.settlement_entry_id,
        settlement_entry_display_number: row.settlement_entry_display_number,
        closed_at: row.closed_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

async fn row_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<VatReturnRow> {
    Ok(
        sqlx::query_as::<_, VatReturnRow>(sqlx::AssertSqlSafe(format!(
            "{ROW_SELECT} WHERE r.id = $1"
        )))
        .bind(id)
        .fetch_one(&mut *conn)
        .await?,
    )
}

fn file_name(start: NaiveDate, end: NaiveDate, prefix: &str) -> String {
    match file_period(start, end) {
        Some(xml::Period::Quarter(q, y)) => format!("{prefix}-{y}-Q{q}.xml"),
        Some(xml::Period::Month(m, y)) => format!("{prefix}-{y}-{m:02}.xml"),
        None => format!("{prefix}-{start}.xml"),
    }
}

/// The client listing of the year is empty (for "nihil" on the last
/// return of the year).
async fn no_listed_clients(conn: &mut PgConnection, year: i32) -> RepositoryResult<bool> {
    let pack = pack_on(
        conn,
        crate::tenant::vat_listings::repository::year_start(year),
    )
    .await?;
    let Some(pack) = pack else {
        return Ok(true);
    };
    Ok(
        crate::tenant::vat_listings::repository::clients_on(conn, pack, year)
            .await?
            .is_empty(),
    )
}

/// The XML of the return with these sums.
async fn xml_on(
    conn: &mut PgConnection,
    pack: &Pack,
    row: &VatReturnRow,
    totals: &ReturnTotals,
) -> RepositoryResult<Result<String, XmlError>> {
    if pack.filing != Filing::Intervat {
        return Ok(Err(XmlError::NoFiling));
    }
    let declarant = declarant_on(conn).await?;
    let Some(period) = file_period(row.period_start, row.period_end) else {
        return Ok(Err(XmlError::Period));
    };
    let nihil = row.period_end.month() == 12
        && row.period_end.day() == 31
        && no_listed_clients(conn, row.period_end.year()).await?;
    Ok(xml::vat_return(
        &declarant,
        period,
        &totals.grids,
        &pack.form.xml_grids,
        nihil,
    ))
}

#[async_trait]
impl VatReturnsRepository for PgPool {
    async fn list(&self) -> RepositoryResult<Vec<VatReturnView>> {
        let mut conn = self.acquire().await?;
        let rows = sqlx::query_as::<_, VatReturnRow>(sqlx::AssertSqlSafe(format!(
            "{ROW_SELECT} ORDER BY r.period_start DESC"
        )))
        .fetch_all(&mut *conn)
        .await?;
        let mut views = Vec::with_capacity(rows.len());
        for row in rows {
            views.push(view_on(&mut conn, row).await?);
        }
        Ok(views)
    }

    async fn get(&self, id: Uuid) -> RepositoryResult<VatReturnView> {
        let mut tx = self.begin().await?;
        let row = row_on(&mut tx, id).await?;
        // Entries left without grids (a tax fixed since) get another try.
        if row.status == "draft" {
            regrade_period(&mut tx, row.period_start, row.period_end).await?;
        }
        let view = view_on(&mut tx, row).await?;
        tx.commit().await?;
        Ok(view)
    }

    async fn create(&self, start: Option<NaiveDate>, sub: Uuid) -> RepositoryResult<CreateOutcome> {
        let mut tx = self.begin().await?;
        if !has_vat_return(&mut tx).await? {
            return Ok(CreateOutcome::NoPack);
        }
        // One creation at a time: the settings row is the lock.
        let quarterly: bool = sqlx::query_scalar(
            "SELECT vat_period = 'quarter' FROM invoicing_settings ORDER BY id LIMIT 1 FOR UPDATE",
        )
        .fetch_one(&mut *tx)
        .await?;
        let last: Option<NaiveDate> = sqlx::query_scalar("SELECT max(period_end) FROM vat_returns")
            .fetch_one(&mut *tx)
            .await?;
        let next = match last {
            Some(end) => end.succ_opt(),
            None => None,
        };
        let start = match (start, next) {
            (Some(start), Some(next)) if start != next => {
                let exists: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM vat_returns WHERE period_start = $1)",
                )
                .bind(start)
                .fetch_one(&mut *tx)
                .await?;
                return Ok(if exists {
                    CreateOutcome::Exists
                } else {
                    CreateOutcome::NotNext
                });
            }
            (Some(start), _) => start,
            (None, Some(next)) => next,
            (None, None) => {
                let first: Option<NaiveDate> = sqlx::query_scalar(
                    "SELECT min(e.entry_date) FROM accounting_entries e
                     WHERE e.status = 'posted'
                       AND (EXISTS (SELECT 1 FROM invoices i WHERE i.journal_entry_id = e.id)
                         OR EXISTS (SELECT 1 FROM purchase_invoices p
                                    WHERE p.journal_entry_id = e.id))",
                )
                .fetch_one(&mut *tx)
                .await?;
                period_start_of(first.unwrap_or_else(|| Utc::now().date_naive()), quarterly)
            }
        };
        let Some(end) = period_end(start, quarterly) else {
            return Ok(CreateOutcome::BadStart);
        };
        // Grids for the period itself, or NO_GRIDS: a return that could
        // never be closed is not made.
        if pack_on(&mut tx, start).await?.is_none() {
            return Ok(CreateOutcome::NoPack);
        }
        let company = crate::countries::pack_for(&mut tx).await?;
        if crate::countries::small_business::covers_period(&mut tx, company, start, end).await? {
            return Ok(CreateOutcome::SmallBusiness);
        }
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO vat_returns (period_start, period_end, created_by_id) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(start)
        .bind(end)
        .bind(sub)
        .fetch_optional(&mut *tx)
        .await
        .or_else(|e| match &e {
            // The period overlaps another return (exclusion constraint).
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => Ok(None),
            _ => Err(e),
        })?;
        let Some(id) = id else {
            return Ok(CreateOutcome::Exists);
        };
        tx.commit().await?;
        Ok(CreateOutcome::Created(id))
    }

    async fn update_manual(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        manual: BTreeMap<String, String>,
    ) -> RepositoryResult<UpdateOutcome> {
        let mut tx = self.begin().await?;
        let (status, current, stored): (String, DateTime<Utc>, Value) = sqlx::query_as(
            "SELECT status, updated_at, manual_grids FROM vat_returns WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if status != "draft" {
            return Ok(UpdateOutcome::Closed);
        }
        if current != updated_at {
            return Ok(UpdateOutcome::Changed);
        }
        sqlx::query("UPDATE vat_returns SET manual_grids = $2 WHERE id = $1")
            .bind(id)
            .bind(serde_json::to_value(merge_manual(&stored, manual)).unwrap_or_default())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(UpdateOutcome::Updated)
    }

    async fn close(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<CloseOutcome> {
        let mut tx = self.begin().await?;
        // The settings row first: closings (and lock changes) queue here.
        let settings = settings_on(&mut tx).await?;
        sqlx::query("SELECT id FROM invoicing_settings WHERE id = $1 FOR UPDATE")
            .bind(settings.id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("SELECT id FROM vat_returns WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        let row = row_on(&mut tx, id).await?;
        if row.status != "draft" {
            return Ok(CloseOutcome::AlreadyClosed);
        }
        if row.updated_at != updated_at {
            return Ok(CloseOutcome::Changed);
        }
        let earlier: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM vat_returns WHERE status = 'draft' AND period_start < $1)",
        )
        .bind(row.period_start)
        .fetch_one(&mut *tx)
        .await?;
        if earlier {
            return Ok(CloseOutcome::EarlierOpen);
        }
        let Some(pack) = pack_on(&mut tx, row.period_start).await? else {
            return Ok(CloseOutcome::NoPack);
        };
        let company = crate::countries::pack_for(&mut tx).await?;
        if crate::countries::small_business::covers_period(
            &mut tx,
            company,
            row.period_start,
            row.period_end,
        )
        .await?
        {
            return Ok(CloseOutcome::SmallBusiness);
        }
        let (Some(payable), Some(recoverable)) = (
            settings.vat_settlement_payable_account_id,
            settings.vat_settlement_recoverable_account_id,
        ) else {
            return Ok(CloseOutcome::SettlementAccounts);
        };
        let left = regrade_period(&mut tx, row.period_start, row.period_end).await?;
        if left > 0 {
            return Ok(CloseOutcome::EntriesWithoutGrids(left));
        }
        let computed = grid_sums(&mut tx, row.period_start, row.period_end).await?;
        let totals = pack.totals(&computed, &decimal_map(&row.manual_grids));
        // A pack without a filing closes without a file (typed over on the
        // tax authority's site).
        let xml = if pack.filing == Filing::None {
            None
        } else {
            match xml_on(&mut tx, pack, &row, &totals).await? {
                Ok(xml) => Some(xml),
                Err(e) => return Ok(CloseOutcome::Xml(e)),
            }
        };

        // The settlement entry: the balances of the VAT accounts up to the
        // end of the period move to the VAT current account. Balances run
        // over the years, so the opening entries of the year-end closing
        // (which repeat them) are left out.
        // The typed-in VAT grids (the Netherlands: 1c, 1d) are booked with
        // their amount on their own account: what was booked there clears,
        // what was not stays as a balance (and as a difference on screen).
        let manual = decimal_map(&row.manual_grids);
        let bookings = manual_bookings_on(&mut tx, pack).await?;
        let mut typed: Vec<(Uuid, BigDecimal)> = Vec::new();
        for booking in &bookings {
            let Some(amount) = manual.get(&booking.code).filter(|a| !a.is_zero()) else {
                continue;
            };
            let Some(account) = booking.account else {
                return Ok(CloseOutcome::ManualGridAccount(booking.code.clone()));
            };
            // As a balance to clear: VAT due is a credit balance.
            typed.push((
                account,
                if booking.due {
                    -amount.clone()
                } else {
                    amount.clone()
                },
            ));
        }
        let manual_accounts: Vec<Uuid> = bookings.iter().filter_map(|b| b.account).collect();
        let vat_accounts = vat_accounts_on(&mut tx, &settings, &manual_accounts).await?;
        let mut balances: Vec<(Uuid, BigDecimal)> = sqlx::query_as(
            "SELECT l.account_id, sum(l.debit - l.credit) FROM accounting_entry_lines l
             JOIN accounting_entries e ON e.id = l.entry_id
             WHERE e.status = 'posted' AND e.entry_date <= $1 AND l.account_id = ANY($2)
               AND e.kind IS DISTINCT FROM 'opening'
             GROUP BY l.account_id HAVING sum(l.debit - l.credit) <> 0
             ORDER BY l.account_id",
        )
        .bind(row.period_end)
        .bind(&vat_accounts)
        .fetch_all(&mut *tx)
        .await?;
        balances.extend(typed);
        let mut settlement_entry_id: Option<Uuid> = None;
        if !balances.is_empty() {
            let zero = BigDecimal::zero();
            let line = |account_id: Uuid, balance: &BigDecimal| JournalEntryLineInput {
                account_id,
                description: String::new(),
                // A debit balance is cleared by a credit and the other way.
                debit: if balance < &zero {
                    -balance.clone()
                } else {
                    zero.clone()
                },
                credit: if balance > &zero {
                    balance.clone()
                } else {
                    zero.clone()
                },
                customer_id: None,
            };
            let mut lines: Vec<JournalEntryLineInput> =
                balances.iter().map(|(a, b)| line(*a, b)).collect();
            let net: BigDecimal = balances.iter().map(|(_, b)| b.clone()).sum();
            let rest =
                |account_id: Uuid, debit: BigDecimal, credit: BigDecimal| JournalEntryLineInput {
                    account_id,
                    description: String::new(),
                    debit,
                    credit,
                    customer_id: None,
                };
            if net < zero {
                // More VAT owed than deductible: the rest is owed.
                lines.push(rest(payable, zero.clone(), -net.clone()));
            } else if net > zero {
                lines.push(rest(recoverable, net.clone(), zero.clone()));
            }
            let mut used: Vec<Uuid> = lines.iter().map(|l| l.account_id).collect();
            used.sort();
            used.dedup();
            let usable: Vec<(bool,)> = sqlx::query_as(
                "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = ANY($1)
                 FOR SHARE",
            )
            .bind(&used)
            .fetch_all(&mut *tx)
            .await?;
            if usable.len() != used.len() || usable.iter().any(|(ok,)| !ok) {
                return Ok(CloseOutcome::SettlementAccounts);
            }
            let journal: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM accounting_journals
                 WHERE journal_type = 'miscellaneous' AND is_active
                 ORDER BY (code = 'DIV') DESC, code LIMIT 1 FOR UPDATE",
            )
            .fetch_optional(&mut *tx)
            .await?;
            let Some(journal_id) = journal else {
                return Ok(CloseOutcome::NoJournal);
            };
            let year: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM accounting_fiscal_years
                 WHERE $1 BETWEEN start_date AND end_date AND status = 'open' FOR SHARE",
            )
            .bind(row.period_end)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(fiscal_year_id) = year else {
                return Ok(CloseOutcome::NoFiscalYear);
            };
            let description = format!(
                "Btw-aangifte {}",
                file_name(row.period_start, row.period_end, "")
                    .trim_start_matches('-')
                    .trim_end_matches(".xml")
            );
            let entry = sqlx::query_as::<_, JournalEntry>(
                "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
                 VALUES ($1, $2, $3, $4, $5) RETURNING *",
            )
            .bind(journal_id)
            .bind(fiscal_year_id)
            .bind(row.period_end)
            .bind(&description)
            .bind(sub)
            .fetch_one(&mut *tx)
            .await?;
            let input = JournalEntryUserInput {
                id: Some(entry.id),
                journal_id,
                entry_date: row.period_end,
                description,
                lines,
            };
            insert_lines(&mut tx, entry.id, &input).await?;
            let posted = number_and_post(&mut tx, &entry, sub).await?;
            settlement_entry_id = Some(posted.id);
        }
        let frozen: BTreeMap<String, String> = text_map(&totals.grids);
        sqlx::query(
            "UPDATE vat_returns SET status = 'closed', grids = $2, xml = $3,
                 settlement_entry_id = $4, closed_at = now(), closed_by_id = $5
             WHERE id = $1",
        )
        .bind(id)
        .bind(serde_json::to_value(&frozen).unwrap_or_default())
        .bind(&xml)
        .bind(settlement_entry_id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE invoicing_settings SET vat_locked_until = greatest(vat_locked_until, $1),
                 updated_at = now()",
        )
        .bind(row.period_end)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(CloseOutcome::Closed)
    }

    async fn lines(&self, id: Uuid, grid: String) -> RepositoryResult<Vec<GridLine>> {
        let mut conn = self.acquire().await?;
        let row = row_on(&mut conn, id).await?;
        // The stored codes of the period that count in this form grid.
        let pack = view_pack(&mut conn, &row).await?;
        let stored: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT g.grid FROM accounting_line_vat_grids g
             JOIN accounting_entry_lines l ON l.id = g.line_id
             JOIN accounting_entries e ON e.id = l.entry_id
             WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2",
        )
        .bind(row.period_start)
        .bind(row.period_end)
        .fetch_all(&mut *conn)
        .await?;
        let codes: Vec<String> = stored
            .into_iter()
            .filter(|code| pack.form_grid(code) == grid)
            .collect();
        let mut lines = sqlx::query_as::<_, GridLine>(
            "SELECT e.id as entry_id,
                 j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, 5, '0')
                     as entry_display_number,
                 e.entry_date,
                 coalesce(i.kind, CASE p.kind WHEN 'invoice' THEN 'purchase_invoice'
                                              WHEN 'credit_note' THEN 'purchase_credit_note' END)
                     as document_kind,
                 coalesce(i.id, p.id) as document_id,
                 coalesce(i.year || '/' || lpad(i.number::TEXT, 5, '0'),
                          j.code || '/' || p.year || '/' || lpad(p.number::TEXT, 5, '0'))
                     as document_display_number,
                 c.name as contact_name,
                 sum(g.amount) as amount
             FROM accounting_line_vat_grids g
             JOIN accounting_entry_lines l ON l.id = g.line_id
             JOIN accounting_entries e ON e.id = l.entry_id
             JOIN accounting_journals j ON j.id = e.journal_id
             JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
             LEFT JOIN invoices i ON i.journal_entry_id = e.id
             LEFT JOIN purchase_invoices p ON p.journal_entry_id = e.id
             LEFT JOIN customers c ON c.id = l.customer_id
             WHERE e.status = 'posted' AND e.entry_date BETWEEN $1 AND $2
               AND g.grid = ANY($3)
             GROUP BY e.id, j.code, fy.name, i.id, p.id, c.name
             ORDER BY e.entry_date, e.number, e.id",
        )
        .bind(row.period_start)
        .bind(row.period_end)
        .bind(&codes)
        .fetch_all(&mut *conn)
        .await?;
        for line in &mut lines {
            line.amount = amount(&line.amount_value);
        }
        Ok(lines)
    }

    async fn without_grids(&self, id: Uuid) -> RepositoryResult<Vec<GridLine>> {
        let mut conn = self.acquire().await?;
        let row = row_on(&mut conn, id).await?;
        if row.status == "closed" {
            return Ok(Vec::new());
        }
        let mut lines = sqlx::query_as::<_, GridLine>(sqlx::AssertSqlSafe(format!(
            "SELECT e.id as entry_id,
                 j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, 5, '0')
                     as entry_display_number,
                 e.entry_date,
                 coalesce(i.kind, CASE p.kind WHEN 'invoice' THEN 'purchase_invoice'
                                              WHEN 'credit_note' THEN 'purchase_credit_note' END)
                     as document_kind,
                 coalesce(i.id, p.id) as document_id,
                 coalesce(i.year || '/' || lpad(i.number::TEXT, 5, '0'),
                          j.code || '/' || p.year || '/' || lpad(p.number::TEXT, 5, '0'))
                     as document_display_number,
                 coalesce(i.customer ->> 'name', p.supplier ->> 'name') as contact_name,
                 0::NUMERIC as amount
             FROM accounting_entries e
             JOIN accounting_journals j ON j.id = e.journal_id
             JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
             LEFT JOIN invoices i ON i.journal_entry_id = e.id
             LEFT JOIN purchase_invoices p ON p.journal_entry_id = e.id
             WHERE e.id IN ({ENTRIES_WITHOUT_GRIDS})
             ORDER BY e.entry_date, e.number, e.id"
        )))
        .bind(Some(row.period_start))
        .bind(Some(row.period_end))
        .fetch_all(&mut *conn)
        .await?;
        for line in &mut lines {
            line.amount = amount(&line.amount_value);
        }
        Ok(lines)
    }

    async fn xml(&self, id: Uuid) -> RepositoryResult<XmlOutcome> {
        let mut conn = self.acquire().await?;
        let row = row_on(&mut conn, id).await?;
        let name = file_name(row.period_start, row.period_end, "btw-aangifte");
        if row.status == "closed" {
            let stored: Option<String> =
                sqlx::query_scalar("SELECT xml FROM vat_returns WHERE id = $1")
                    .bind(id)
                    .fetch_one(&mut *conn)
                    .await?;
            // Closed without a file: the pack has no filing.
            return Ok(match stored {
                Some(content) => XmlOutcome::File(XmlFile {
                    file_name: name,
                    content,
                }),
                None => XmlOutcome::Xml(XmlError::NoFiling),
            });
        }
        let Some(pack) = pack_on(&mut conn, row.period_start).await? else {
            return Ok(XmlOutcome::NoPack);
        };
        let totals = totals_on(&mut conn, pack, &row).await?;
        Ok(match xml_on(&mut conn, pack, &row, &totals).await? {
            Ok(content) => XmlOutcome::File(XmlFile {
                file_name: name,
                content,
            }),
            Err(e) => XmlOutcome::Xml(e),
        })
    }

    async fn delete(&self, id: Uuid) -> RepositoryResult<DeleteOutcome> {
        let mut tx = self.begin().await?;
        let status: String =
            sqlx::query_scalar("SELECT status FROM vat_returns WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if status != "draft" {
            return Ok(DeleteOutcome::Closed);
        }
        let later: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM vat_returns l, vat_returns r
                            WHERE r.id = $1 AND l.period_start > r.period_start)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if later {
            return Ok(DeleteOutcome::NotLast);
        }
        sqlx::query("DELETE FROM vat_returns WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(DeleteOutcome::Deleted)
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;
    use serde_json::json;

    /// Saving the grids of an older draft keeps its stored grid 91, which
    /// the form no longer carries; 61 and 62 are replaced, an empty one
    /// removed.
    #[test]
    fn saving_keeps_grids_no_longer_editable() {
        let stored = json!({"61": "5.00", "62": "7.00", "91": "1200.00"});
        let entered = BTreeMap::from([("61".to_string(), "10.00".to_string())]);
        assert_eq!(
            merge_manual(&stored, entered),
            BTreeMap::from([
                ("61".to_string(), "10.00".to_string()),
                ("91".to_string(), "1200.00".to_string()),
            ])
        );
        assert_eq!(merge_manual(&json!({}), BTreeMap::new()), BTreeMap::new());
        // A grid of a form with a layout sent empty is removed.
        let stored = json!({"1d_btw": "10.25", "1c_btw": "3.00"});
        let entered = BTreeMap::from([
            ("1d_btw".to_string(), String::new()),
            ("1c_btw".to_string(), "4.00".to_string()),
        ]);
        assert_eq!(
            merge_manual(&stored, entered),
            BTreeMap::from([("1c_btw".to_string(), "4.00".to_string())])
        );
    }
}
