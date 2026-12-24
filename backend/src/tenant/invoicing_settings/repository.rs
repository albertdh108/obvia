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
use crate::tenant::invoicing_settings::dto::InvoicingSettingsInput;
use crate::tenant::invoicing_settings::model::InvoicingSettings;
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{PgConnection, PgPool};

pub(crate) const SETTINGS_SELECT: &str = r#"
    SELECT s.id, s.payment_days, s.quote_validity_days, s.language,
        s.sales_journal_id, j.code || ' ' || j.name as sales_journal,
        s.receivable_account_id, ra.code || ' ' || ra.name as receivable_account,
        s.revenue_account_id, rv.code || ' ' || rv.name as revenue_account,
        s.vat_account_id, va.code || ' ' || va.name as vat_account,
        s.purchase_journal_id, pj.code || ' ' || pj.name as purchase_journal,
        s.payable_account_id, pa.code || ' ' || pa.name as payable_account,
        s.deductible_vat_account_id,
        da.code || ' ' || da.name as deductible_vat_account,
        s.suspense_account_id, sa.code || ' ' || sa.name as suspense_account,
        s.iban, s.bic, s.peppol_enabled,
        s.default_expense_account_id, ea.code || ' ' || ea.name as default_expense_account,
        s.vat_period,
        s.vat_settlement_payable_account_id,
        vp.code || ' ' || vp.name as vat_settlement_payable_account,
        s.vat_settlement_recoverable_account_id,
        vr.code || ' ' || vr.name as vat_settlement_recoverable_account,
        s.vat_locked_until, s.import_vat_deferral,
        s.closing_journal_id, ye0.code || ' ' || ye0.name as closing_journal,
        s.opening_journal_id, ye1.code || ' ' || ye1.name as opening_journal,
        s.carried_forward_account_id, ye2.code || ' ' || ye2.name as carried_forward_account,
        s.legal_reserve_account_id, ye3.code || ' ' || ye3.name as legal_reserve_account,
        s.other_reserves_account_id, ye4.code || ' ' || ye4.name as other_reserves_account,
        s.dividend_account_id, ye5.code || ' ' || ye5.name as dividend_account,
        s.directors_account_id, ye6.code || ' ' || ye6.name as directors_account,
        s.employees_account_id, ye7.code || ' ' || ye7.name as employees_account,
        s.other_beneficiaries_account_id, ye8.code || ' ' || ye8.name as other_beneficiaries_account,
        s.updated_at
    FROM invoicing_settings s
    LEFT JOIN accounting_journals j ON j.id = s.sales_journal_id
    LEFT JOIN accounting_accounts ra ON ra.id = s.receivable_account_id
    LEFT JOIN accounting_accounts rv ON rv.id = s.revenue_account_id
    LEFT JOIN accounting_accounts va ON va.id = s.vat_account_id
    LEFT JOIN accounting_journals pj ON pj.id = s.purchase_journal_id
    LEFT JOIN accounting_accounts pa ON pa.id = s.payable_account_id
    LEFT JOIN accounting_accounts da ON da.id = s.deductible_vat_account_id
    LEFT JOIN accounting_accounts sa ON sa.id = s.suspense_account_id
    LEFT JOIN accounting_accounts ea ON ea.id = s.default_expense_account_id
    LEFT JOIN accounting_accounts vp ON vp.id = s.vat_settlement_payable_account_id
    LEFT JOIN accounting_accounts vr ON vr.id = s.vat_settlement_recoverable_account_id
    LEFT JOIN accounting_journals ye0 ON ye0.id = s.closing_journal_id
    LEFT JOIN accounting_journals ye1 ON ye1.id = s.opening_journal_id
    LEFT JOIN accounting_accounts ye2 ON ye2.id = s.carried_forward_account_id
    LEFT JOIN accounting_accounts ye3 ON ye3.id = s.legal_reserve_account_id
    LEFT JOIN accounting_accounts ye4 ON ye4.id = s.other_reserves_account_id
    LEFT JOIN accounting_accounts ye5 ON ye5.id = s.dividend_account_id
    LEFT JOIN accounting_accounts ye6 ON ye6.id = s.directors_account_id
    LEFT JOIN accounting_accounts ye7 ON ye7.id = s.employees_account_id
    LEFT JOIN accounting_accounts ye8 ON ye8.id = s.other_beneficiaries_account_id
    ORDER BY s.id LIMIT 1
"#;

