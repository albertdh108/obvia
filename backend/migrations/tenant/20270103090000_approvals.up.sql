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

-- Human approval of sensitive actions of integrations (docs/approvals.md,
-- decision 37 proposed). A request of an API key (through /api/v1 or MCP)
-- to an operation the company's policy names is not run: it is stored
-- here, and a person approves or rejects it. Only additions: no existing
-- row changes.

-- The company's settings: how long a request waits for a decision.
CREATE TABLE approval_settings
(
    id            boolean PRIMARY KEY DEFAULT true CHECK (id),
    expiry_days   integer     NOT NULL DEFAULT 7 CHECK (expiry_days BETWEEN 1 AND 30),
    updated_by_id uuid REFERENCES users (id),
    updated_at    timestamptz NOT NULL DEFAULT now()
);
INSERT INTO approval_settings DEFAULT VALUES;

-- The policy per operation of version 1 ('POST /invoices/finalize'). No
-- row: the default of the code (crate obvia-approvals, OPERATIONS).
CREATE TABLE approval_policies
(
    operation     varchar(80) PRIMARY KEY,
    required      boolean     NOT NULL,
    -- Only above this amount (excluding VAT), for the operations that have
    -- one; NULL: always.
    min_amount    numeric(15, 2) CHECK (min_amount IS NULL OR min_amount >= 0),
    updated_by_id uuid        NOT NULL REFERENCES users (id),
    updated_at    timestamptz NOT NULL DEFAULT now()
);

