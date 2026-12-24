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

//! Sales orders and delivery notes (docs/sales-orders.md): the crate
//! `obvia-sales-orders` (ADR 0017). A quote is confirmed into an order
//! here (`/api/quotes/confirm`); a validated delivery note moves stock
//! and calls the core's stock hook.

pub mod delivery_notes;
pub mod sales_orders;

use delivery_notes::repository::DeliveryNotesRepository;
use obvia::common::database::PoolManager;
use obvia::common::error::RepositoryResult;
use sales_orders::repository::SalesOrdersRepository;
use std::sync::Arc;
use uuid::Uuid;

/// The repositories of orders and delivery notes of a company.
pub trait OrderRepoProvider {
    fn sales_orders_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn SalesOrdersRepository + Send + Sync>>;
    fn delivery_notes_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn DeliveryNotesRepository + Send + Sync>>;
}

impl<T: PoolManager + ?Sized> OrderRepoProvider for T {
    fn sales_orders_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn SalesOrdersRepository + Send + Sync>> {
        #[cfg(test)]
        if let Some(repo) = test_repos::SALES_ORDERS.with(|r| r.borrow().clone()) {
            return Ok(repo);
        }
        Ok(self.get_tenant_pool(tenant_id)?)
    }
    fn delivery_notes_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn DeliveryNotesRepository + Send + Sync>> {
        #[cfg(test)]
        if let Some(repo) = test_repos::DELIVERY_NOTES.with(|r| r.borrow().clone()) {
            return Ok(repo);
        }
        Ok(self.get_tenant_pool(tenant_id)?)
    }
}

/// Test only: the mocked repositories of a handler test (the mocked
/// application state of the core cannot know this crate's repositories).
/// A tokio test runs on one thread, so a thread-local is enough.
#[cfg(test)]
pub(crate) mod test_repos {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        pub static SALES_ORDERS: RefCell<Option<Arc<dyn SalesOrdersRepository + Send + Sync>>> =
            const { RefCell::new(None) };
        pub static DELIVERY_NOTES: RefCell<Option<Arc<dyn DeliveryNotesRepository + Send + Sync>>> =
            const { RefCell::new(None) };
    }

    pub fn set_sales_orders(repo: Arc<dyn SalesOrdersRepository + Send + Sync>) {
        SALES_ORDERS.with(|r| *r.borrow_mut() = Some(repo));
    }

    pub fn set_delivery_notes(repo: Arc<dyn DeliveryNotesRepository + Send + Sync>) {
        DELIVERY_NOTES.with(|r| *r.borrow_mut() = Some(repo));
    }
}

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::sales_orders::handler::confirm_quote,
    crate::sales_orders::handler::get,
    crate::sales_orders::handler::list,
    crate::sales_orders::handler::create,
    crate::sales_orders::handler::update,
    crate::sales_orders::handler::delete,
    crate::sales_orders::handler::confirm,
    crate::sales_orders::handler::cancel,
    crate::sales_orders::handler::to_invoice,
    crate::sales_orders::handler::to_delivery,
    crate::sales_orders::handler::print,
    crate::sales_orders::handler::send,
    crate::delivery_notes::handler::get,
    crate::delivery_notes::handler::list,
    crate::delivery_notes::handler::update,
    crate::delivery_notes::handler::delete,
    crate::delivery_notes::handler::validate,
    crate::delivery_notes::handler::cancel,
    crate::delivery_notes::handler::print,
))]
pub struct ApiDoc;
