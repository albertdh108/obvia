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

DROP VIEW purchase_invoice_open_amounts;
DROP VIEW invoice_open_amounts;
DROP TABLE bank_counterparty_accounts;
DROP TABLE bank_allocations;
DROP TABLE bank_statement_lines;
DROP TABLE bank_statements;
DROP FUNCTION bank_allocations_guard();
DROP FUNCTION bank_statement_lines_guard();
DROP FUNCTION bank_statements_guard();

ALTER TABLE invoicing_settings DROP COLUMN suspense_account_id;
ALTER TABLE accounting_journals
    DROP CONSTRAINT accounting_journals_iban_financial,
    DROP COLUMN iban;
