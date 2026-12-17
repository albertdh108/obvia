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

-- Role-based access control (docs/access-control.md, ADR 0016), step R1:
-- roles, their permissions, the roles of each user and the audit log of
-- the company. Membership stays in the main database (user_tenants).

CREATE TABLE roles
(
    id              uuid PRIMARY KEY     DEFAULT uuidv7(),
    -- Standard roles: the key of the code (bedrijfsbeheerder, ...).
    key             varchar(64) NOT NULL UNIQUE CHECK (key ~ '^[a-z0-9_]+$'),
    name            varchar(255) NOT NULL CHECK (btrim(name) <> ''),
    description     text        NOT NULL DEFAULT '',
    -- Shipped by Obvia, written from the code at start; never edited.
    standard        boolean     NOT NULL DEFAULT false,
    -- Every pair of the catalogue, also of modules added later.
    all_permissions boolean     NOT NULL DEFAULT false,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CHECK (NOT all_permissions OR (standard AND key = 'bedrijfsbeheerder'))
);

CREATE TRIGGER update_updated_at_on_roles_table
    BEFORE UPDATE
    ON roles
    FOR EACH ROW
EXECUTE FUNCTION update_updated_at();

-- Module and action as text; the server writes only pairs of the catalogue
-- in code (backend/src/access/mod.rs).
CREATE TABLE role_permissions
(
    role_id uuid        NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    module  varchar(32) NOT NULL CHECK (module ~ '^[a-z0-9_]+$'),
    action  varchar(16) NOT NULL CHECK (action ~ '^[a-z]+$'),
    PRIMARY KEY (role_id, module, action)
);

-- A user may have several roles; the permissions add up. A role that users
-- still hold cannot be deleted.
CREATE TABLE user_roles
(
    user_id       uuid        NOT NULL REFERENCES users (id),
    role_id       uuid        NOT NULL REFERENCES roles (id) ON DELETE RESTRICT,
    granted_by_id uuid REFERENCES users (id),
    granted_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, role_id)
);

CREATE INDEX idx_user_roles_role_id ON user_roles (role_id);

-- Standard roles change only when the server writes them from the code, in
-- a transaction that sets obvia.access_sync = 'on'. The triggers guard
-- against mistakes (a hand-written query, a bug), not against a compromised
-- application, which can set the same variable.
CREATE FUNCTION access_standard_role_guard() RETURNS trigger AS
$$
DECLARE
    role_id_value uuid;
BEGIN
    IF current_setting('obvia.access_sync', true) IS NOT DISTINCT FROM 'on' THEN
        RETURN COALESCE(NEW, OLD);
    END IF;
    IF TG_TABLE_NAME = 'roles' THEN
        IF (TG_OP <> 'DELETE' AND NEW.standard) OR (TG_OP <> 'INSERT' AND OLD.standard) THEN
            RAISE EXCEPTION 'A standard role cannot be changed; copy it to a custom role';
        END IF;
        RETURN COALESCE(NEW, OLD);
    END IF;
    role_id_value := CASE WHEN TG_OP = 'DELETE' THEN OLD.role_id ELSE NEW.role_id END;
    IF EXISTS (SELECT 1 FROM roles WHERE id = role_id_value AND standard)
        OR (TG_OP = 'UPDATE' AND EXISTS (SELECT 1 FROM roles WHERE id = OLD.role_id AND standard)) THEN
        RAISE EXCEPTION 'The permissions of a standard role cannot be changed; copy it to a custom role';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER roles_standard_guard
    BEFORE INSERT OR UPDATE OR DELETE
    ON roles
    FOR EACH ROW
EXECUTE FUNCTION access_standard_role_guard();

CREATE TRIGGER role_permissions_standard_guard
    BEFORE INSERT OR UPDATE OR DELETE
    ON role_permissions
    FOR EACH ROW
EXECUTE FUNCTION access_standard_role_guard();

-- Permission changes and refused attempts. Append-only (ADR 0004). Never a
-- token, password, body, query string or IP address (decision 13).
CREATE TABLE access_audit
(
    id              uuid PRIMARY KEY     DEFAULT uuidv7(),
    at              timestamptz NOT NULL DEFAULT now(),
    -- No foreign key: a refused user need not be in the company's users.
    actor_user_id   uuid,
    actor_kind      varchar(16) NOT NULL CHECK (actor_kind IN
        ('user', 'migration', 'instance_admin', 'cli', 'system', 'mcp')),
    event           varchar(32) NOT NULL CHECK (event IN
        ('role_created', 'role_changed', 'role_deleted', 'role_granted',
         'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
         'member_removed', 'member_blocked', 'recovery_grant', 'denied',
         'sod_refused')),
    subject_user_id uuid,
    role_id         uuid,
    detail          jsonb       NOT NULL DEFAULT '{}'::jsonb,
    request_id      varchar(64),
    CHECK (actor_kind NOT IN ('user', 'mcp') OR actor_user_id IS NOT NULL)
);

CREATE INDEX idx_access_audit_at ON access_audit (at);
CREATE INDEX idx_access_audit_subject ON access_audit (subject_user_id);

CREATE FUNCTION access_audit_append_only() RETURNS trigger AS
$$
BEGIN
    RAISE EXCEPTION 'The access audit log cannot be changed';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER access_audit_no_update_or_delete
    BEFORE UPDATE OR DELETE
    ON access_audit
    FOR EACH ROW
EXECUTE FUNCTION access_audit_append_only();

CREATE TRIGGER access_audit_no_truncate
    BEFORE TRUNCATE
    ON access_audit
    FOR EACH STATEMENT
EXECUTE FUNCTION access_audit_append_only();

-- Whether the roles of the company are set up: written by the server at
-- every start. Incomplete (a member without a role, no bedrijfsbeheerder,
-- a standard key taken by a custom role) means R2 refuses with a clear
-- message instead of guessing; `problems` says why.
CREATE TABLE access_setup
(
    id         boolean PRIMARY KEY DEFAULT true CHECK (id),
    complete   boolean     NOT NULL,
    problems   jsonb       NOT NULL DEFAULT '[]'::jsonb,
    checked_at timestamptz NOT NULL DEFAULT now()
);
