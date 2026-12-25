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

-- Integrations and their API keys (docs/integrations.md, decision 32 of
-- docs/access-control.md). An integration is a principal of the company
-- like a user without a login: a row in users (kind 'integration', so the
-- foreign keys of the records it makes hold) with roles in user_roles.
-- Existing rows are people: the default.
ALTER TABLE users
    ADD COLUMN kind varchar(16) NOT NULL DEFAULT 'person'
        CHECK (kind IN ('person', 'integration'));

CREATE TABLE integrations
(
    id            uuid PRIMARY KEY REFERENCES users (id),
    name          varchar(100) NOT NULL CHECK (btrim(name) <> ''),
    description   text         NOT NULL DEFAULT '',
    active        boolean      NOT NULL DEFAULT true,
    created_by_id uuid         NOT NULL REFERENCES users (id),
    created_at    timestamptz  NOT NULL DEFAULT now(),
    updated_at    timestamptz  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_integrations_name ON integrations (lower(name));

-- An integration's user row is never a person's.
CREATE FUNCTION integrations_user_kind() RETURNS trigger AS
$$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM users WHERE id = NEW.id AND kind = 'integration') THEN
        RAISE EXCEPTION 'An integration needs a user row of kind integration';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER integrations_user_kind
    BEFORE INSERT OR UPDATE OF id
    ON integrations
    FOR EACH ROW
EXECUTE FUNCTION integrations_user_kind();

-- The key's secret is stored as its SHA-256 only; the prefix finds it.
CREATE TABLE api_keys
(
    id             uuid PRIMARY KEY      DEFAULT uuidv7(),
    integration_id uuid         NOT NULL REFERENCES integrations (id),
    name           varchar(100) NOT NULL CHECK (btrim(name) <> ''),
    prefix         varchar(12)  NOT NULL UNIQUE CHECK (prefix ~ '^[0-9a-f]{12}$'),
    secret_hash    bytea        NOT NULL CHECK (length(secret_hash) = 32),
    scopes         text[]       NOT NULL CHECK (cardinality(scopes) > 0),
    ip_allowlist   cidr[]       NOT NULL DEFAULT '{}',
    expires_at     timestamptz,
    revoked_at     timestamptz,
    revoked_by_id  uuid REFERENCES users (id),
    last_used_at   timestamptz,
    created_by_id  uuid         NOT NULL REFERENCES users (id),
    created_at     timestamptz  NOT NULL DEFAULT now()
);

CREATE INDEX idx_api_keys_integration ON api_keys (integration_id);

-- A key never changes what it grants, and a revoked key stays revoked.
CREATE FUNCTION api_keys_guard() RETURNS trigger AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'An API key is revoked, never deleted';
    END IF;
    IF NEW.integration_id <> OLD.integration_id OR NEW.prefix <> OLD.prefix
        OR NEW.secret_hash <> OLD.secret_hash OR NEW.scopes <> OLD.scopes
        OR NEW.ip_allowlist <> OLD.ip_allowlist
        OR NEW.expires_at IS DISTINCT FROM OLD.expires_at
        OR NEW.created_by_id <> OLD.created_by_id OR NEW.created_at <> OLD.created_at THEN
        RAISE EXCEPTION 'An API key cannot be changed; revoke it and create a new one';
    END IF;
    IF OLD.revoked_at IS NOT NULL AND (NEW.revoked_at IS DISTINCT FROM OLD.revoked_at
        OR NEW.revoked_by_id IS DISTINCT FROM OLD.revoked_by_id) THEN
        RAISE EXCEPTION 'A revoked API key stays revoked';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER api_keys_guard
    BEFORE UPDATE OR DELETE
    ON api_keys
    FOR EACH ROW
EXECUTE FUNCTION api_keys_guard();

-- The audit log records what integrations do and what is done to them.
ALTER TABLE access_audit DROP CONSTRAINT access_audit_actor_kind_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_actor_kind_check CHECK (actor_kind IN
    ('user', 'migration', 'instance_admin', 'cli', 'system', 'mcp', 'integration'));
ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
    ('role_created', 'role_changed', 'role_deleted', 'role_granted',
     'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
     'member_removed', 'member_blocked', 'member_unblocked',
     'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
     'sod_refused', 'integration_created', 'integration_changed',
     'api_key_created', 'api_key_revoked', 'webhook_created',
     'webhook_changed', 'webhook_deleted', 'data_export'));

-- The module of the integrations (ADR 0017): active, as every module for
-- the companies that exist; nothing happens until a key is made.
INSERT INTO company_modules (module, active) VALUES ('integrations', true)
ON CONFLICT (module) DO NOTHING;
