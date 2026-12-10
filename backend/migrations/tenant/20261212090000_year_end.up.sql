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


-- Year-end closing and opening balance (docs/year-end.md, 9a and 9b).

-- The opening journal: the opening entry of each year and the opening
-- balance from earlier software.
ALTER TABLE accounting_journals DROP CONSTRAINT IF EXISTS accounting_journals_journal_type_check;
ALTER TABLE accounting_journals ADD CONSTRAINT accounting_journals_journal_type_check
    CHECK (journal_type IN ('sale', 'purchase', 'financial', 'miscellaneous', 'opening'));

-- What made an entry, for the entries the year-end closing writes:
-- allocation of the result, opening entry of the next year, opening
-- balance from earlier software. Empty for every other entry.
ALTER TABLE accounting_entries
    ADD COLUMN kind varchar(20) CHECK (kind IN ('allocation', 'opening', 'opening_balance'));

-- The entries of the year-end closing carry no VAT: they may be dated in a
-- closed VAT period (the last day of the year, the first day of the next).
CREATE OR REPLACE FUNCTION accounting_entries_vat_lock() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    locked_until date;
BEGIN
    IF NEW.status = 'posted' AND OLD.status IS DISTINCT FROM 'posted' AND NEW.kind IS NULL THEN
        SELECT vat_locked_until INTO locked_until FROM invoicing_settings ORDER BY id LIMIT 1 FOR SHARE;
        IF locked_until IS NOT NULL AND NEW.entry_date <= locked_until THEN
            RAISE EXCEPTION 'the VAT period of % is closed (locked until %)', NEW.entry_date, locked_until
                USING ERRCODE = 'OBV01';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

ALTER TABLE invoicing_settings
    ADD COLUMN closing_journal_id uuid REFERENCES accounting_journals (id),
    ADD COLUMN opening_journal_id uuid REFERENCES accounting_journals (id),
    ADD COLUMN carried_forward_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN legal_reserve_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN other_reserves_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN dividend_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN directors_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN employees_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN other_beneficiaries_account_id uuid REFERENCES accounting_accounts (id);

-- The opening journal for companies that have the standard journals.
INSERT INTO accounting_journals (code, name, journal_type, created_by_id)
SELECT CASE WHEN s.language = 'fr' THEN 'OUV' ELSE 'OPE' END,
       CASE WHEN s.language = 'fr' THEN 'Ouverture' ELSE 'Opening' END,
       'opening', j.created_by_id
FROM (SELECT created_by_id FROM accounting_journals
      WHERE journal_type = 'miscellaneous' ORDER BY created_at, id LIMIT 1) j
CROSS JOIN (SELECT coalesce((SELECT language FROM invoicing_settings ORDER BY id LIMIT 1), 'nl')
                AS language) s
WHERE NOT EXISTS (SELECT 1 FROM accounting_journals WHERE journal_type = 'opening')
ON CONFLICT (code) DO NOTHING;

-- Defaults (still changeable): the miscellaneous and opening journals and
-- the accounts of the Belgian chart.
UPDATE invoicing_settings SET
    closing_journal_id = (SELECT id FROM accounting_journals WHERE journal_type = 'miscellaneous'
                          AND is_active ORDER BY (code IN ('DIV', 'OD', 'MISC')) DESC, code LIMIT 1),
    opening_journal_id = (SELECT id FROM accounting_journals WHERE journal_type = 'opening'
                          AND is_active ORDER BY code LIMIT 1),
    carried_forward_account_id = (SELECT id FROM accounting_accounts
                                  WHERE code = '14' AND allows_posting AND is_active),
    legal_reserve_account_id = (SELECT id FROM accounting_accounts
                                WHERE code = '130' AND allows_posting AND is_active),
    other_reserves_account_id = (SELECT id FROM accounting_accounts
                                 WHERE code = '133' AND allows_posting AND is_active),
    dividend_account_id = (SELECT id FROM accounting_accounts
                           WHERE code = '471' AND allows_posting AND is_active),
    directors_account_id = (SELECT id FROM accounting_accounts
                            WHERE code = '472' AND allows_posting AND is_active),
    employees_account_id = (SELECT id FROM accounting_accounts
                            WHERE code = '473' AND allows_posting AND is_active),
    other_beneficiaries_account_id = (SELECT id FROM accounting_accounts
                                      WHERE code = '473' AND allows_posting AND is_active);

-- The opening balance from earlier software: a draft until it is posted as
-- the first entry of the first fiscal year.
CREATE TABLE opening_balances (
    id             uuid PRIMARY KEY     DEFAULT uuidv7(),
    fiscal_year_id uuid        NOT NULL UNIQUE REFERENCES accounting_fiscal_years (id),
    status         varchar(20) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted')),
    entry_id       uuid UNIQUE REFERENCES accounting_entries (id),
    posted_at      timestamptz,
    posted_by_id   uuid REFERENCES users (id),
    created_by_id  uuid        NOT NULL REFERENCES users (id),
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'posted') = (entry_id IS NOT NULL AND posted_at IS NOT NULL
                                  AND posted_by_id IS NOT NULL))
);

