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

DELETE FROM company_modules WHERE module = 'mcp';

-- The audit log is append-only and its entries are evidence: none is
-- deleted or changed. If MCP tool calls were logged, the event stays
-- allowed so they keep their meaning; otherwise the check is as before
-- this migration. The refusals of MCP calls are 'denied' entries anyway
-- (with "channel": "mcp" in their detail).
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM access_audit WHERE event = 'mcp_tool_call') THEN
        ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
        ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
            ('role_created', 'role_changed', 'role_deleted', 'role_granted',
             'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
             'member_removed', 'member_blocked', 'member_unblocked',
             'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
             'sod_refused', 'integration_created', 'integration_changed',
             'api_key_created', 'api_key_revoked', 'webhook_created',
             'webhook_changed', 'webhook_deleted', 'data_export', 'data_import'));
    END IF;
END
$$;

DROP TABLE mcp_settings;
