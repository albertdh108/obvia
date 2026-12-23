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

//! Customs declarations of imports from outside the EU (docs/vat-regimes.md,
//! "Import"): the import VAT as on the declaration, linked to the purchase
//! invoices of the goods, posted when made final and mapped to the VAT
//! return by the country pack (`Pack::import_grids`).

pub mod dto;
pub mod handler;
pub mod model;
pub mod repository;
pub mod routes;
pub mod service;
