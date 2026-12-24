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

//! The VAT grids of an import declaration (docs/vat-regimes.md): read by
//! the VAT return engine when it records or recomputes the grids of an
//! entry, so it stays in the core while the import declarations
//! themselves are the crate `obvia-vat-regimes` (ADR 0017).

use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::vat_return::pack::{Grids, ImportFacts, Pack};
use bigdecimal::BigDecimal;
use sqlx::PgConnection;
use uuid::Uuid;

/// The import VAT is deferred, but the company's country pack has no grids
/// for it.
pub const UNMAPPED_IMPORT: &str =
    "Az import áfa fordított adózására az ország áfabevallásában nincs rovat";

/// The grids of the customs declaration posted as `entry_id`, if it is one.
pub async fn entry_grids(
    conn: &mut PgConnection,
    pack: &Pack,
    entry_id: Uuid,
) -> RepositoryResult<Option<Grids>> {
    let row: Option<(bool, BigDecimal, BigDecimal)> = sqlx::query_as(
        "SELECT deferred, vat_base, vat_amount FROM import_declarations WHERE journal_entry_id = $1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((deferred, vat_base, vat)) = row else {
        return Ok(None);
    };
    let facts = ImportFacts {
        deferred,
        vat_base,
        deductible_vat: vat.clone(),
        vat,
    };
    pack.import_grids(&facts)
        .map(Some)
        .ok_or(RepositoryError::VatRule(UNMAPPED_IMPORT))
}
