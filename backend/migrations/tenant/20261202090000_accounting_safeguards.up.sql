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

-- Stricter accounting rules after review (see docs/accounting.md):
-- * a draft never carries a number, posting date or poster;
-- * every insert and update of an entry checks its fiscal year, locked
--   FOR SHARE, so closing a year or moving its dates waits for it;
-- * posting also checks that every account is active and allows posting,
--   with the accounts locked FOR SHARE;
-- * a reversal cannot be dated before the original entry;
-- * line changes lock their entry FOR SHARE, so they cannot race a posting;
-- * the name of a fiscal year and the code of a journal are fixed once they
--   have posted entries (both are part of the shown entry number).

ALTER TABLE accounting_entries DROP CONSTRAINT accounting_entries_check;
ALTER TABLE accounting_entries ADD CONSTRAINT accounting_entries_posting_fields_check CHECK (
    (status = 'posted') = (number IS NOT NULL)
    AND (status = 'posted') = (posted_at IS NOT NULL)
    AND (status = 'posted') = (posted_by_id IS NOT NULL)
);

CREATE OR REPLACE FUNCTION accounting_entries_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    line_count    integer;
    total_debit   numeric;
    total_credit  numeric;
    year          accounting_fiscal_years%ROWTYPE;
    original_date date;
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') AND OLD.status = 'posted' THEN
        RAISE EXCEPTION 'posted accounting entry % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'INSERT' AND NEW.status <> 'draft' THEN
        RAISE EXCEPTION 'accounting entries are created as drafts' USING ERRCODE = 'check_violation';
    END IF;

    SELECT * INTO year FROM accounting_fiscal_years WHERE id = NEW.fiscal_year_id FOR SHARE;
    IF year.status <> 'open' OR NEW.entry_date < year.start_date OR NEW.entry_date > year.end_date THEN
        RAISE EXCEPTION 'accounting entry % is not dated in an open fiscal year', NEW.id
            USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.reversal_of_id IS NOT NULL THEN
        SELECT entry_date INTO original_date FROM accounting_entries WHERE id = NEW.reversal_of_id;
        IF NEW.entry_date < original_date THEN
            RAISE EXCEPTION 'reversal % is dated before the entry it reverses', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;

    IF TG_OP = 'UPDATE' AND NEW.status = 'posted' THEN
        PERFORM 1
        FROM accounting_accounts
        WHERE id IN (SELECT account_id FROM accounting_entry_lines WHERE entry_id = NEW.id)
        FOR SHARE;
        IF EXISTS (SELECT 1
                   FROM accounting_entry_lines l
                   JOIN accounting_accounts a ON a.id = l.account_id
                   WHERE l.entry_id = NEW.id AND NOT (a.is_active AND a.allows_posting)) THEN
            RAISE EXCEPTION 'accounting entry % uses an inactive account or one that does not allow posting', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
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
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION accounting_entry_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    entry_status varchar;
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        SELECT status INTO entry_status FROM accounting_entries WHERE id = OLD.entry_id FOR SHARE;
        IF entry_status = 'posted' THEN
            RAISE EXCEPTION 'lines of posted accounting entry % cannot change', OLD.entry_id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        SELECT status INTO entry_status FROM accounting_entries WHERE id = NEW.entry_id FOR SHARE;
        IF entry_status = 'posted' THEN
            RAISE EXCEPTION 'lines of posted accounting entry % cannot change', NEW.entry_id
                USING ERRCODE = 'check_violation';
        END IF;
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
    IF NEW.name <> OLD.name
        AND EXISTS (SELECT 1 FROM accounting_entries WHERE fiscal_year_id = OLD.id AND status = 'posted') THEN
        RAISE EXCEPTION 'name of fiscal year % cannot change: it has posted entries', OLD.id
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

CREATE OR REPLACE FUNCTION accounting_journals_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF NEW.code <> OLD.code
        AND EXISTS (SELECT 1 FROM accounting_entries WHERE journal_id = OLD.id AND status = 'posted') THEN
        RAISE EXCEPTION 'code of journal % cannot change: it has posted entries', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER accounting_journals_guard
    BEFORE UPDATE ON accounting_journals
    FOR EACH ROW EXECUTE FUNCTION accounting_journals_guard();
