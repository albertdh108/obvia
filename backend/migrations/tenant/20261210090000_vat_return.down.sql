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

DROP INDEX IF EXISTS idx_accounting_entry_lines_customer;
DROP TRIGGER IF EXISTS accounting_line_vat_grids_guard ON accounting_line_vat_grids;
DROP FUNCTION IF EXISTS accounting_line_vat_grids_guard();
DROP TRIGGER IF EXISTS accounting_entries_vat_lock ON accounting_entries;
DROP FUNCTION IF EXISTS accounting_entries_vat_lock();
DROP TRIGGER IF EXISTS vat_returns_guard ON vat_returns;
DROP FUNCTION IF EXISTS vat_returns_guard();
ALTER TABLE taxes DROP COLUMN IF EXISTS supply_kind;
ALTER TABLE invoicing_settings
    DROP COLUMN IF EXISTS vat_period,
    DROP COLUMN IF EXISTS vat_settlement_payable_account_id,
    DROP COLUMN IF EXISTS vat_settlement_recoverable_account_id,
    DROP COLUMN IF EXISTS vat_locked_until;
DROP TABLE IF EXISTS vat_returns;
DROP TABLE IF EXISTS accounting_line_vat_grids;
-- Accounts 4112 and 4512 stay: they may be used by entries.
