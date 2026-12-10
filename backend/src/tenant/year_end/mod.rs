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

//! Closing a fiscal year: the allocation of the result (accounts 69/79),
//! the closing and the opening entry of the next year; the balances carried
//! over the years. See docs/year-end.md (9a).

pub mod dto;
pub mod handler;
pub mod ledger;
pub mod model;
pub mod repository;
pub mod routes;
pub mod rules;
pub mod service;

#[cfg(test)]
mod tests;
