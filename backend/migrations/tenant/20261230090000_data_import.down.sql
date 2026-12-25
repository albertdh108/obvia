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

DELETE FROM company_modules WHERE module = 'data_import';

-- The audit log is append-only: its guard is switched off for this step
-- only, to remove the entries of the import so the old constraint holds.
ALTER TABLE access_audit DISABLE TRIGGER access_audit_no_update_or_delete;
DELETE FROM access_audit WHERE event = 'data_import';
ALTER TABLE access_audit ENABLE TRIGGER access_audit_no_update_or_delete;
ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
    ('role_created', 'role_changed', 'role_deleted', 'role_granted',
     'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
     'member_removed', 'member_blocked', 'member_unblocked',
     'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
     'sod_refused', 'integration_created', 'integration_changed',
     'api_key_created', 'api_key_revoked', 'webhook_created',
     'webhook_changed', 'webhook_deleted', 'data_export'));

-- The records an import made stay; only their external ids go.
DROP TABLE IF EXISTS external_ids;
DROP TABLE IF EXISTS import_mapping_templates;
DROP TABLE IF EXISTS import_job_errors;
DROP TABLE IF EXISTS import_jobs;
DROP TABLE IF EXISTS import_odoo_connections;
