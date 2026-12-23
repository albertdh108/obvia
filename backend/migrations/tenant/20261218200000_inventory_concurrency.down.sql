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

-- Fails when a reference has more than one reservation with the same
-- status other than active; resolve those first.
DROP INDEX inventory_reservations_one_active;
ALTER TABLE inventory_reservations
    ADD CONSTRAINT inventory_reservations_inventory_id_reference_type_referenc_key
        UNIQUE (inventory_id, reference_type, reference_id, status) DEFERRABLE INITIALLY DEFERRED;

CREATE OR REPLACE FUNCTION update_inventory_quantities()
    RETURNS TRIGGER AS
$$
DECLARE
    calculated_quantity numeric(15, 2);
    target_inventory_id uuid;
BEGIN
    target_inventory_id := COALESCE(NEW.inventory_id, OLD.inventory_id);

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
BEGIN
    UPDATE inventory
    SET quantity_reserved = (SELECT COALESCE(SUM(quantity), 0)
                             FROM inventory_reservations
                             WHERE inventory_id = COALESCE(NEW.inventory_id, OLD.inventory_id)
                               AND status = 'active'),
        updated_at        = now()
    WHERE id = COALESCE(NEW.inventory_id, OLD.inventory_id);

    RETURN COALESCE(NEW, OLD);
END;
$$ LANGUAGE plpgsql;
