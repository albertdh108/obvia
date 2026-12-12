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

-- Grid codes of other country packs (docs/vat-return.md, "Credit notes and
-- signs"): a number of one or two digits and up to two letters, e.g. the
-- Dutch rubriek 1a. The Belgian codes (03, 46L, 48S) still fit.
-- Added NOT VALID, then validated: the existing rows are checked in a
-- separate step. (sqlx runs the migration in one transaction, so the lock
-- of the first ALTER is held until the end; the table is small.)
ALTER TABLE accounting_line_vat_grids
    DROP CONSTRAINT accounting_line_vat_grids_grid_check,
    ADD CONSTRAINT accounting_line_vat_grids_grid_check
        CHECK (grid ~ '^[0-9]{1,2}[A-Za-z]{0,2}$') NOT VALID;
ALTER TABLE accounting_line_vat_grids
    VALIDATE CONSTRAINT accounting_line_vat_grids_grid_check;
