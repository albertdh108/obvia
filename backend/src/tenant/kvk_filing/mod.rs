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
//! The KvK filing of a micro or small Dutch company: the balance sheet in
//! the layout of BW Boek 2 art. 395a or model C of the Besluit modellen
//! jaarrekening, with last year's figures, its check and the size class,
//! to type into the KvK portal. See docs/country-nl.md, "Year-end".

pub mod handler;
pub mod layout;
pub mod print;
pub mod repository;
pub mod routes;
pub mod service;
pub mod view;
