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

-- Restores the allocation guard of 20261212090000_year_end (every
-- allocation has the sign of its line) after removing the payments.
DELETE FROM bank_allocations WHERE supplier_payment_id IS NOT NULL;
ALTER TABLE bank_allocations DROP COLUMN IF EXISTS supplier_payment_id;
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
    IF NEW.opening_item_id IS NOT NULL
        AND sign(NEW.amount) <> (SELECT CASE WHEN incoming THEN 1 ELSE -1 END
                                 FROM opening_items WHERE id = NEW.opening_item_id) THEN
        RAISE EXCEPTION 'an open item is paid in its own direction' USING ERRCODE = 'check_violation';
    END IF;
    IF abs((SELECT coalesce(sum(amount), 0) FROM bank_allocations WHERE line_id = NEW.line_id))
        + abs(NEW.amount) > abs(line_amount) THEN
        RAISE EXCEPTION 'allocations exceed their line' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS customers_iban_trust ON customers;
DROP FUNCTION IF EXISTS customers_iban_trust();
DROP TABLE IF EXISTS payment_events;
DROP FUNCTION IF EXISTS payment_events_append_only();
DROP TABLE IF EXISTS supplier_payment_items;
DROP FUNCTION IF EXISTS supplier_payment_items_guard();
DROP TABLE IF EXISTS supplier_payments;
DROP FUNCTION IF EXISTS supplier_payments_guard();
DROP TABLE IF EXISTS batch_payments;
DROP FUNCTION IF EXISTS batch_payments_guard();
DROP FUNCTION IF EXISTS batch_payments_conflict(uuid, uuid);
DROP INDEX IF EXISTS idx_bank_statement_lines_end_to_end;
ALTER TABLE bank_statement_lines DROP COLUMN IF EXISTS end_to_end_id;
DROP TABLE IF EXISTS payment_settings;
ALTER TABLE purchase_invoices DROP COLUMN IF EXISTS payment_reference;
ALTER TABLE customers
    DROP CONSTRAINT IF EXISTS customers_iban_trusted_needs_iban,
    DROP CONSTRAINT IF EXISTS customers_iban_trusted_check,
    DROP COLUMN IF EXISTS iban_changed_by_id,
    DROP COLUMN IF EXISTS trusted_iban,
    DROP COLUMN IF EXISTS iban_trusted_by_id,
    DROP COLUMN IF EXISTS iban_trusted_at,
    DROP COLUMN IF EXISTS payment_method;