-- Per integration: the company policy (no row) or every write.
CREATE TABLE approval_integration_modes
(
    integration_id uuid PRIMARY KEY REFERENCES integrations (id),
    mode           varchar(16) NOT NULL CHECK (mode IN ('company', 'always')),
    updated_by_id  uuid        NOT NULL REFERENCES users (id),
    updated_at     timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE approval_requests
(
    id              uuid PRIMARY KEY      DEFAULT uuidv7(),
    integration_id  uuid         NOT NULL REFERENCES integrations (id),
    key_id          uuid         NOT NULL REFERENCES api_keys (id),
    channel         varchar(8)   NOT NULL CHECK (channel IN ('api', 'mcp')),
    method          varchar(8)   NOT NULL CHECK (method IN ('POST', 'PUT')),
    path            varchar(200) NOT NULL,
    -- The body exactly as received, and its hash: what runs on approval.
    body            bytea        NOT NULL,
    body_sha256     bytea        NOT NULL CHECK (length(body_sha256) = 32),
    -- What the approver reads (document, contact, amount), made when the
    -- request came in.
    summary         jsonb        NOT NULL DEFAULT '{}'::jsonb,
    idempotency_key varchar(255),
    -- Why it needs approval: the operation's policy, its amount, or the
    -- integration's mode.
    reason          varchar(16)  NOT NULL CHECK (reason IN ('policy', 'amount', 'integration')),
    status          varchar(16)  NOT NULL DEFAULT 'pending' CHECK (status IN
        ('pending', 'executing', 'executed', 'failed', 'rejected', 'expired', 'cancelled', 'unknown')),
    requested_at    timestamptz  NOT NULL DEFAULT now(),
    expires_at      timestamptz  NOT NULL,
    decided_by_id   uuid REFERENCES users (id),
    decided_at      timestamptz,
    decision_note   text         NOT NULL DEFAULT '' CHECK (char_length(decision_note) <= 1000),
    -- The answer of the operation when it ran.
    result_status   smallint,
    result_body     jsonb,
    finished_at     timestamptz,
    CHECK (expires_at > requested_at),
    -- Four eyes: the integration never decides on its own request.
    CHECK (decided_by_id IS NULL OR decided_by_id <> integration_id),
    CHECK ((status = 'pending') = (decided_at IS NULL)),
    -- A person approved (and the operation ran) or rejected.
    CHECK ((status IN ('executing', 'executed', 'failed', 'unknown', 'rejected')) = (decided_by_id IS NOT NULL)),
    CHECK ((status IN ('executed', 'failed')) = (finished_at IS NOT NULL AND result_status IS NOT NULL))
);

-- A retry with the same idempotency key finds its request again.
CREATE UNIQUE INDEX idx_approval_requests_idempotency
    ON approval_requests (integration_id, idempotency_key) WHERE idempotency_key IS NOT NULL;
CREATE INDEX idx_approval_requests_status ON approval_requests (status, expires_at);
CREATE INDEX idx_approval_requests_key ON approval_requests (key_id) WHERE status = 'pending';

-- What ran is what was asked: the request never changes, only its
-- decision and its outcome, forward; it is never deleted. The approver is
-- a person.
CREATE FUNCTION approval_requests_guard() RETURNS trigger AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'An approval request is never deleted';
    END IF;
    IF NEW.integration_id <> OLD.integration_id OR NEW.key_id <> OLD.key_id
        OR NEW.channel <> OLD.channel OR NEW.method <> OLD.method OR NEW.path <> OLD.path
        OR NEW.body <> OLD.body OR NEW.body_sha256 <> OLD.body_sha256
        OR NEW.summary <> OLD.summary OR NEW.idempotency_key IS DISTINCT FROM OLD.idempotency_key
        OR NEW.reason <> OLD.reason OR NEW.requested_at <> OLD.requested_at
        OR NEW.expires_at <> OLD.expires_at THEN
        RAISE EXCEPTION 'An approval request cannot be changed';
    END IF;
    IF NEW.status <> OLD.status AND NOT (
        (OLD.status = 'pending' AND NEW.status IN ('executing', 'rejected', 'expired', 'cancelled'))
            OR (OLD.status = 'executing' AND NEW.status IN ('executed', 'failed', 'unknown'))) THEN
        RAISE EXCEPTION 'An approval request cannot go from % to %', OLD.status, NEW.status;
    END IF;
    IF OLD.status <> 'pending' AND (NEW.decided_by_id IS DISTINCT FROM OLD.decided_by_id
        OR NEW.decided_at IS DISTINCT FROM OLD.decided_at OR NEW.decision_note <> OLD.decision_note) THEN
        RAISE EXCEPTION 'A decision cannot be changed';
    END IF;
    IF OLD.finished_at IS NOT NULL AND (NEW.result_status IS DISTINCT FROM OLD.result_status
        OR NEW.result_body IS DISTINCT FROM OLD.result_body OR NEW.finished_at <> OLD.finished_at) THEN
        RAISE EXCEPTION 'The outcome of an approval request cannot be changed';
    END IF;
    IF NEW.decided_by_id IS NOT NULL AND NEW.decided_by_id IS DISTINCT FROM OLD.decided_by_id
        AND NOT EXISTS (SELECT 1 FROM users WHERE id = NEW.decided_by_id AND kind = 'person') THEN
        RAISE EXCEPTION 'Only a person decides on an approval request';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER approval_requests_guard
    BEFORE UPDATE OR DELETE
    ON approval_requests
    FOR EACH ROW
EXECUTE FUNCTION approval_requests_guard();

-- The event approval.decided (docs/webhooks.md), in the transaction of the
-- decision or the outcome: for the integration that asked only (its id is
-- in the data, the delivery sends it to that integration's webhooks).
CREATE FUNCTION outbox_approval_requests() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF NEW.status = OLD.status OR NEW.status IN ('pending', 'executing') THEN
        RETURN NULL;
    END IF;
    PERFORM outbox_emit('approval.decided', 'approval', NEW.id,
                        jsonb_build_object('id', NEW.id, 'integration_id', NEW.integration_id,
                                           'operation', NEW.method || ' ' || NEW.path,
                                           'status', NEW.status, 'result_status', NEW.result_status,
                                           'decided_at', NEW.decided_at, 'finished_at', NEW.finished_at));
    RETURN NULL;
END
$$;

CREATE TRIGGER outbox_approval_requests
    AFTER UPDATE OF status
    ON approval_requests
    FOR EACH ROW
EXECUTE FUNCTION outbox_approval_requests();

-- Revoking a key, or making its integration inactive, cancels its waiting
-- requests, in the same transaction, with an audit entry for each.
CREATE FUNCTION approval_requests_cancel(p_integration uuid, p_key uuid, p_actor uuid, p_reason text)
    RETURNS void
    LANGUAGE plpgsql AS
$$
DECLARE
    r record;
BEGIN
    FOR r IN UPDATE approval_requests
        SET status = 'cancelled', decided_at = now(), decision_note = p_reason
        WHERE status = 'pending'
          AND integration_id = p_integration
          AND (p_key IS NULL OR key_id = p_key)
        RETURNING id, method, path
        LOOP
            INSERT INTO access_audit (actor_user_id, actor_kind, event, subject_user_id, detail)
            VALUES (p_actor, CASE WHEN p_actor IS NULL THEN 'system' ELSE 'user' END,
                    'approval_cancelled', p_integration,
                    jsonb_build_object('approval_id', r.id, 'operation', r.method || ' ' || r.path,
                                       'reason', p_reason));
        END LOOP;
END
$$;

CREATE FUNCTION approval_requests_on_key() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF OLD.revoked_at IS NULL AND NEW.revoked_at IS NOT NULL THEN
        PERFORM approval_requests_cancel(NEW.integration_id, NEW.id, NEW.revoked_by_id, 'key_revoked');
    END IF;
    RETURN NULL;
END
$$;

CREATE TRIGGER approval_requests_on_key
    AFTER UPDATE OF revoked_at
    ON api_keys
    FOR EACH ROW
EXECUTE FUNCTION approval_requests_on_key();

CREATE FUNCTION approval_requests_on_integration() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF OLD.active AND NOT NEW.active THEN
        PERFORM approval_requests_cancel(NEW.id, NULL, NULL, 'integration_inactive');
    END IF;
    RETURN NULL;
END
$$;

CREATE TRIGGER approval_requests_on_integration
    AFTER UPDATE OF active
    ON integrations
    FOR EACH ROW
EXECUTE FUNCTION approval_requests_on_integration();

-- Every step is in the audit log.
ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
    ('role_created', 'role_changed', 'role_deleted', 'role_granted',
     'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
     'member_removed', 'member_blocked', 'member_unblocked',
     'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
     'sod_refused', 'integration_created', 'integration_changed',
     'api_key_created', 'api_key_revoked', 'webhook_created',
     'webhook_changed', 'webhook_deleted', 'data_export', 'data_import',
     'mcp_tool_call', 'approval_requested', 'approval_approved',
     'approval_rejected', 'approval_executed', 'approval_expired',
     'approval_cancelled', 'approval_policy_changed'));

-- The module (ADR 0017): active, as every module for the companies that
-- exist; it does nothing until a key calls an operation of the policy.
INSERT INTO company_modules (module, active) VALUES ('approvals', true)
ON CONFLICT (module) DO NOTHING;
