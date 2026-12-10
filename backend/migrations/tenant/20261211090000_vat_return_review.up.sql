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


-- VAT return, review fixes (docs/vat-return.md, As built).

-- 1. The lock date is read with a share lock on the settings row, so that
--    a posting and the closing of a return (which updates that row) wait
--    for each other.
CREATE OR REPLACE FUNCTION accounting_entries_vat_lock() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    locked_until date;
BEGIN
    IF NEW.status = 'posted' AND OLD.status IS DISTINCT FROM 'posted' THEN
        SELECT vat_locked_until INTO locked_until FROM invoicing_settings ORDER BY id LIMIT 1 FOR SHARE;
        IF locked_until IS NOT NULL AND NEW.entry_date <= locked_until THEN
            RAISE EXCEPTION 'the VAT period of % is closed (locked until %)', NEW.entry_date, locked_until
                USING ERRCODE = 'OBV01';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

-- Grid amounts are written once. They change after posting only when the
-- server recomputes them (setting obvia.vat_grids_recompute, used by the
-- back-fill), and never in a closed VAT period.
CREATE OR REPLACE FUNCTION accounting_line_vat_grids_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    entry_status varchar(20);
    entry_date   date;
    locked_until date;
BEGIN
    SELECT e.status, e.entry_date INTO entry_status, entry_date
    FROM accounting_entry_lines l JOIN accounting_entries e ON e.id = l.entry_id
    WHERE l.id = CASE WHEN TG_OP = 'INSERT' THEN NEW.line_id ELSE OLD.line_id END;
    SELECT vat_locked_until INTO locked_until FROM invoicing_settings ORDER BY id LIMIT 1 FOR SHARE;
    IF locked_until IS NOT NULL AND entry_date <= locked_until THEN
        RAISE EXCEPTION 'the VAT period of % is closed (locked until %)', entry_date, locked_until
            USING ERRCODE = 'OBV01';
    END IF;
    IF TG_OP <> 'INSERT' AND entry_status = 'posted'
       AND coalesce(current_setting('obvia.vat_grids_recompute', true), '') <> 'on' THEN
        RAISE EXCEPTION 'VAT grids of a posted entry cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

-- 4. Sales and purchase entries whose grids have been computed (possibly
--    none, e.g. for a sale outside the scope of VAT). A posted entry never
--    changes, so the mark is a table of its own.
CREATE TABLE accounting_entry_vat_done (
    entry_id uuid PRIMARY KEY REFERENCES accounting_entries (id) ON DELETE CASCADE,
    done_at  timestamptz NOT NULL DEFAULT now()
);

-- Entries in closed periods keep their frozen grids; every other entry is
-- recomputed once by the back-fill at the next start (2: credit notes
-- received no longer lower 81-83 and 86-88).
INSERT INTO accounting_entry_vat_done (entry_id)
SELECT e.id FROM accounting_entries e
WHERE e.status = 'posted'
  AND e.entry_date <= (SELECT vat_locked_until FROM invoicing_settings ORDER BY id LIMIT 1);

-- 8. Exempt sales outside art. 44 (art. 39-42, 44bis): grid 47.
ALTER TABLE taxes DROP CONSTRAINT IF EXISTS taxes_supply_kind_check;
ALTER TABLE taxes ADD CONSTRAINT taxes_supply_kind_check
    CHECK (supply_kind IN ('goods', 'services', 'triangular', 'exempt_other'));
