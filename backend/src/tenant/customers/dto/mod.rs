/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

pub mod print;
pub mod user_input;

/// Which contacts a selection list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactRole {
    Any,
    Customer,
    Supplier,
}

pub const ROLE_INVALID: &str = "Hibás partner szerep";

impl std::str::FromStr for ContactRole {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim() {
            "" => Ok(ContactRole::Any),
            "customer" => Ok(ContactRole::Customer),
            "supplier" => Ok(ContactRole::Supplier),
            _ => Err(ROLE_INVALID),
        }
    }
}

/// The query of `/api/customers/select_list`; read as text.
#[derive(Debug, Default, serde::Deserialize, utoipa::IntoParams)]
pub struct SelectListQuery {
    /// `customer`, `supplier` or empty for all contacts
    #[serde(default)]
    pub role: String,
}
