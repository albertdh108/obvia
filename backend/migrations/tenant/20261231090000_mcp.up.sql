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

-- The MCP server (docs/mcp.md, decision 34 proposed): per integration,
-- whether its API keys may be used through /mcp, and whether the write
-- tools are offered there. Both off by default: an existing key does not
-- become usable by an AI client until the bedrijfsbeheerder says so.
CREATE TABLE mcp_settings
(
    integration_id uuid PRIMARY KEY REFERENCES integrations (id),
    enabled        boolean     NOT NULL DEFAULT false,
    write_tools    boolean     NOT NULL DEFAULT false,
    updated_by_id  uuid        NOT NULL REFERENCES users (id),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    -- Write tools only where MCP is on.
    CHECK (enabled OR NOT write_tools)
);

-- Every write tool call through MCP is in the audit log (as the
-- integration, never its arguments or the response).
ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
    ('role_created', 'role_changed', 'role_deleted', 'role_granted',
     'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
     'member_removed', 'member_blocked', 'member_unblocked',
     'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
     'sod_refused', 'integration_created', 'integration_changed',
     'api_key_created', 'api_key_revoked', 'webhook_created',
     'webhook_changed', 'webhook_deleted', 'data_export', 'data_import',
     'mcp_tool_call'));

-- The module of the MCP server (ADR 0017): active, as every module for
-- the companies that exist; nothing happens until an integration is
-- enabled for MCP.
INSERT INTO company_modules (module, active) VALUES ('mcp', true)
ON CONFLICT (module) DO NOTHING;