CREATE TABLE opening_balance_lines (
    id                 uuid PRIMARY KEY        DEFAULT uuidv7(),
    opening_balance_id uuid           NOT NULL REFERENCES opening_balances (id) ON DELETE CASCADE,
    line_no            integer        NOT NULL,
    account_id         uuid           NOT NULL REFERENCES accounting_accounts (id),
    customer_id        uuid REFERENCES customers (id),
    debit              numeric(15, 2) NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit             numeric(15, 2) NOT NULL DEFAULT 0 CHECK (credit >= 0),
    document_number    varchar(50),
    document_date      date,
    due_date           date,
    -- 12 digits of a Belgian structured reference.
    payment_reference  varchar(12),
    UNIQUE (opening_balance_id, line_no),
    CHECK (NOT (debit > 0 AND credit > 0)),
    CHECK (debit > 0 OR credit > 0),
    CHECK (document_number IS NULL OR customer_id IS NOT NULL)
);

-- The open documents of the opening balance (lines with a document
-- number), made when it is posted. `incoming`: paid by money in (a debit,
-- e.g. a customer invoice); otherwise by money out.
CREATE TABLE opening_items (
    id                uuid PRIMARY KEY        DEFAULT uuidv7(),
    line_id           uuid           NOT NULL UNIQUE REFERENCES opening_balance_lines (id),
    entry_id          uuid           NOT NULL REFERENCES accounting_entries (id),
    account_id        uuid           NOT NULL REFERENCES accounting_accounts (id),
    customer_id       uuid           NOT NULL REFERENCES customers (id),
    document_number   varchar(50)    NOT NULL,
    document_date     date           NOT NULL,
    due_date          date           NOT NULL,
    payment_reference varchar(12),
    incoming          boolean        NOT NULL,
    amount            numeric(15, 2) NOT NULL CHECK (amount > 0)
);

CREATE INDEX idx_opening_items_customer ON opening_items (customer_id);
CREATE INDEX idx_opening_items_reference ON opening_items (payment_reference);

CREATE TRIGGER update_updated_at_on_opening_balances_table
    BEFORE UPDATE ON opening_balances
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

-- A posted opening balance never changes; its lines neither.
CREATE OR REPLACE FUNCTION opening_balances_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'opening balances are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'posted' THEN
        RAISE EXCEPTION 'posted opening balance % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.status = 'posted' THEN
        PERFORM 1 FROM accounting_entries
            WHERE id = NEW.entry_id AND status = 'posted' AND kind = 'opening_balance';
        IF NOT FOUND THEN
            RAISE EXCEPTION 'opening balance % needs its posted entry', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER opening_balances_guard
    BEFORE INSERT OR UPDATE OR DELETE ON opening_balances
    FOR EACH ROW EXECUTE FUNCTION opening_balances_guard();

CREATE OR REPLACE FUNCTION opening_balance_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    balance_id uuid := CASE WHEN TG_OP = 'INSERT' THEN NEW.opening_balance_id
                            ELSE OLD.opening_balance_id END;
BEGIN
    IF EXISTS (SELECT 1 FROM opening_balances WHERE id = balance_id AND status = 'posted') THEN
        RAISE EXCEPTION 'the lines of posted opening balance % cannot change', balance_id
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;

CREATE TRIGGER opening_balance_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON opening_balance_lines
    FOR EACH ROW EXECUTE FUNCTION opening_balance_lines_guard();

-- Open items never change.
CREATE OR REPLACE FUNCTION opening_items_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    RAISE EXCEPTION 'opening items cannot be changed or deleted' USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER opening_items_guard
    BEFORE UPDATE OR DELETE ON opening_items
    FOR EACH ROW EXECUTE FUNCTION opening_items_guard();

-- Bank matching against open items.
ALTER TABLE bank_allocations
    ADD COLUMN opening_item_id uuid REFERENCES opening_items (id);
ALTER TABLE bank_allocations DROP CONSTRAINT IF EXISTS bank_allocations_target_check;
ALTER TABLE bank_allocations ADD CONSTRAINT bank_allocations_target_check
    CHECK (target IN ('invoice', 'purchase_invoice', 'account', 'opening_item'));
ALTER TABLE bank_allocations ADD CONSTRAINT bank_allocations_opening_item_check
    CHECK ((target = 'opening_item') = (opening_item_id IS NOT NULL));
CREATE INDEX idx_bank_allocations_opening_item ON bank_allocations (opening_item_id);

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

-- Open amount and payment status of the open items: the amount minus what
-- is matched in its own direction (refunds the other way add again).
CREATE VIEW opening_item_open_amounts AS
WITH amounts AS (
    SELECT o.id, o.amount,
           greatest(o.amount - coalesce((SELECT sum(CASE WHEN o.incoming THEN a.amount ELSE -a.amount END)
                                         FROM bank_allocations a WHERE a.opening_item_id = o.id), 0),
                    0) AS open_amount
    FROM opening_items o
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN open_amount = amount THEN 'open'
            ELSE 'partial' END AS payment_status
FROM amounts;
