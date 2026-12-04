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

-- Bank statements read from CODA files and their matching (docs/banking.md).

ALTER TABLE accounting_journals
    ADD COLUMN iban varchar(34) UNIQUE,
    ADD CONSTRAINT accounting_journals_iban_financial
        CHECK (iban IS NULL OR journal_type = 'financial');

ALTER TABLE invoicing_settings
    ADD COLUMN suspense_account_id uuid REFERENCES accounting_accounts (id);

UPDATE invoicing_settings
SET suspense_account_id = (SELECT id FROM accounting_accounts WHERE code = '499')
WHERE suspense_account_id IS NULL;

CREATE TABLE bank_statements (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    journal_id       uuid          NOT NULL REFERENCES accounting_journals (id),
    sequence         integer       NOT NULL,
    year             integer       NOT NULL,
    old_balance      numeric(15, 2) NOT NULL,
    old_balance_date date          NOT NULL,
    new_balance      numeric(15, 2) NOT NULL,
    new_balance_date date          NOT NULL,
    previous_gap     boolean       NOT NULL DEFAULT false,
    status           varchar(20)   NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted')),
    journal_entry_id uuid UNIQUE REFERENCES accounting_entries (id),
    file_name        varchar(255)  NOT NULL,
    posted_at        timestamptz,
    posted_by_id     uuid REFERENCES users (id),
    created_by_id    uuid          NOT NULL REFERENCES users (id),
    created_at       timestamptz   NOT NULL DEFAULT now(),
    updated_at       timestamptz   NOT NULL DEFAULT now(),
    UNIQUE (journal_id, year, sequence),
    CHECK ((status = 'posted') = (journal_entry_id IS NOT NULL)),
    CHECK ((status = 'posted') = (posted_at IS NOT NULL AND posted_by_id IS NOT NULL))
);

CREATE TABLE bank_statement_lines (
    id                   uuid PRIMARY KEY DEFAULT uuidv7(),
    statement_id         uuid          NOT NULL REFERENCES bank_statements (id) ON DELETE CASCADE,
    line_no              integer       NOT NULL,
    entry_date           date          NOT NULL,
    value_date           date,
    amount               numeric(15, 2) NOT NULL CHECK (amount <> 0),
    counterparty_name    varchar(255)  NOT NULL DEFAULT '',
    counterparty_iban    varchar(34),
    counterparty_bic     varchar(11),
    communication        text          NOT NULL DEFAULT '',
    structured_reference varchar(12),
    bank_reference       varchar(21)   NOT NULL DEFAULT '',
    transaction_code     varchar(8)    NOT NULL DEFAULT '',
    details              text          NOT NULL DEFAULT '',
    UNIQUE (statement_id, line_no)
);

CREATE TABLE bank_allocations (
    id                  uuid PRIMARY KEY DEFAULT uuidv7(),
    line_id             uuid          NOT NULL REFERENCES bank_statement_lines (id) ON DELETE CASCADE,
    target              varchar(20)   NOT NULL
                        CHECK (target IN ('invoice', 'purchase_invoice', 'account')),
    invoice_id          uuid REFERENCES invoices (id),
    purchase_invoice_id uuid REFERENCES purchase_invoices (id),
    account_id          uuid REFERENCES accounting_accounts (id),
    customer_id         uuid REFERENCES customers (id),
    amount              numeric(15, 2) NOT NULL CHECK (amount <> 0),
    auto                boolean       NOT NULL DEFAULT false,
    journal_entry_id    uuid UNIQUE REFERENCES accounting_entries (id),
    created_by_id       uuid          NOT NULL REFERENCES users (id),
    created_at          timestamptz   NOT NULL DEFAULT now(),
    CHECK ((target = 'invoice') = (invoice_id IS NOT NULL)),
    CHECK ((target = 'purchase_invoice') = (purchase_invoice_id IS NOT NULL)),
    CHECK ((target = 'account') = (account_id IS NOT NULL))
);

CREATE INDEX idx_bank_allocations_line ON bank_allocations (line_id);
CREATE INDEX idx_bank_allocations_invoice ON bank_allocations (invoice_id);
CREATE INDEX idx_bank_allocations_purchase_invoice ON bank_allocations (purchase_invoice_id);
CREATE INDEX idx_bank_statement_lines_reference ON bank_statement_lines (structured_reference);

CREATE TABLE bank_counterparty_accounts (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    counterparty_key varchar(255) NOT NULL UNIQUE,
    account_id       uuid         NOT NULL REFERENCES accounting_accounts (id),
    customer_id      uuid REFERENCES customers (id),
    updated_at       timestamptz  NOT NULL DEFAULT now()
);

CREATE TRIGGER update_updated_at_on_bank_statements_table
    BEFORE UPDATE ON bank_statements
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

