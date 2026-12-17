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

use serde::Deserialize;

/// Settings of the whole instance (`[instance]` in the config file; the
/// section and each key are optional).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct InstanceConfig {
    /// Whether any registered user may create a company (decision 16 of
    /// `docs/access-control.md`). Off: only a systeembeheerder may.
    pub allow_self_service_company_creation: bool,
}

impl Default for InstanceConfig {
    fn default() -> Self {
        InstanceConfig {
            allow_self_service_company_creation: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_service_is_on_without_the_section_or_the_key() {
        assert!(InstanceConfig::default().allow_self_service_company_creation);
        let parsed: InstanceConfig = serde_json::from_str("{}").unwrap();
        assert!(parsed.allow_self_service_company_creation);
        let parsed: InstanceConfig =
            serde_json::from_str(r#"{"allow_self_service_company_creation": false}"#).unwrap();
        assert!(!parsed.allow_self_service_company_creation);
    }
}
