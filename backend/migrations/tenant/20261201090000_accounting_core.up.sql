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

-- Double-entry bookkeeping: chart of accounts, fiscal years, journals,
-- journal entries and their lines. See docs/accounting.md.
-- Posted entries can never change: the triggers below enforce it.

CREATE TABLE accounting_accounts
(
    id             uuid PRIMARY KEY      DEFAULT uuidv7(),
    code           varchar(20)  NOT NULL UNIQUE CHECK (code ~ '^[0-9]+$'),
    name           varchar(255) NOT NULL,
    allows_posting boolean      NOT NULL DEFAULT true,
    is_active      boolean      NOT NULL DEFAULT true,
    created_by_id  uuid         NOT NULL REFERENCES users (id),
    created_at     timestamptz  NOT NULL DEFAULT now(),
    updated_at     timestamptz  NOT NULL DEFAULT now()
);

CREATE TABLE accounting_fiscal_years
(
    id            uuid PRIMARY KEY     DEFAULT uuidv7(),
    name          varchar(50) NOT NULL UNIQUE,
    start_date    date        NOT NULL,
    end_date      date        NOT NULL,
    status        varchar(20) NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed')),
    closed_at     timestamptz,
    closed_by_id  uuid REFERENCES users (id),
    created_by_id uuid        NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (end_date > start_date),
    -- A fiscal year lasts at most 24 months (a first year may exceed 12).
    CHECK (end_date < (start_date + interval '24 months')::date),
    CHECK ((status = 'closed') = (closed_at IS NOT NULL AND closed_by_id IS NOT NULL)),
    -- Fiscal years never overlap.
    EXCLUDE USING gist (daterange(start_date, end_date, '[]') WITH &&)
);

CREATE TABLE accounting_journals
(
    id            uuid PRIMARY KEY      DEFAULT uuidv7(),
    code          varchar(10)  NOT NULL UNIQUE,
    name          varchar(255) NOT NULL,
    journal_type  varchar(20)  NOT NULL
        CHECK (journal_type IN ('sale', 'purchase', 'financial', 'miscellaneous')),
    -- Financial journals have their bank or cash account.
    account_id    uuid REFERENCES accounting_accounts (id),
    is_active     boolean      NOT NULL DEFAULT true,
    created_by_id uuid         NOT NULL REFERENCES users (id),
    created_at    timestamptz  NOT NULL DEFAULT now(),
    updated_at    timestamptz  NOT NULL DEFAULT now(),
    CHECK ((journal_type = 'financial') = (account_id IS NOT NULL))
);

CREATE TABLE accounting_entries
(
    id             uuid PRIMARY KEY      DEFAULT uuidv7(),
    journal_id     uuid         NOT NULL REFERENCES accounting_journals (id),
    fiscal_year_id uuid         NOT NULL REFERENCES accounting_fiscal_years (id),
    -- Given at posting: per journal and fiscal year, from 1, without gaps.
    number         integer,
    entry_date     date         NOT NULL,
    description    varchar(255) NOT NULL DEFAULT '',
    status         varchar(20)  NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted')),
    reversal_of_id uuid UNIQUE REFERENCES accounting_entries (id),
    posted_at      timestamptz,
    posted_by_id   uuid REFERENCES users (id),
    created_by_id  uuid         NOT NULL REFERENCES users (id),
    created_at     timestamptz  NOT NULL DEFAULT now(),
    updated_at     timestamptz  NOT NULL DEFAULT now(),
    UNIQUE (journal_id, fiscal_year_id, number),
    CHECK ((status = 'posted') =
           (number IS NOT NULL AND posted_at IS NOT NULL AND posted_by_id IS NOT NULL))
);

CREATE INDEX idx_accounting_entries_fiscal_year ON accounting_entries (fiscal_year_id, entry_date);

CREATE TABLE accounting_entry_lines
(
    id          uuid PRIMARY KEY        DEFAULT uuidv7(),
    entry_id    uuid           NOT NULL REFERENCES accounting_entries (id) ON DELETE CASCADE,
    line_no     integer        NOT NULL,
    account_id  uuid           NOT NULL REFERENCES accounting_accounts (id),
    description varchar(255)   NOT NULL DEFAULT '',
    debit       numeric(15, 2) NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit      numeric(15, 2) NOT NULL DEFAULT 0 CHECK (credit >= 0),
    customer_id uuid REFERENCES customers (id),
    UNIQUE (entry_id, line_no),
    CHECK (NOT (debit > 0 AND credit > 0)),
    CHECK (debit > 0 OR credit > 0)
);

CREATE INDEX idx_accounting_entry_lines_account ON accounting_entry_lines (account_id);

CREATE TRIGGER update_updated_at_on_accounting_accounts_table
    BEFORE UPDATE ON accounting_accounts
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();
CREATE TRIGGER update_updated_at_on_accounting_fiscal_years_table
    BEFORE UPDATE ON accounting_fiscal_years
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();
CREATE TRIGGER update_updated_at_on_accounting_journals_table
    BEFORE UPDATE ON accounting_journals
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();
CREATE TRIGGER update_updated_at_on_accounting_entries_table
    BEFORE UPDATE ON accounting_entries
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

-- Entries are created as drafts; posting is the only change from draft to
-- posted and is checked here; a posted entry can no longer change.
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

CREATE TRIGGER accounting_entries_guard
    BEFORE INSERT OR UPDATE OR DELETE ON accounting_entries
    FOR EACH ROW EXECUTE FUNCTION accounting_entries_guard();

-- Lines of a posted entry can no longer be added, changed or removed.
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

CREATE TRIGGER accounting_entry_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON accounting_entry_lines
    FOR EACH ROW EXECUTE FUNCTION accounting_entry_lines_guard();

-- A closed fiscal year never changes; its dates are fixed once it has
-- entries; it can only be closed without drafts.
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

CREATE TRIGGER accounting_fiscal_years_guard
    BEFORE UPDATE OR DELETE ON accounting_fiscal_years
    FOR EACH ROW EXECUTE FUNCTION accounting_fiscal_years_guard();
