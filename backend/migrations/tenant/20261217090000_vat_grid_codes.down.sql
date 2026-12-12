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

-- Back to the Belgian codes only. NOT VALID: rows of another pack stay, new
-- rows must be Belgian.
ALTER TABLE accounting_line_vat_grids
    DROP CONSTRAINT accounting_line_vat_grids_grid_check,
    ADD CONSTRAINT accounting_line_vat_grids_grid_check
        CHECK (grid ~ '^[0-9]{2}[A-Z]?$') NOT VALID;
