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

-- External ids per source (docs/migration.md, "Re-running"): a name
-- within the source system (an Odoo database `host/database`, or a label
-- given with a file), so that two sources never update each other's
-- records; and the record's database id in Odoo, so that a record first
-- known without an XML id is still found when it has one.
ALTER TABLE import_jobs
    ADD COLUMN source_name varchar(255) NOT NULL DEFAULT '';

ALTER TABLE external_ids
    ADD COLUMN source_name varchar(255) NOT NULL DEFAULT '',
    ADD COLUMN odoo_id     bigint CHECK (odoo_id > 0);

ALTER TABLE external_ids
    DROP CONSTRAINT external_ids_source_system_source_model_source_id_key;
ALTER TABLE external_ids
    ADD CONSTRAINT external_ids_source_key
        UNIQUE (source_system, source_name, source_model, source_id);

CREATE UNIQUE INDEX external_ids_odoo_id
    ON external_ids (source_system, source_name, source_model, odoo_id)
    WHERE odoo_id IS NOT NULL;
