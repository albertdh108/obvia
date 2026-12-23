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

-- The payment reference of a final invoice comes from the country pack
-- (docs/country-pack.md, decision 12): Belgium has the structured
-- reference, Hungary and a country without a pack none (issue #7). A draft
-- still has none; a final invoice may now have none.
DO $$
DECLARE
    name text;
BEGIN
    SELECT conname INTO name FROM pg_constraint
    WHERE conrelid = 'invoices'::regclass AND contype = 'c'
      AND pg_get_constraintdef(oid) LIKE '%status)::text = ''final''::text) = (structured_reference IS NOT NULL)%';
    IF name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE invoices DROP CONSTRAINT %I', name);
    END IF;
END $$;
ALTER TABLE invoices ADD CONSTRAINT invoices_structured_reference_check
    CHECK (status = 'final' OR structured_reference IS NULL);
