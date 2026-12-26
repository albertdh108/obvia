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

/// The MCP server (`[mcp]` in the config file; the section and each key
/// are optional): the Model Context Protocol endpoint `/mcp` for AI
/// clients, with the rights of an API key (`docs/mcp.md`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct McpConfig {
    /// Host names (with an optional port) the endpoint answers to, besides
    /// `server.public_base_url` and the loopback names; another `Host`
    /// header gets 403 (DNS rebinding).
    pub allowed_hosts: Vec<String>,
    /// Origins (`https://host[:port]`) a browser may call the endpoint
    /// from, besides `https://<server.public_base_url>`; a request with
    /// another `Origin` header gets 403. Clients outside a browser send no
    /// `Origin`.
    pub allowed_origins: Vec<String>,
    /// The page size of a list tool when the call names none.
    pub default_page_size: u32,
    /// The largest page size a list tool accepts.
    pub max_page_size: u32,
    /// The largest tool result (the JSON of its data, or a PDF): a list
    /// is cut to the records that fit, anything else larger is refused.
    pub max_result_bytes: usize,
    /// The largest JSON-RPC request body.
    pub max_request_bytes: usize,
}

impl Default for McpConfig {
    fn default() -> Self {
        McpConfig {
            allowed_hosts: Vec::new(),
            allowed_origins: Vec::new(),
            default_page_size: 25,
            max_page_size: 100,
            max_result_bytes: 256 * 1024,
            max_request_bytes: 1024 * 1024,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_the_section_or_a_key() {
        let parsed: McpConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(parsed.max_page_size, 100);
        assert_eq!(parsed.default_page_size, 25);
        assert_eq!(parsed.max_result_bytes, 256 * 1024);
        assert!(parsed.allowed_hosts.is_empty());
        let parsed: McpConfig =
            serde_json::from_str(r#"{"allowed_hosts": ["erp.example.com"], "max_page_size": 50}"#)
                .unwrap();
        assert_eq!(parsed.allowed_hosts, vec!["erp.example.com"]);
        assert_eq!(parsed.max_page_size, 50);
    }
}
