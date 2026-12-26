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

//! What the core and the other crates know of the approvals of sensitive
//! requests of integrations (`docs/approvals.md`, crate `obvia-approvals`):
//! the documented answer to a request that waits for a person, so the MCP
//! server can tell an AI client without depending on that crate.
//!
//! A request of an API key that the company's policy names is not run: it
//! answers `202 Accepted` with
//! `{"data": {"code": "approval_required", "approval": {...}}}` and a
//! `Location` of its status at `/api/v1/approvals/get?uuid=<id>`.

/// The `code` of the answer to a request that waits for approval.
pub const APPROVAL_REQUIRED: &str = "approval_required";

/// The operation of version 1 that tells a key the status of its request.
pub const STATUS_PATH: &str = "/approvals/get";

/// Whether an answer (HTTP status and JSON body) is "waits for approval".
pub fn is_approval_required(status: u16, body: &serde_json::Value) -> bool {
    status == 202 && body["data"]["code"] == APPROVAL_REQUIRED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_202_with_the_code_waits_for_approval() {
        let body = serde_json::json!({"data": {"code": "approval_required", "approval": {}}});
        assert!(is_approval_required(202, &body));
        assert!(!is_approval_required(200, &body));
        assert!(!is_approval_required(202, &serde_json::json!({"data": {}})));
    }
}
