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

-- The idempotency keys of retried requests (docs/integrations.md,
-- "Idempotency"): per principal (a user or an integration) and key, the
-- hash of the request and, once done, its response. Kept for
-- [integrations] idempotency_ttl_hours (24 by default); the server deletes
-- expired rows. Not a business record: no foreign key, not in the export.
CREATE TABLE idempotency_keys
(
    principal_id          uuid        NOT NULL,
    key                   text        NOT NULL CHECK (length(key) BETWEEN 1 AND 255),
    request_hash          bytea       NOT NULL CHECK (length(request_hash) = 32),
    method                varchar(8)  NOT NULL,
    path                  text        NOT NULL,
    status                varchar(8)  NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'done')),
    response_status       smallint,
    response_content_type text,
    response_body         bytea,
    created_at            timestamptz NOT NULL DEFAULT now(),
    expires_at            timestamptz NOT NULL,
    PRIMARY KEY (principal_id, key),
    CHECK (status = 'pending' OR (response_status IS NOT NULL AND response_body IS NOT NULL))
);

CREATE INDEX idx_idempotency_keys_expires ON idempotency_keys (expires_at);
