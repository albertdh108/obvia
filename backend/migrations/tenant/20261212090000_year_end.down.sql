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

-- Only on a database without year-end entries, open items or opening
-- journal entries (posted entries never change).

DROP VIEW IF EXISTS opening_item_open_amounts;

CREATE OR REPLACE FUNCTION bank_allocations_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    rec bank_allocations := CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
    line_amount numeric;
    posted boolean;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'bank allocations cannot be changed' USING ERRCODE = 'check_violation';
    END IF;
    SELECT l.amount, s.status = 'posted' INTO line_amount, posted
        FROM bank_statement_lines l JOIN bank_statements s ON s.id = l.statement_id
        WHERE l.id = rec.line_id;
    IF NOT FOUND THEN
        -- the line goes with its draft statement
        RETURN OLD;
    END IF;
    IF posted AND rec.journal_entry_id IS NULL THEN
        RAISE EXCEPTION 'allocations of a posted bank statement need their own entry'
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF sign(NEW.amount) <> sign(line_amount) THEN
        RAISE EXCEPTION 'an allocation has the sign of its line' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.invoice_id IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM invoices WHERE id = NEW.invoice_id AND status = 'final') THEN
        RAISE EXCEPTION 'only final invoices are matched' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.purchase_invoice_id IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM purchase_invoices
                        WHERE id = NEW.purchase_invoice_id AND status = 'final') THEN
        RAISE EXCEPTION 'only final purchase invoices are matched' USING ERRCODE = 'check_violation';
    END IF;
    IF abs((SELECT coalesce(sum(amount), 0) FROM bank_allocations WHERE line_id = NEW.line_id))
        + abs(NEW.amount) > abs(line_amount) THEN
        RAISE EXCEPTION 'allocations exceed their line' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

ALTER TABLE bank_allocations DROP CONSTRAINT IF EXISTS bank_allocations_opening_item_check;
ALTER TABLE bank_allocations DROP CONSTRAINT IF EXISTS bank_allocations_target_check;
ALTER TABLE bank_allocations ADD CONSTRAINT bank_allocations_target_check
    CHECK (target IN ('invoice', 'purchase_invoice', 'account'));
DROP INDEX IF EXISTS idx_bank_allocations_opening_item;
ALTER TABLE bank_allocations DROP COLUMN IF EXISTS opening_item_id;

DROP TABLE IF EXISTS opening_items;
DROP TABLE IF EXISTS opening_balance_lines;
DROP TABLE IF EXISTS opening_balances;
DROP FUNCTION IF EXISTS opening_items_guard();
DROP FUNCTION IF EXISTS opening_balance_lines_guard();
DROP FUNCTION IF EXISTS opening_balances_guard();

ALTER TABLE invoicing_settings
    DROP COLUMN IF EXISTS closing_journal_id,
    DROP COLUMN IF EXISTS opening_journal_id,
    DROP COLUMN IF EXISTS carried_forward_account_id,
    DROP COLUMN IF EXISTS legal_reserve_account_id,
    DROP COLUMN IF EXISTS other_reserves_account_id,
    DROP COLUMN IF EXISTS dividend_account_id,
    DROP COLUMN IF EXISTS directors_account_id,
    DROP COLUMN IF EXISTS employees_account_id,
    DROP COLUMN IF EXISTS other_beneficiaries_account_id;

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

ALTER TABLE accounting_entries DROP COLUMN IF EXISTS kind;

DELETE FROM accounting_journals j WHERE j.journal_type = 'opening'
    AND NOT EXISTS (SELECT 1 FROM accounting_entries e WHERE e.journal_id = j.id);
ALTER TABLE accounting_journals DROP CONSTRAINT IF EXISTS accounting_journals_journal_type_check;
ALTER TABLE accounting_journals ADD CONSTRAINT accounting_journals_journal_type_check
    CHECK (journal_type IN ('sale', 'purchase', 'financial', 'miscellaneous'));
