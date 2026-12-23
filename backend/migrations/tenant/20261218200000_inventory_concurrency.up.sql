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

-- Stock quantities under concurrent writes (issue #8). The triggers lock the
-- inventory row first and only then sum the movements or reservations, in
-- a separate statement: that statement sees what was committed while
-- waiting for the lock. Before, the sum was taken in the statement that
-- waited, so two writes at the same time could leave quantity_on_hand or
-- quantity_reserved wrong (two out movements both accepted, a reservation
-- added while another was deleted not counted).

CREATE OR REPLACE FUNCTION update_inventory_quantities()
    RETURNS TRIGGER AS
$$
DECLARE
    calculated_quantity numeric(15, 2);
    target_inventory_id uuid;
BEGIN
    target_inventory_id := COALESCE(NEW.inventory_id, OLD.inventory_id);

    PERFORM 1 FROM inventory WHERE id = target_inventory_id FOR UPDATE;

    SELECT COALESCE(SUM(quantity), 0)
    INTO calculated_quantity
    FROM inventory_movements
    WHERE inventory_id = target_inventory_id;

    IF calculated_quantity < 0 THEN
        RAISE EXCEPTION 'Inventory quantity cannot be negative. Calculated quantity: %', calculated_quantity;
    END IF;

    UPDATE inventory
    SET quantity_on_hand = calculated_quantity,
        updated_at       = now()
    WHERE id = target_inventory_id;

    IF calculated_quantity <= (SELECT minimum_stock FROM inventory WHERE id = target_inventory_id) THEN
        RAISE NOTICE 'Inventory % is at or below minimum stock level', target_inventory_id;
    END IF;

    RETURN COALESCE(NEW, OLD);
END;
$$ LANGUAGE plpgsql;

CREATE OR REPLACE FUNCTION update_reserved_quantities()
    RETURNS TRIGGER AS
$$
DECLARE
    target_inventory_id uuid;
    reserved            numeric(15, 2);
BEGIN
    target_inventory_id := COALESCE(NEW.inventory_id, OLD.inventory_id);

    PERFORM 1 FROM inventory WHERE id = target_inventory_id FOR UPDATE;

    SELECT COALESCE(SUM(quantity), 0)
    INTO reserved
    FROM inventory_reservations
    WHERE inventory_id = target_inventory_id
      AND status = 'active';

    UPDATE inventory
    SET quantity_reserved = reserved,
        updated_at        = now()
    WHERE id = target_inventory_id;

    RETURN COALESCE(NEW, OLD);
END;
$$ LANGUAGE plpgsql;

-- One active reservation per inventory and reference. The old constraint
-- also counted cancelled, fulfilled and expired ones, so a second
-- cancelled reservation of the same worksheet failed at commit.
ALTER TABLE inventory_reservations
    DROP CONSTRAINT inventory_reservations_inventory_id_reference_type_referenc_key;
CREATE UNIQUE INDEX inventory_reservations_one_active
    ON inventory_reservations (inventory_id, reference_type, reference_id)
    WHERE status = 'active';
