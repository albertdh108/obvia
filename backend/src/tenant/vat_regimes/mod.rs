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
//! A bounded module: it depends on the VAT return engine
//! (`tenant::vat_return`), the accounting core and the purchase invoices,
//! and nothing depends on it except the routes, the sales posting (margin
//! VAT) and the VAT return engine (the pure margin calculation), so it can
//! become a crate of its own.

pub mod imports;
pub mod margin;

#[cfg(test)]
mod db_tests;
