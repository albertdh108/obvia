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


-- Two stock movements (or reservations) of one inventory row at the same
-- time deadlocked (integrity point 3): the foreign key of the INSERT takes
-- a key-share lock on the inventory row, and the AFTER trigger then asks
-- for FOR UPDATE on that row; two writers each holding the key-share lock
-- wait for each other and PostgreSQL aborts one ("deadlock detected").
-- A BEFORE trigger now takes the row lock first, before the foreign key
-- check, so the second writer waits instead. Two rows (an UPDATE that
-- moves to another inventory) are locked in id order.
CREATE OR REPLACE FUNCTION inventory_lock_first() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM 1 FROM inventory
    WHERE id IN (CASE WHEN TG_OP = 'INSERT' THEN NULL ELSE OLD.inventory_id END,
                 CASE WHEN TG_OP = 'DELETE' THEN NULL ELSE NEW.inventory_id END)
    ORDER BY id
    FOR UPDATE;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;

CREATE TRIGGER inventory_movements_lock_first
    BEFORE INSERT OR UPDATE OR DELETE ON inventory_movements
    FOR EACH ROW EXECUTE FUNCTION inventory_lock_first();
CREATE TRIGGER inventory_reservations_lock_first
    BEFORE INSERT OR UPDATE OR DELETE ON inventory_reservations
    FOR EACH ROW EXECUTE FUNCTION inventory_lock_first();
