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

-- Back to one namespace per source system: the ids of named sources go
-- (they could clash with the unnamed ones).
DROP INDEX external_ids_odoo_id;
DELETE FROM external_ids WHERE source_name <> '';
ALTER TABLE external_ids DROP CONSTRAINT external_ids_source_key;
ALTER TABLE external_ids
    ADD CONSTRAINT external_ids_source_system_source_model_source_id_key
        UNIQUE (source_system, source_model, source_id);
ALTER TABLE external_ids
    DROP COLUMN odoo_id,
    DROP COLUMN source_name;

ALTER TABLE import_jobs DROP COLUMN source_name;
