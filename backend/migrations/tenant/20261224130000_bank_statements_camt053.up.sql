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

-- The bank's own id of a statement (camt.053 Stmt/Id, at most 35
-- characters); empty for CODA, whose statements are known by journal, year
-- and number. A statement is never read twice: by number, and by this id.
ALTER TABLE bank_statements
    ADD COLUMN bank_id varchar(35),
    ADD CONSTRAINT bank_statements_journal_id_bank_id_key UNIQUE (journal_id, bank_id);

-- A line's structured reference may also be an RF creditor reference
-- (ISO 11649, at most 25 characters), not only the 12 digits of a Belgian
-- one.
ALTER TABLE bank_statement_lines ALTER COLUMN structured_reference TYPE varchar(25);
