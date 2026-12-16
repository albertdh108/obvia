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

//! Routes of a feature only some packs have (a Belgian report, the CODA
//! import) refuse companies whose pack lacks it. Layered inside
//! `require_auth`, which puts the claims in the request.

use crate::common::AppStateInterface;
use crate::common::error::v2::AppError;
use crate::countries::{CountryPack, company_pack};
use crate::manager::auth::dto::claims::Claims;
use crate::tenant::accounting_error::AccountingServiceError;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

pub const UNAVAILABLE: &str = "Ez a funkció nem érhető el a cég országában";

/// What a route needs from the company's pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// A report of [`crate::countries::REPORTS`].
    Report(&'static str),
    /// A bank statement format.
    BankFormat(&'static str),
    /// Any bank statement format (the import reads the one of the file).
    BankImport,
}

impl Feature {
    pub fn in_pack(self, pack: &dyn CountryPack) -> bool {
        match self {
            Feature::Report(key) => pack.reports().contains(&key),
            Feature::BankFormat(key) => pack.bank_formats().contains(&key),
            Feature::BankImport => !pack.bank_formats().is_empty(),
        }
    }
}

/// Passes the request on when the company's pack has the feature.
pub async fn require_feature<A: AppStateInterface>(
    State((app_state, feature)): State<(Arc<A>, Feature)>,
    request: Request,
    next: Next,
) -> Response {
    // The route test probes every route's permission, whatever the pack.
    #[cfg(test)]
    if request
        .extensions()
        .get::<crate::access::layer::Probe>()
        .is_some()
    {
        return next.run(request).await;
    }
    // Without a tenant the handler refuses the request itself.
    let Some(tenant_id) = request
        .extensions()
        .get::<Claims>()
        .and_then(Claims::active_tenant)
    else {
        return next.run(request).await;
    };
    let refused = match company_pack(&*app_state, tenant_id).await {
        Ok(pack) if feature.in_pack(pack) => return next.run(request).await,
        Ok(_) => AccountingServiceError::Rule(UNAVAILABLE),
        Err(e) => AccountingServiceError::Repository(e),
    };
    let error = AppError::from(refused);
    error.notify_admin_if_internal(app_state).await;
    error.into_response()
}
