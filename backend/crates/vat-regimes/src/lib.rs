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

//! Special VAT regimes (docs/vat-regimes.md): the margin scheme for
//! second-hand goods and the import VAT of goods from outside the EU,
//! recorded from the customs declaration. The co-contractor regime
//! (medecontractant) needs no code of its own: it is category AE with the
//! reverse-charge flag of purchases, mapped by the country pack.
//!
//! The crate `obvia-vat-regimes` (ADR 0017) holds the import declarations
//! (screens, routes, posting). The margin calculation and the grids of an
//! import declaration are part of the VAT engine in the core
//! (`tenant::vat_return::margin`, `tenant::vat_return::imports`), because
//! the sales posting and the VAT return read them in every build.

pub mod imports;

#[cfg(test)]
mod db_tests;

use obvia::common::database::PoolManager;
use obvia::common::error::RepositoryResult;
use std::sync::Arc;
use uuid::Uuid;

/// The repository of the import declarations of a company.
pub trait ImportDeclarationsRepoProvider {
    fn import_declarations_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn imports::repository::ImportDeclarationsRepository + Send + Sync>>;
}

impl<T: PoolManager + ?Sized> ImportDeclarationsRepoProvider for T {
    fn import_declarations_repo(
        &self,
        tenant_id: Uuid,
    ) -> RepositoryResult<Arc<dyn imports::repository::ImportDeclarationsRepository + Send + Sync>>
    {
        Ok(self.get_tenant_pool(tenant_id)?)
    }
}

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::imports::handler::list,
    crate::imports::handler::get,
    crate::imports::handler::create,
    crate::imports::handler::update,
    crate::imports::handler::delete,
    crate::imports::handler::finalize,
))]
pub struct ApiDoc;
