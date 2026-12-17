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

-- The systeembeheerder of the instance (docs/access-control.md, decisions
-- 14 and 15): set from the server's command line, never from a screen.
ALTER TABLE users
    ADD COLUMN is_instance_admin boolean NOT NULL DEFAULT false;

-- A membership is active once it exists: there is no invitation flow
-- (invitations get a table of their own in R4a), and the column was never
-- written, so every row still had the upstream default 'pending'. The
-- access checks read only active memberships (docs/access-control.md).
UPDATE user_tenants SET status = 'active' WHERE status = 'pending';
ALTER TABLE user_tenants ALTER COLUMN status SET DEFAULT 'active';

-- Actions of the systeembeheerder and of the command line. Append-only.
-- The triggers guard against mistakes, not against a compromised
-- application.
CREATE TABLE instance_audit
(
    id              uuid PRIMARY KEY     DEFAULT uuidv7(),
    at              timestamptz NOT NULL DEFAULT now(),
    actor_user_id   uuid REFERENCES users (id),
    actor_kind      varchar(16) NOT NULL CHECK (actor_kind IN ('cli', 'instance_admin')),
    event           varchar(32) NOT NULL CHECK (event IN
        ('instance_admin_granted', 'instance_admin_revoked', 'recovery_grant')),
    subject_user_id uuid REFERENCES users (id),
    tenant_id       uuid REFERENCES tenants (id),
    detail          jsonb       NOT NULL DEFAULT '{}'::jsonb,
    CHECK (actor_kind <> 'instance_admin' OR actor_user_id IS NOT NULL)
);

CREATE INDEX idx_instance_audit_at ON instance_audit (at);

CREATE FUNCTION instance_audit_append_only() RETURNS trigger AS
$$
BEGIN
    RAISE EXCEPTION 'The instance audit log cannot be changed';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER instance_audit_no_update_or_delete
    BEFORE UPDATE OR DELETE
    ON instance_audit
    FOR EACH ROW
EXECUTE FUNCTION instance_audit_append_only();

CREATE TRIGGER instance_audit_no_truncate
    BEFORE TRUNCATE
    ON instance_audit
    FOR EACH STATEMENT
EXECUTE FUNCTION instance_audit_append_only();
