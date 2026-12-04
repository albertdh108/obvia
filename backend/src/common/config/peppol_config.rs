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

//! The optional `[peppol]` section: the access point provider of the
//! installation. Without it Obvia uses a local stand-in that sends nothing.

use serde::Deserialize;
use std::fmt::Debug;

use crate::common::types::Password;

#[derive(Clone, Deserialize, PartialEq)]
pub struct PeppolConfig {
    /// `recommand` (the only one for now).
    pub provider: String,
    pub key_id: String,
    pub secret: String,
    /// e.g. `https://app.recommand.eu`
    pub base_url: String,
    /// True: the provider's test environment (playground); nothing goes
    /// over the real network.
    #[serde(default = "default_playground")]
    pub playground: bool,
}

fn default_playground() -> bool {
    true
}

impl Debug for PeppolConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeppolConfig")
            .field("provider", &self.provider)
            .field("key_id", &self.key_id)
            .field("secret", &Password::HIDDEN_PASSWORD)
            .field("base_url", &self.base_url)
            .field("playground", &self.playground)
            .finish()
    }
}
