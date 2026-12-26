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

DELETE FROM company_modules WHERE module = 'approvals';

DROP TRIGGER approval_requests_on_integration ON integrations;
DROP FUNCTION approval_requests_on_integration();
DROP TRIGGER approval_requests_on_key ON api_keys;
DROP FUNCTION approval_requests_on_key();
DROP FUNCTION approval_requests_cancel(uuid, uuid, uuid, text);
DROP TABLE approval_requests;
DROP FUNCTION outbox_approval_requests();
DROP FUNCTION approval_requests_guard();
DROP TABLE approval_integration_modes;
DROP TABLE approval_policies;
DROP TABLE approval_settings;

-- The audit log is append-only and its entries are evidence: none is
-- deleted or changed. When approval entries exist, their events stay
-- allowed so they keep their meaning; otherwise the check is as before.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM access_audit WHERE event LIKE 'approval\_%') THEN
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
    END IF;
END
$$;
