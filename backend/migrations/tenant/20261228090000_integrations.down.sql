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

DELETE FROM company_modules WHERE module = 'integrations';

-- What integrations left behind (review of 25 Dec 2026), so the old
-- constraints hold again. The audit log is append-only: its guard is
-- switched off for this step only. An entry by an integration stays, as
-- done by the system with the integration's id in its detail; the entries
-- of the new events (integrations, keys, webhooks, data export) go.
ALTER TABLE access_audit DISABLE TRIGGER access_audit_no_update_or_delete;
UPDATE access_audit
SET actor_kind = 'system',
    detail     = detail || jsonb_build_object('integration_id', actor_user_id)
WHERE actor_kind = 'integration';
DELETE FROM access_audit
WHERE event IN ('integration_created', 'integration_changed', 'api_key_created',
                'api_key_revoked', 'webhook_created', 'webhook_changed',
                'webhook_deleted', 'data_export');
ALTER TABLE access_audit ENABLE TRIGGER access_audit_no_update_or_delete;
ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
    ('role_created', 'role_changed', 'role_deleted', 'role_granted',
     'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
     'member_removed', 'member_blocked', 'member_unblocked',
     'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
     'sod_refused'));
ALTER TABLE access_audit DROP CONSTRAINT access_audit_actor_kind_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_actor_kind_check CHECK (actor_kind IN
    ('user', 'migration', 'instance_admin', 'cli', 'system', 'mcp'));
DROP TABLE api_keys;
DROP FUNCTION api_keys_guard();
DROP TABLE integrations;
-- The integration principals: their roles go; the user row goes too,
-- unless a record still points to it (a contact the integration made),
-- then it stays, without roles and without a membership or login.
DELETE FROM user_roles WHERE user_id IN (SELECT id FROM users WHERE kind = 'integration');
DO
$$
    DECLARE
        u uuid;
    BEGIN
        FOR u IN SELECT id FROM users WHERE kind = 'integration'
            LOOP
                BEGIN
                    DELETE FROM users WHERE id = u;
                EXCEPTION
                    WHEN foreign_key_violation THEN
                        NULL;
                END;
            END LOOP;
    END
$$;
DROP FUNCTION integrations_user_kind();
ALTER TABLE users DROP COLUMN kind;
