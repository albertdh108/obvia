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

-- Closed returns without a file get an empty one: the old rule wants one.
UPDATE vat_returns SET xml = '' WHERE status = 'closed' AND xml IS NULL;
ALTER TABLE vat_returns DROP CONSTRAINT vat_returns_xml_check;
ALTER TABLE vat_returns DROP CONSTRAINT vat_returns_closed_check;
ALTER TABLE vat_returns ADD CONSTRAINT vat_returns_check1
    CHECK ((status = 'closed') = (closed_at IS NOT NULL AND closed_by_id IS NOT NULL
                                  AND xml IS NOT NULL));
