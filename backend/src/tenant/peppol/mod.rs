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

//! Peppol e-invoicing of a company (docs/peppol.md): participant
//! identifiers, UBL writer and reader, checks before sending, sending,
//! status refresh, inbox and import, background task.

pub mod build;
pub mod checks;
pub mod dto;
pub mod engine;
pub mod handler;
pub mod identifiers;
pub mod jobs;
pub mod model;
pub mod repository;
pub mod routes;
pub mod service;
pub mod ubl_read;
pub mod ubl_write;

#[cfg(test)]
mod tests;
