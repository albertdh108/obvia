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

-- The full data exports of the company (docs/data-export.md): a ZIP file
-- in [integrations] export_dir, made in the background, downloadable by
-- whoever asked for it until expires_at; then the file is deleted.
CREATE TABLE data_exports
(
    id              uuid PRIMARY KEY DEFAULT uuidv7(),
    requested_by_id uuid        NOT NULL REFERENCES users (id),
    status          varchar(16) NOT NULL DEFAULT 'running'
        CHECK (status IN ('running', 'done', 'failed', 'expired')),
    file_name       text,
    size_bytes      bigint,
    sha256          char(64),
    error           text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    finished_at     timestamptz,
    expires_at      timestamptz,
    downloads       integer     NOT NULL DEFAULT 0,
    CHECK (status <> 'done' OR (file_name IS NOT NULL AND sha256 IS NOT NULL AND expires_at IS NOT NULL))
);

CREATE INDEX idx_data_exports_created ON data_exports (created_at DESC);
