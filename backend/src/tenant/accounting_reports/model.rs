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
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, utoipa::ToSchema)]
pub struct TrialBalanceRow {
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub credit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub balance_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub balance_credit: BigDecimal,
    /// Provisional opening balance (included in debit and credit); zero
    /// when the year has its opening entry.
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    #[sqlx(default)]
    pub opening_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    #[sqlx(default)]
    pub opening_credit: BigDecimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TrialBalance {
    pub fiscal_year_id: Uuid,
    pub fiscal_year_name: String,
    pub date_to: Option<NaiveDate>,
    /// The year has no opening entry yet while earlier years exist: the
    /// opening balances are computed from them.
    pub opening_provisional: bool,
    pub rows: Vec<TrialBalanceRow>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_credit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_balance_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_balance_credit: BigDecimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, utoipa::ToSchema)]
pub struct GeneralLedgerLine {
    pub entry_id: Uuid,
    pub display_number: String,
    pub entry_date: NaiveDate,
    pub description: String,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub credit: BigDecimal,
    /// Debit minus credit up to and including this line.
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub running_balance: BigDecimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct GeneralLedger {
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub fiscal_year_id: Uuid,
    pub fiscal_year_name: String,
    /// See [`TrialBalance::opening_provisional`].
    pub opening_provisional: bool,
    /// Provisional opening balance, debit minus credit (zero otherwise).
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub opening_balance: BigDecimal,
    pub lines: Vec<GeneralLedgerLine>,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_debit: BigDecimal,
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub total_credit: BigDecimal,
    /// Opening balance plus debit minus credit over the year.
    #[schema(value_type = String)]
    #[serde(serialize_with = "serialize_money")]
    pub closing_balance: BigDecimal,
}
