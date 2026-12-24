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

-- A closed VAT return may have no stored Intervat XML (ADR 0017): closed
-- by a server built without the feature be-intervat, or for a company
-- where the module be_intervat is not active. The frozen grids and the
-- settlement entry stay the record of the period; closing still needs who
-- and when.
ALTER TABLE vat_returns DROP CONSTRAINT vat_returns_check1;
ALTER TABLE vat_returns ADD CONSTRAINT vat_returns_closed_check
    CHECK ((status = 'closed') = (closed_at IS NOT NULL AND closed_by_id IS NOT NULL));
