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

DROP TABLE IF EXISTS stock_valuation_closings;
DROP TABLE IF EXISTS stock_valuation_failures;
-- Posted closing entries keep their kind (posted entries do not change).
ALTER TABLE accounting_entries DROP CONSTRAINT accounting_entries_kind_check;
ALTER TABLE accounting_entries ADD CONSTRAINT accounting_entries_kind_check
    CHECK (kind IN ('allocation', 'opening', 'opening_balance')) NOT VALID;
DROP TABLE IF EXISTS landed_cost_adjustments;
DROP TABLE IF EXISTS landed_cost_receipts;
DROP TABLE IF EXISTS landed_cost_lines;
ALTER TABLE IF EXISTS stock_valuation_layers DROP CONSTRAINT IF EXISTS stock_valuation_layers_landed_cost_fkey;
DROP TABLE IF EXISTS landed_costs;
DROP TRIGGER IF EXISTS inventory_movements_valued_guard ON inventory_movements;
DROP FUNCTION IF EXISTS inventory_movements_valued_guard();
DROP TABLE IF EXISTS stock_valuation_movements;
DROP TABLE IF EXISTS stock_valuation_layers;
DROP FUNCTION IF EXISTS stock_valuation_layers_guard();
DROP TABLE IF EXISTS stock_valuation_products;
DROP TABLE IF EXISTS stock_valuation_categories;
DROP TABLE IF EXISTS stock_valuation_settings;
