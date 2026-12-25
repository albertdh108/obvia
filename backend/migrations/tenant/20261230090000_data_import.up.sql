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

-- The data import (docs/migration.md, decision 33 proposed): a new company
-- moves into Obvia from spreadsheets (CSV, XLSX), e-invoices (UBL) and
-- Odoo. Odoo's base_import and ir.model.data are the functional reference.

-- The connections to an Odoo database (its external API). The API key is
-- sealed with the server's [secrets] key, bound to the row, like webhook
-- secrets; it is never shown again.
CREATE TABLE import_odoo_connections
(
    id              uuid PRIMARY KEY      DEFAULT uuidv7(),
    name            varchar(100) NOT NULL CHECK (btrim(name) <> ''),
    url             varchar(500) NOT NULL,
    database        varchar(100) NOT NULL,
    login           varchar(200) NOT NULL,
    api_key_secret  text         NOT NULL,
    -- What the last check found: the Odoo version, or the error.
    last_checked_at timestamptz,
    last_check      text,
    created_by_id   uuid         NOT NULL REFERENCES users (id),
    created_at      timestamptz  NOT NULL DEFAULT now(),
    updated_at      timestamptz  NOT NULL DEFAULT now(),
    deleted_at      timestamptz
);

CREATE UNIQUE INDEX idx_import_odoo_connections_name
    ON import_odoo_connections (lower(name)) WHERE deleted_at IS NULL;

