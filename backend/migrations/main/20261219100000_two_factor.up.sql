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

-- Step R4c (decision 17): two-factor login, required for the
-- bedrijfsbeheerder and the systeembeheerder (docs/access-control.md).
--
-- The TOTP secret is stored encrypted (AES-256-GCM, key from the server
-- configuration); the upstream plain column `mfa_secret` is emptied by the
-- server the first time it reads a secret from it.
ALTER TABLE users
    ADD COLUMN mfa_secret_enc         bytea,
    -- A secret being set up, not yet confirmed with a code.
    ADD COLUMN mfa_pending_secret_enc bytea,
    -- The last time step accepted: a code is used once (no replay).
    ADD COLUMN mfa_last_step          bigint,
    -- Wrong codes in a row; at 5 the second factor is locked for 15 minutes.
    ADD COLUMN mfa_failures           integer NOT NULL DEFAULT 0,
    ADD COLUMN mfa_locked_until       timestamptz,
    -- Since when a role (bedrijfsbeheerder somewhere, or systeembeheerder)
    -- requires the second factor; the start of the grace period.
    ADD COLUMN mfa_required_at        timestamptz;

-- Who needs it from now: the systeembeheerders and the creators of the
-- companies (bedrijfsbeheerder from R1). The checks record the others at
-- their first request as bedrijfsbeheerder; a user without such a role any
-- more is cleared when the setup screen asks.
UPDATE users SET mfa_required_at = now()
WHERE deleted_at IS NULL
  AND (is_instance_admin OR id IN (SELECT created_by FROM tenants WHERE deleted_at IS NULL));

-- Recovery codes: shown once, stored as hashes, each used once.
CREATE TABLE mfa_recovery_codes
(
    id         uuid PRIMARY KEY     DEFAULT uuidv7(),
    user_id    uuid        NOT NULL REFERENCES users (id),
    code_hash  bytea       NOT NULL UNIQUE CHECK (length(code_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    used_at    timestamptz
);

CREATE INDEX idx_mfa_recovery_codes_user ON mfa_recovery_codes (user_id);

-- The command line can reset a user's second factor (break glass).
ALTER TABLE instance_audit DROP CONSTRAINT instance_audit_event_check;
ALTER TABLE instance_audit ADD CONSTRAINT instance_audit_event_check CHECK (event IN
    ('instance_admin_granted', 'instance_admin_revoked', 'recovery_grant', 'two_factor_reset'));
