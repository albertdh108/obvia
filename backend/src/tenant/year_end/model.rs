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

use crate::common::types::serialize_money;
use crate::tenant::fiscal_years::model::FiscalYearResolved;
use crate::tenant::year_end::ledger::Balance;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::FromRow;
use uuid::Uuid;

/// An account as shown: id, code and name.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct AccountRef {
    pub id: Uuid,
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct YearRef {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct NextYearRef {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
}

/// A check before closing; `level` error blocks the closing.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Check {
    pub code: String,
    /// error | warning
    pub level: String,
    pub message: String,
    pub count: i64,
}

/// The accounts the allocation form books on (empty: not in the chart).
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct AllocationAccounts {
    pub carried_forward: Option<AccountRef>,
    pub legal_reserve: Option<AccountRef>,
    pub other_reserves: Option<AccountRef>,
    pub contribution: Option<AccountRef>,
    pub dividend: Option<AccountRef>,
    pub directors: Option<AccountRef>,
    pub employees: Option<AccountRef>,
    pub other_beneficiaries: Option<AccountRef>,
    pub partners_contribution: Option<AccountRef>,
}

/// The accounts 69 and 79 of the chart (by code).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultAccounts {
    pub loss_brought_forward: Option<AccountRef>,
    pub profit_brought_forward: Option<AccountRef>,
    pub contribution_addition: Option<AccountRef>,
    pub contribution_withdrawal: Option<AccountRef>,
    pub legal_reserve_addition: Option<AccountRef>,
    pub other_reserves_addition: Option<AccountRef>,
    pub reserves_withdrawal: Option<AccountRef>,
    pub profit_to_carry: Option<AccountRef>,
    pub loss_to_carry: Option<AccountRef>,
    pub dividend: Option<AccountRef>,
    pub directors: Option<AccountRef>,
    pub employees: Option<AccountRef>,
    pub other_beneficiaries: Option<AccountRef>,
    pub partners_contribution: Option<AccountRef>,
}

/// Counts behind the checks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckCounts {
    pub previous_open: i64,
    pub draft_entries: i64,
    pub draft_sales: i64,
    pub draft_purchases: i64,
    pub draft_bank_statements: i64,
    /// A draft opening balance in the year (0 or 1).
    pub opening_balance_draft: i64,
    pub allocation_accounts_used: i64,
    pub vat_returns_open: i64,
    pub vat_period_open: bool,
    pub suspense_lines: i64,
}

/// Everything the closing of a fiscal year needs, read in one go.
#[derive(Clone, Debug, PartialEq)]
pub struct YearEndState {
    pub fiscal_year: YearRef,
    pub next_fiscal_year: Option<NextYearRef>,
    pub counts: CheckCounts,
    /// The allocation entry of this year and the opening entry of the next
    /// year, once the closing booked them.
    pub allocation_entry_id: Option<Uuid>,
    pub opening_entry_id: Option<Uuid>,
    /// Class 7 minus class 6, without 69 and 79.
    pub result_of_year: BigDecimal,
    /// Credit balance of the carried-forward account at the end of the year
    /// (with results of earlier years not yet allocated).
    pub carried_forward: BigDecimal,
    pub accounts: AllocationAccounts,
    pub result_accounts: ResultAccounts,
    pub closing_journal_id: Option<Uuid>,
    pub opening_journal_id: Option<Uuid>,
    /// Classes 0 to 5 at the end of the year, before the allocation.
    pub balances: Vec<Balance>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Preview {
    pub fiscal_year: YearRef,
    pub next_fiscal_year: Option<NextYearRef>,
    pub checks: Vec<Check>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub result_of_year: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub carried_forward: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub result_to_allocate: BigDecimal,
    pub accounts: AllocationAccounts,
    /// Set once the year is closed (links on the closing page).
    pub allocation_entry_id: Option<Uuid>,
    pub opening_entry_id: Option<Uuid>,
}

/// A line of the allocation or opening entry.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PlanLine {
    #[serde(skip)]
    pub account_id: Uuid,
    #[serde(skip)]
    pub customer_id: Option<Uuid>,
    pub account_code: String,
    pub account_name: String,
    pub contact_name: Option<String>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub credit: BigDecimal,
}

/// What closing with an allocation would book.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Simulation {
    /// + profit carried forward (693), - loss carried forward (793).
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub carry_forward: BigDecimal,
    pub allocation_lines: Vec<PlanLine>,
    pub opening_lines: Vec<PlanLine>,
    pub errors: Vec<String>,
    #[schema(value_type = Object)]
    pub field_errors: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CloseResult {
    pub fiscal_year: FiscalYearResolved,
    pub allocation_entry_id: Option<Uuid>,
    pub opening_entry_id: Option<Uuid>,
}