-- A posted statement never changes; it becomes posted only with a posted
-- journal entry, and statements of a journal are posted in order.
CREATE OR REPLACE FUNCTION bank_statements_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'bank statements are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'posted' THEN
        RAISE EXCEPTION 'posted bank statement % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.journal_id <> OLD.journal_id OR NEW.sequence <> OLD.sequence OR NEW.year <> OLD.year
        OR NEW.old_balance <> OLD.old_balance OR NEW.new_balance <> OLD.new_balance THEN
        RAISE EXCEPTION 'the numbers of bank statement % cannot change', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.status = 'posted' THEN
        PERFORM 1 FROM accounting_entries
            WHERE id = NEW.journal_entry_id AND status = 'posted' AND journal_id = NEW.journal_id;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'bank statement % needs a posted entry in its journal', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
        PERFORM 1 FROM bank_statements
            WHERE journal_id = NEW.journal_id AND status = 'draft' AND id <> NEW.id
              AND (year < NEW.year OR (year = NEW.year AND sequence < NEW.sequence));
        IF FOUND THEN
            RAISE EXCEPTION 'an earlier statement of journal % is still a draft', NEW.journal_id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER bank_statements_guard
    BEFORE INSERT OR UPDATE OR DELETE ON bank_statements
    FOR EACH ROW EXECUTE FUNCTION bank_statements_guard();

-- Lines never change; they come and go only with a draft statement.
CREATE OR REPLACE FUNCTION bank_statement_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    stmt_id uuid := CASE WHEN TG_OP = 'INSERT' THEN NEW.statement_id ELSE OLD.statement_id END;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'bank statement lines cannot be changed' USING ERRCODE = 'check_violation';
    END IF;
    IF EXISTS (SELECT 1 FROM bank_statements WHERE id = stmt_id AND status = 'posted') THEN
        RAISE EXCEPTION 'the lines of posted bank statement % cannot change', stmt_id
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;

CREATE TRIGGER bank_statement_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON bank_statement_lines
    FOR EACH ROW EXECUTE FUNCTION bank_statement_lines_guard();

-- Allocations never change. On a posted statement only a match after
-- posting (with its own journal entry) can be added or removed; the
-- documents must be final.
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

CREATE TRIGGER bank_allocations_guard
    BEFORE INSERT OR UPDATE OR DELETE ON bank_allocations
    FOR EACH ROW EXECUTE FUNCTION bank_allocations_guard();

-- Open amount and payment status of final sales documents. An invoice and
-- its credit notes form a group: what the customer still owes is the
-- invoice minus its credit notes minus every allocation in the group
-- (payments in are positive, refunds out negative). A credit note is open
-- only for a refund that is due.
CREATE VIEW invoice_open_amounts AS
WITH docs AS (
    SELECT i.id, i.kind, coalesce(i.credited_invoice_id, i.id) AS group_id, i.total AS amount,
           coalesce((SELECT sum(a.amount) FROM bank_allocations a WHERE a.invoice_id = i.id), 0)
               AS allocated
    FROM invoices i
    WHERE i.status = 'final'
), groups AS (
    SELECT group_id,
           sum(CASE WHEN kind = 'invoice' THEN amount ELSE -amount END) - sum(allocated) AS open
    FROM docs GROUP BY group_id
), amounts AS (
    SELECT d.id, d.amount,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open, 0)
                ELSE least(d.amount + d.allocated, greatest(-g.open, 0)) END AS open_amount
    FROM docs d JOIN groups g ON g.group_id = d.group_id
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN open_amount = amount THEN 'open'
            ELSE 'partial' END AS payment_status
FROM amounts;

-- The same for purchases, where money goes out: what the company still
-- owes is the amount to pay (net with reverse charge) minus credit notes
-- plus the allocations (payments out are negative, refunds in positive).
CREATE VIEW purchase_invoice_open_amounts AS
WITH docs AS (
    SELECT p.id, p.kind, coalesce(p.credited_invoice_id, p.id) AS group_id,
           CASE WHEN p.reverse_charge THEN p.total_net ELSE p.total END AS amount,
           coalesce((SELECT sum(a.amount) FROM bank_allocations a
                     WHERE a.purchase_invoice_id = p.id), 0) AS allocated
    FROM purchase_invoices p
    WHERE p.status = 'final'
), groups AS (
    SELECT group_id,
           sum(CASE WHEN kind = 'invoice' THEN amount ELSE -amount END) + sum(allocated) AS open
    FROM docs GROUP BY group_id
), amounts AS (
    SELECT d.id, d.amount,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open, 0)
                ELSE least(d.amount - d.allocated, greatest(-g.open, 0)) END AS open_amount
    FROM docs d JOIN groups g ON g.group_id = d.group_id
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN open_amount = amount THEN 'open'
            ELSE 'partial' END AS payment_status
FROM amounts;
