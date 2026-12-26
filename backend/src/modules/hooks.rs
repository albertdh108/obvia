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

//! The points where the core calls a module crate it does not depend on
//! (ADR 0017). A crate registers its implementation when the application
//! starts; without one (the crate is not in the build) the core does
//! nothing at that point, as for a company where the module is not active.

use crate::common::database::PoolManager;
use crate::common::error::RepositoryResult;
use crate::manager::auth::dto::claims::Claims;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::bank_statements::model::{BankLineView, Suggestion};
use async_trait::async_trait;
use sqlx::{PgConnection, PgPool};
use std::sync::{Arc, OnceLock};
use uuid::Uuid;

/// What the bank statements need from payments (`obvia-payments`).
#[async_trait]
pub trait BankMatching: Send + Sync {
    /// Proposals of payments and batch payments for an outgoing line.
    async fn suggestions(
        &self,
        conn: &mut PgConnection,
        line: &BankLineView,
    ) -> RepositoryResult<Vec<Suggestion>>;
    /// Matches a proposal automatically; whether it did.
    async fn auto_reconcile(
        &self,
        conn: &mut PgConnection,
        line_id: Uuid,
        suggestion: &Suggestion,
        sub: Uuid,
    ) -> RepositoryResult<bool>;
    /// Matches a proposal chosen by the user.
    async fn accept(
        &self,
        conn: &mut PgConnection,
        line_id: Uuid,
        suggestion: &Suggestion,
        auto: bool,
        sub: Uuid,
    ) -> Result<Uuid, AccountingServiceError>;
    /// The status of payments and batches after bank allocations change.
    async fn sync(&self, conn: &mut PgConnection, actor: Option<Uuid>) -> RepositoryResult<()>;
}

/// What runs after a stock movement (`obvia-stock-valuation`).
#[async_trait]
pub trait StockMovements: Send + Sync {
    /// The company's stock valuation after a movement by `user`.
    async fn after_movement(&self, pool: &PgPool, user: Uuid);
}

/// What the purchase invoices need from purchase orders
/// (`obvia-purchase-orders`): the three-way match of a bill linked to an
/// order, and the price differences after it is final.
#[async_trait]
pub trait PurchaseBills: Send + Sync {
    /// Inside the transaction that makes purchase document `id` final,
    /// after it is locked: a message when the match refuses it.
    async fn check_finalize(
        &self,
        conn: &mut PgConnection,
        id: Uuid,
    ) -> RepositoryResult<Option<&'static str>>;
    /// After a purchase document is made final, by `user`.
    async fn after_finalize(&self, pool: &PgPool, user: Uuid);
}

/// What the documents and the bank need from foreign currencies
/// (`obvia-currency`, docs/currency.md): the rate of a currency on a date
/// and the accounts of the exchange differences. Without it (the crate is
/// not built, or the module is not active) every document and bank line
/// is in company currency, and a foreign one is refused.
#[async_trait]
pub trait CurrencyRates: Send + Sync {
    /// Whether foreign currencies are on for the company: the module is
    /// active.
    async fn active(&self, conn: &mut PgConnection) -> RepositoryResult<bool>;
    /// Whether the currency may be used on a new document: active for the
    /// company.
    async fn currency_active(&self, conn: &mut PgConnection, code: &str)
    -> RepositoryResult<bool>;
    /// The rate of `code` on `on` (units of `code` for one unit of the
    /// company currency): the last one known on or before that day, with
    /// its own date. None: no rate up to that day.
    async fn rate_on(
        &self,
        conn: &mut PgConnection,
        code: &str,
        on: chrono::NaiveDate,
    ) -> RepositoryResult<Option<(bigdecimal::BigDecimal, chrono::NaiveDate)>>;
    /// The accounts of a realised exchange gain and loss (the pack's, set
    /// in the currency settings).
    async fn exchange_accounts(
        &self,
        conn: &mut PgConnection,
    ) -> RepositoryResult<Option<ExchangeAccounts>>;
}

/// The accounts of realised exchange differences (Odoo: the gain and loss
/// accounts of the exchange difference journal).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExchangeAccounts {
    pub gain: Uuid,
    pub loss: Uuid,
}

static CURRENCY_RATES: OnceLock<Box<dyn CurrencyRates>> = OnceLock::new();

/// Registers foreign currencies; a second call is ignored.
pub fn register_currency_rates(hook: Box<dyn CurrencyRates>) {
    let _ = CURRENCY_RATES.set(hook);
}

/// Foreign currencies, if built in.
pub fn currency_rates() -> Option<&'static dyn CurrencyRates> {
    CURRENCY_RATES.get().map(|hook| hook.as_ref())
}

static BANK_MATCHING: OnceLock<Box<dyn BankMatching>> = OnceLock::new();
static PURCHASE_BILLS: OnceLock<Box<dyn PurchaseBills>> = OnceLock::new();
static STOCK_MOVEMENTS: OnceLock<Box<dyn StockMovements>> = OnceLock::new();

/// Registers the bank matching of payments; a second call is ignored.
pub fn register_bank_matching(hook: Box<dyn BankMatching>) {
    let _ = BANK_MATCHING.set(hook);
}

/// Registers what runs after a stock movement; a second call is ignored.
pub fn register_stock_movements(hook: Box<dyn StockMovements>) {
    let _ = STOCK_MOVEMENTS.set(hook);
}

/// Registers the three-way match of purchase orders; a second call is
/// ignored.
pub fn register_purchase_bills(hook: Box<dyn PurchaseBills>) {
    let _ = PURCHASE_BILLS.set(hook);
}

/// The three-way match of purchase orders, if built in.
pub fn purchase_bills() -> Option<&'static dyn PurchaseBills> {
    PURCHASE_BILLS.get().map(|hook| hook.as_ref())
}

/// After a purchase document is made final in the active company of
/// `claims`.
pub async fn after_purchase_bill<A: PoolManager>(app_state: &Arc<A>, claims: &Claims) {
    let Some(hook) = PURCHASE_BILLS.get() else {
        return;
    };
    let Some(tenant) = claims.active_tenant() else {
        return;
    };
    let Ok(pool) = app_state.get_tenant_pool(tenant) else {
        return;
    };
    hook.after_finalize(&pool, claims.sub()).await;
}

/// The bank matching of payments, if built in.
pub fn bank_matching() -> Option<&'static dyn BankMatching> {
    BANK_MATCHING.get().map(|hook| hook.as_ref())
}

/// The status of payments after bank allocations change; nothing without
/// payments in the build.
pub async fn sync_payments(conn: &mut PgConnection, actor: Option<Uuid>) -> RepositoryResult<()> {
    match bank_matching() {
        Some(hook) => hook.sync(conn, actor).await,
        None => Ok(()),
    }
}

/// After a stock movement in the active company of `claims`.
pub async fn after_stock_movement<A: PoolManager>(app_state: &Arc<A>, claims: &Claims) {
    let Some(hook) = STOCK_MOVEMENTS.get() else {
        return;
    };
    let Some(tenant) = claims.active_tenant() else {
        return;
    };
    let Ok(pool) = app_state.get_tenant_pool(tenant) else {
        return;
    };
    hook.after_movement(&pool, claims.sub()).await;
}