-- One import: a file (uploaded, or fetched from Odoo) for one target,
-- mapped, tested (dry run) and executed in the background.
CREATE TABLE import_jobs
(
    id                 uuid PRIMARY KEY     DEFAULT uuidv7(),
    target             varchar(32) NOT NULL,
    -- file: an uploaded CSV, XLSX or UBL file; odoo: fetched from Odoo.
    source             varchar(8)  NOT NULL CHECK (source IN ('file', 'odoo')),
    -- The namespace of the external ids (Odoo's module of ir.model.data):
    -- 'import' for files, 'odoo' for Odoo (also an Odoo CSV export).
    source_system      varchar(32) NOT NULL DEFAULT 'import'
        CHECK (source_system ~ '^[a-z][a-z0-9_]*$'),
    status             varchar(16) NOT NULL DEFAULT 'uploaded'
        CHECK (status IN ('fetching', 'uploaded', 'testing', 'tested', 'invalid',
                          'running', 'done', 'failed')),
    file_name          text        NOT NULL,
    file_format        varchar(8)  NOT NULL CHECK (file_format IN ('csv', 'xlsx', 'xml', 'zip')),
    file_size          bigint      NOT NULL DEFAULT 0,
    file_sha256        char(64),
    -- Reading options: separator, decimal separator, date order, header.
    options            jsonb       NOT NULL DEFAULT '{}',
    columns            jsonb       NOT NULL DEFAULT '[]',
    -- The first rows, for the mapping screen.
    preview            jsonb       NOT NULL DEFAULT '[]',
    row_count          integer,
    -- Target field -> column of the file.
    mapping            jsonb       NOT NULL DEFAULT '{}',
    odoo_connection_id uuid REFERENCES import_odoo_connections (id),
    odoo_model         varchar(64),
    -- The outcome of the last test or execution: created, updated,
    -- unchanged, errors, notes.
    summary            jsonb,
    error_count        integer     NOT NULL DEFAULT 0,
    -- What stopped the job as a whole (not a row).
    error              text,
    created_by_id      uuid        NOT NULL REFERENCES users (id),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    tested_at          timestamptz,
    executed_by_id     uuid REFERENCES users (id),
    started_at         timestamptz,
    finished_at        timestamptz,
    heartbeat_at       timestamptz,
    -- The file is deleted once the import is done (or after keep_days).
    file_deleted_at    timestamptz,
    CHECK ((source = 'odoo') = (odoo_model IS NOT NULL)),
    CHECK (status <> 'done' OR (executed_by_id IS NOT NULL AND finished_at IS NOT NULL))
);

CREATE INDEX idx_import_jobs_created ON import_jobs (created_at DESC);

-- At most one test or execution per company at a time.
CREATE UNIQUE INDEX idx_import_jobs_one_running
    ON import_jobs ((true)) WHERE status IN ('testing', 'running');

-- The row-level report of the last test or execution of a job.
CREATE TABLE import_job_errors
(
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    job_id     uuid    NOT NULL REFERENCES import_jobs (id) ON DELETE CASCADE,
    -- The line of the file (1 = the first data line after the header);
    -- 0 for the file as a whole.
    row_number integer NOT NULL CHECK (row_number >= 0),
    -- A warning does not stop the import (e.g. an address left out).
    level      varchar(8) NOT NULL DEFAULT 'error' CHECK (level IN ('error', 'warning')),
    field      varchar(64),
    message    text    NOT NULL,
    value      text
);

CREATE INDEX idx_import_job_errors_job ON import_job_errors (job_id, row_number);

-- Saved mappings (Odoo: base_import.mapping, there kept per column).
CREATE TABLE import_mapping_templates
(
    id            uuid PRIMARY KEY      DEFAULT uuidv7(),
    target        varchar(32)  NOT NULL,
    name          varchar(100) NOT NULL CHECK (btrim(name) <> ''),
    mapping       jsonb        NOT NULL,
    -- The reading options with it (separator, decimals, dates).
    options       jsonb        NOT NULL DEFAULT '{}',
    created_by_id uuid         NOT NULL REFERENCES users (id),
    created_at    timestamptz  NOT NULL DEFAULT now(),
    updated_at    timestamptz  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_import_mapping_templates_name
    ON import_mapping_templates (target, lower(name));

-- External ids (Odoo: ir.model.data): the record of another system that
-- became an Obvia record, so the same file imported again updates it
-- instead of making a second one.
CREATE TABLE external_ids
(
    id            uuid PRIMARY KEY      DEFAULT uuidv7(),
    source_system varchar(32)  NOT NULL CHECK (source_system ~ '^[a-z][a-z0-9_]*$'),
    source_model  varchar(64)  NOT NULL,
    source_id     varchar(255) NOT NULL CHECK (btrim(source_id) <> ''),
    record_table  varchar(64)  NOT NULL,
    record_id     uuid         NOT NULL,
    job_id        uuid REFERENCES import_jobs (id) ON DELETE SET NULL,
    created_at    timestamptz  NOT NULL DEFAULT now(),
    updated_at    timestamptz  NOT NULL DEFAULT now(),
    UNIQUE (source_system, source_model, source_id)
);

CREATE INDEX idx_external_ids_record ON external_ids (record_table, record_id);

-- The audit log records the steps of an import (started, tested,
-- executed, failed and rolled back, deleted) and the Odoo connections.
ALTER TABLE access_audit DROP CONSTRAINT access_audit_event_check;
ALTER TABLE access_audit ADD CONSTRAINT access_audit_event_check CHECK (event IN
    ('role_created', 'role_changed', 'role_deleted', 'role_granted',
     'role_revoked', 'scope_changed', 'member_invited', 'member_joined',
     'member_removed', 'member_blocked', 'member_unblocked',
     'invitation_resent', 'invitation_revoked', 'recovery_grant', 'denied',
     'sod_refused', 'integration_created', 'integration_changed',
     'api_key_created', 'api_key_revoked', 'webhook_created',
     'webhook_changed', 'webhook_deleted', 'data_export', 'data_import'));

-- The module of the data import (ADR 0017): active, as every module for
-- the companies that exist; nothing happens until a file is uploaded.
INSERT INTO company_modules (module, active) VALUES ('data_import', true)
ON CONFLICT (module) DO NOTHING;