/// The settings, read on an open connection (inside a transaction).
pub(crate) async fn settings_on(conn: &mut PgConnection) -> RepositoryResult<InvoicingSettings> {
    Ok(sqlx::query_as::<_, InvoicingSettings>(SETTINGS_SELECT)
        .fetch_one(&mut *conn)
        .await?)
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait InvoicingSettingsRepository: Send + Sync {
    async fn get(&self) -> RepositoryResult<InvoicingSettings>;
    async fn update(&self, input: InvoicingSettingsInput) -> RepositoryResult<InvoicingSettings>;
}

#[async_trait]
impl InvoicingSettingsRepository for PgPool {
    async fn get(&self) -> RepositoryResult<InvoicingSettings> {
        let mut conn = self.acquire().await?;
        settings_on(&mut conn).await
    }

    async fn update(&self, input: InvoicingSettingsInput) -> RepositoryResult<InvoicingSettings> {
        let mut tx = self.begin().await?;
        sqlx::query(
            "UPDATE invoicing_settings SET payment_days = $1, quote_validity_days = $2,
                 language = $3, sales_journal_id = $4, receivable_account_id = $5,
                 revenue_account_id = $6, vat_account_id = $7, iban = $8, bic = $9,
                 purchase_journal_id = $10, payable_account_id = $11,
                 deductible_vat_account_id = $12, suspense_account_id = $13,
                 peppol_enabled = $14, default_expense_account_id = $15,
                 vat_period = coalesce($16, vat_period),
                 vat_settlement_payable_account_id = $17,
                 vat_settlement_recoverable_account_id = $18,
                 closing_journal_id = CASE WHEN $19 THEN $20 ELSE closing_journal_id END,
                 opening_journal_id = CASE WHEN $21 THEN $22 ELSE opening_journal_id END,
                 carried_forward_account_id = CASE WHEN $23 THEN $24 ELSE carried_forward_account_id END,
                 legal_reserve_account_id = CASE WHEN $25 THEN $26 ELSE legal_reserve_account_id END,
                 other_reserves_account_id = CASE WHEN $27 THEN $28 ELSE other_reserves_account_id END,
                 dividend_account_id = CASE WHEN $29 THEN $30 ELSE dividend_account_id END,
                 directors_account_id = CASE WHEN $31 THEN $32 ELSE directors_account_id END,
                 employees_account_id = CASE WHEN $33 THEN $34 ELSE employees_account_id END,
                 other_beneficiaries_account_id = CASE WHEN $35 THEN $36 ELSE other_beneficiaries_account_id END,
                 import_vat_deferral = coalesce($37, import_vat_deferral),
                 updated_at = now()",
        )
        .bind(input.payment_days)
        .bind(input.quote_validity_days)
        .bind(&input.language)
        .bind(input.sales_journal_id)
        .bind(input.receivable_account_id)
        .bind(input.revenue_account_id)
        .bind(input.vat_account_id)
        .bind(&input.iban)
        .bind(&input.bic)
        .bind(input.purchase_journal_id)
        .bind(input.payable_account_id)
        .bind(input.deductible_vat_account_id)
        .bind(input.suspense_account_id)
        .bind(input.peppol_enabled)
        .bind(input.default_expense_account_id)
        .bind(&input.vat_period)
        .bind(input.vat_settlement_payable_account_id)
        .bind(input.vat_settlement_recoverable_account_id)
        .bind(input.closing_journal_id.is_some())
        .bind(input.closing_journal_id.flatten())
        .bind(input.opening_journal_id.is_some())
        .bind(input.opening_journal_id.flatten())
        .bind(input.carried_forward_account_id.is_some())
        .bind(input.carried_forward_account_id.flatten())
        .bind(input.legal_reserve_account_id.is_some())
        .bind(input.legal_reserve_account_id.flatten())
        .bind(input.other_reserves_account_id.is_some())
        .bind(input.other_reserves_account_id.flatten())
        .bind(input.dividend_account_id.is_some())
        .bind(input.dividend_account_id.flatten())
        .bind(input.directors_account_id.is_some())
        .bind(input.directors_account_id.flatten())
        .bind(input.employees_account_id.is_some())
        .bind(input.employees_account_id.flatten())
        .bind(input.other_beneficiaries_account_id.is_some())
        .bind(input.other_beneficiaries_account_id.flatten())
        .bind(input.import_vat_deferral)
        .execute(&mut *tx)
        .await?;
        let settings = settings_on(&mut tx).await?;
        tx.commit().await?;
        Ok(settings)
    }
}
