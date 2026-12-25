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

/// The data import (`[migration]` in the config file; the section and each
/// key are optional): uploads of CSV, XLSX and UBL files and the import
/// from Odoo (`docs/migration.md`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct MigrationConfig {
    /// Where uploaded files and files fetched from Odoo wait for their
    /// import (a folder of the server; they hold business records of a
    /// company: keep it out of shared storage). A file is deleted when its
    /// import is done or deleted, and after `keep_days` in any case.
    pub upload_dir: String,
    /// The largest file accepted, in megabytes.
    pub max_file_mb: u64,
    /// The most rows (data lines) one import may hold.
    pub max_rows: u64,
    /// Days an uploaded file is kept when its import is not executed.
    pub keep_days: u32,
    /// Seconds an Odoo server has to answer one call.
    pub odoo_timeout_secs: u64,
    /// Development only: allow `http://` and Odoo servers in private,
    /// loopback and link-local ranges (the same SSRF guard as webhooks).
    /// Never on a server reachable from outside.
    pub allow_local_odoo: bool,
}

impl Default for MigrationConfig {
    fn default() -> Self {
        MigrationConfig {
            upload_dir: "data/imports".into(),
            max_file_mb: 50,
            max_rows: 100_000,
            keep_days: 7,
            odoo_timeout_secs: 60,
            allow_local_odoo: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_the_section_or_a_key() {
        let parsed: MigrationConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(parsed.max_file_mb, 50);
        assert_eq!(parsed.max_rows, 100_000);
        assert!(!parsed.allow_local_odoo);
        let parsed: MigrationConfig =
            serde_json::from_str(r#"{"max_rows": 10, "allow_local_odoo": true}"#).unwrap();
        assert_eq!(parsed.max_rows, 10);
        assert!(parsed.allow_local_odoo);
    }
}
