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

-- Posted asset entries keep their kind (posted entries do not change).
ALTER TABLE accounting_entries DROP CONSTRAINT accounting_entries_kind_check;
ALTER TABLE accounting_entries ADD CONSTRAINT accounting_entries_kind_check
    CHECK (kind IN ('allocation', 'opening', 'opening_balance', 'stock_closing', 'stock_valuation')) NOT VALID;
DROP TABLE IF EXISTS asset_purchase_dismissals;
DROP TABLE IF EXISTS asset_modifications;
DROP TABLE IF EXISTS asset_depreciation_lines;
DROP FUNCTION IF EXISTS asset_depreciation_lines_guard();
DROP TABLE IF EXISTS assets;
DROP TABLE IF EXISTS asset_models;
DROP TABLE IF EXISTS asset_settings;
