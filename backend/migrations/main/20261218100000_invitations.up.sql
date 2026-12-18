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

-- Invitations to a company (docs/access-control.md, step R4a). The token
-- is sent by e-mail and stored only as its SHA-256 hash; it is valid for
-- 7 days and once. The roles are ids in the company database.
CREATE TABLE invitations
(
    id           uuid PRIMARY KEY      DEFAULT uuidv7(),
    tenant_id    uuid         NOT NULL REFERENCES tenants (id),
    email        varchar(255) NOT NULL CHECK (btrim(email) <> ''),
    role_ids     uuid[]       NOT NULL CHECK (cardinality(role_ids) > 0),
    token_hash   bytea        NOT NULL UNIQUE CHECK (length(token_hash) = 32),
    expires_at   timestamptz  NOT NULL,
    invited_by   uuid         NOT NULL REFERENCES users (id),
    created_at   timestamptz  NOT NULL DEFAULT now(),
    sent_count   integer      NOT NULL DEFAULT 1,
    last_sent_at timestamptz  NOT NULL DEFAULT now(),
    accepted_at  timestamptz,
    accepted_by  uuid REFERENCES users (id),
    revoked_at   timestamptz,
    revoked_by   uuid REFERENCES users (id),
    CHECK (accepted_at IS NULL OR revoked_at IS NULL),
    CHECK ((accepted_at IS NULL) = (accepted_by IS NULL)),
    CHECK ((revoked_at IS NULL) = (revoked_by IS NULL))
);

-- One open invitation per company and address.
CREATE UNIQUE INDEX idx_invitations_open
    ON invitations (tenant_id, lower(email))
    WHERE accepted_at IS NULL AND revoked_at IS NULL;
CREATE INDEX idx_invitations_tenant ON invitations (tenant_id);
