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

-- An outgoing layer that took more than the layers held keeps the part of
-- its estimate not yet corrected in remaining_value (negative), so the
-- receipt that covers the rest corrects exactly that (issue #9: two
-- receipts of half the quantity left 0.01 at quantity 0). Layers written
-- before have 0 there: their estimate still open at their unit cost.
UPDATE stock_valuation_layers
SET remaining_value = round(unit_cost * remaining_qty, 2)
WHERE kind = 'out' AND remaining_qty < 0 AND remaining_value = 0;
