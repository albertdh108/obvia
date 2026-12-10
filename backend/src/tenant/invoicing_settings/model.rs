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

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

/// The settings with the codes and names of the journal and accounts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, utoipa::ToSchema)]
pub struct InvoicingSettings {
    pub id: Uuid,
    pub payment_days: i32,
    pub quote_validity_days: i32,
    pub language: String,
    pub sales_journal_id: Option<Uuid>,
    pub sales_journal: Option<String>,
    pub receivable_account_id: Option<Uuid>,
    pub receivable_account: Option<String>,
    pub revenue_account_id: Option<Uuid>,
    pub revenue_account: Option<String>,
    pub vat_account_id: Option<Uuid>,
    pub vat_account: Option<String>,
    pub purchase_journal_id: Option<Uuid>,
    pub purchase_journal: Option<String>,
    pub payable_account_id: Option<Uuid>,
    pub payable_account: Option<String>,
    pub deductible_vat_account_id: Option<Uuid>,
    pub deductible_vat_account: Option<String>,
    /// Where unmatched bank amounts are posted (empty: account 499).
    pub suspense_account_id: Option<Uuid>,
    pub suspense_account: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    /// Invoices go out over Peppol and received documents come in.
    pub peppol_enabled: bool,
    /// Expense account for a received invoice whose supplier has none.
    pub default_expense_account_id: Option<Uuid>,
    pub default_expense_account: Option<String>,
    /// month | quarter: the period of the VAT return.
    pub vat_period: String,
    /// VAT current account for VAT to pay (4512), used by the settlement
    /// entry when a VAT return is closed.
    pub vat_settlement_payable_account_id: Option<Uuid>,
    pub vat_settlement_payable_account: Option<String>,
    /// VAT current account for VAT to recover (4112).
    pub vat_settlement_recoverable_account_id: Option<Uuid>,
    pub vat_settlement_recoverable_account: Option<String>,
    /// Nothing can be posted on or before this date (closed VAT returns).
    /// Read-only.
    pub vat_locked_until: Option<chrono::NaiveDate>,
    pub updated_at: DateTime<Utc>,
}

impl InvoicingSettings {
    /// Everything needed to make an invoice final is filled in.
    pub fn is_complete(&self) -> bool {
        self.sales_journal_id.is_some()
            && self.receivable_account_id.is_some()
            && self.revenue_account_id.is_some()
            && self.vat_account_id.is_some()
    }

    /// Everything needed to make a purchase invoice final is filled in.
    pub fn is_purchase_complete(&self) -> bool {
        self.purchase_journal_id.is_some()
            && self.payable_account_id.is_some()
            && self.deductible_vat_account_id.is_some()
            && self.vat_account_id.is_some()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::TEST_TIME;

    pub fn test_settings() -> InvoicingSettings {
        InvoicingSettings {
            id: Uuid::now_v7(),
            payment_days: 30,
            quote_validity_days: 30,
            language: "nl".to_string(),
            sales_journal_id: Some(Uuid::now_v7()),
            sales_journal: Some("VER Verkopen".to_string()),
            receivable_account_id: Some(Uuid::now_v7()),
            receivable_account: Some("400 Handelsdebiteuren".to_string()),
            revenue_account_id: Some(Uuid::now_v7()),
            revenue_account: Some("700 Verkopen".to_string()),
            vat_account_id: Some(Uuid::now_v7()),
            vat_account: Some("451 Te betalen btw".to_string()),
            purchase_journal_id: Some(Uuid::now_v7()),
            purchase_journal: Some("AAN Aankopen".to_string()),
            payable_account_id: Some(Uuid::now_v7()),
            payable_account: Some("440 Leveranciers".to_string()),
            deductible_vat_account_id: Some(Uuid::now_v7()),
            deductible_vat_account: Some("411 Terug te vorderen btw".to_string()),
            suspense_account_id: None,
            suspense_account: None,
            iban: None,
            bic: None,
            peppol_enabled: false,
            default_expense_account_id: None,
            default_expense_account: None,
            vat_period: "quarter".to_string(),
            vat_settlement_payable_account_id: None,
            vat_settlement_payable_account: None,
            vat_settlement_recoverable_account_id: None,
            vat_settlement_recoverable_account: None,
            vat_locked_until: None,
            updated_at: *TEST_TIME,
        }
    }
}
