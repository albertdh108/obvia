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

-- The country pack whose grids a return follows (issue #7): a return is
-- shown and checked with the pack it was made with, never with another
-- country's rules. Every return made so far used the Belgian grids (before
-- the packs Obvia had only those; since, only the Belgian pack has a VAT
-- return), so the existing ones are marked as Belgian here. New returns
-- get the country of the company's pack on creation.
-- No UPDATE: closed returns cannot be changed (trigger vat_returns_guard)
-- and drafts would get a new updated_at. The default fills the existing
-- rows and is dropped at once, so a new row must name its country.
ALTER TABLE vat_returns ADD COLUMN country TEXT NOT NULL DEFAULT 'BE';
ALTER TABLE vat_returns ALTER COLUMN country DROP DEFAULT;
ALTER TABLE vat_returns ADD CONSTRAINT vat_returns_country_check
    CHECK (country ~ '^[A-Z]{2}$');
