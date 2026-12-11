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

//! Annual accounts for the National Bank (CBSO): the models m87-f, m81-f,
//! m07-f and m01-f, figures from the books mapped to rubric codes, rubrics
//! typed in, PDF and XBRL. See docs/year-end.md, section 9d.

pub mod dto;
pub mod figures;
pub mod handler;
pub mod model;
pub mod pack;
pub mod repository;
pub mod routes;
pub mod service;
#[cfg(test)]
pub(crate) mod tests;
pub mod xbrl;
