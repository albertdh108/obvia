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

-- Back to the rules of 20261201090000_accounting_core.

DROP TRIGGER accounting_journals_guard ON accounting_journals;
DROP FUNCTION accounting_journals_guard();

ALTER TABLE accounting_entries DROP CONSTRAINT accounting_entries_posting_fields_check;
ALTER TABLE accounting_entries ADD CONSTRAINT accounting_entries_check CHECK (
    (status = 'posted') = (number IS NOT NULL AND posted_at IS NOT NULL AND posted_by_id IS NOT NULL)
);

CREATE OR REPLACE FUNCTION accounting_entries_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    line_count   integer;
    total_debit  numeric;
    total_credit numeric;
    year         accounting_fiscal_years%ROWTYPE;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'accounting entries are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;

    IF OLD.status = 'posted' THEN
        RAISE EXCEPTION 'posted accounting entry % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;

    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;

    IF NEW.status = 'posted' THEN
        SELECT count(*), coalesce(sum(debit), 0), coalesce(sum(credit), 0)
        INTO line_count, total_debit, total_credit
        FROM accounting_entry_lines
        WHERE entry_id = NEW.id;
        IF line_count < 2 THEN
            RAISE EXCEPTION 'accounting entry % needs at least two lines', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
        IF total_debit <> total_credit THEN
            RAISE EXCEPTION 'accounting entry % is not balanced', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
        SELECT * INTO year FROM accounting_fiscal_years WHERE id = NEW.fiscal_year_id;
        IF year.status <> 'open' OR NEW.entry_date < year.start_date OR NEW.entry_date > year.end_date THEN
            RAISE EXCEPTION 'accounting entry % is not dated in an open fiscal year', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION accounting_entry_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE')
        AND EXISTS (SELECT 1 FROM accounting_entries WHERE id = OLD.entry_id AND status = 'posted') THEN
        RAISE EXCEPTION 'lines of posted accounting entry % cannot change', OLD.entry_id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE')
        AND EXISTS (SELECT 1 FROM accounting_entries WHERE id = NEW.entry_id AND status = 'posted') THEN
        RAISE EXCEPTION 'lines of posted accounting entry % cannot change', NEW.entry_id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION accounting_fiscal_years_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF OLD.status = 'closed' THEN
        RAISE EXCEPTION 'closed fiscal year % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF (NEW.start_date <> OLD.start_date OR NEW.end_date <> OLD.end_date)
        AND EXISTS (SELECT 1 FROM accounting_entries WHERE fiscal_year_id = OLD.id) THEN
        RAISE EXCEPTION 'dates of fiscal year % cannot change: it has entries', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.status = 'closed'
        AND EXISTS (SELECT 1 FROM accounting_entries WHERE fiscal_year_id = OLD.id AND status = 'draft') THEN
        RAISE EXCEPTION 'fiscal year % still has draft entries', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
