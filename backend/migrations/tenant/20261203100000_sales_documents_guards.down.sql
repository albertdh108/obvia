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

-- Back to the function of 20261203090000_sales_documents.

CREATE OR REPLACE FUNCTION invoices_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'invoices are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'final' THEN
        RAISE EXCEPTION 'final invoice % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.status = 'final' THEN
        PERFORM 1 FROM invoice_lines WHERE invoice_id = NEW.id;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'invoice % has no lines', NEW.id USING ERRCODE = 'check_violation';
        END IF;
        IF NEW.kind = 'credit_note' THEN
            PERFORM 1 FROM invoices WHERE id = NEW.credited_invoice_id AND status = 'final' FOR SHARE;
            IF NOT FOUND THEN
                RAISE EXCEPTION 'credit note % credits an invoice that is not final', NEW.id
                    USING ERRCODE = 'check_violation';
            END IF;
        END IF;
        PERFORM 1 FROM accounting_entries WHERE id = NEW.journal_entry_id AND status = 'posted';
        IF NOT FOUND THEN
            RAISE EXCEPTION 'invoice % needs a posted journal entry', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
