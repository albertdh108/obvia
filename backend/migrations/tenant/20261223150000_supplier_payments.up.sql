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

-- Supplier payments and batch payments with a SEPA credit transfer file
-- (docs/payments.md). The flow and the names follow Odoo (Pay, payment,
-- batch payment, validate, trusted bank account); the approval of a batch
-- by another user is Obvia's addition. Nothing here books anything: the
-- bank statement books the payment.

-- The vendor's preferred payment method and whether his bank account is
-- trusted. A changed IBAN is no longer trusted.
ALTER TABLE customers
    ADD COLUMN payment_method     varchar(20) NOT NULL DEFAULT 'manual'
        CHECK (payment_method IN ('manual', 'sepa_ct')),
    ADD COLUMN iban_trusted_at    timestamptz,
    ADD COLUMN iban_trusted_by_id uuid REFERENCES users (id),
    ADD CONSTRAINT customers_iban_trusted_check
        CHECK ((iban_trusted_at IS NULL) = (iban_trusted_by_id IS NULL)),
    ADD CONSTRAINT customers_iban_trusted_needs_iban
        CHECK (iban_trusted_at IS NULL OR iban IS NOT NULL);

CREATE TABLE payment_settings (
    id             boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- A batch payment is approved by another user before it is validated.
    batch_approval boolean     NOT NULL DEFAULT true,
    updated_at     timestamptz NOT NULL DEFAULT now()
);
INSERT INTO payment_settings DEFAULT VALUES;

-- CODA record 2.2, positions 64-98: the customer reference, for a SEPA
-- credit transfer the end-to-end identification.
ALTER TABLE bank_statement_lines ADD COLUMN end_to_end_id varchar(35);
CREATE INDEX idx_bank_statement_lines_end_to_end ON bank_statement_lines (end_to_end_id);

CREATE TABLE batch_payments (
    id              uuid PRIMARY KEY     DEFAULT uuidv7(),
    number          integer     NOT NULL,
    year            integer     NOT NULL,
    reference       varchar(35) NOT NULL UNIQUE,
    journal_id      uuid        NOT NULL REFERENCES accounting_journals (id),
    payment_method  varchar(20) NOT NULL DEFAULT 'sepa_ct' CHECK (payment_method = 'sepa_ct'),
    execution_date  date        NOT NULL,
    status          varchar(20) NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'to_approve', 'approved', 'validated', 'reconciled', 'cancelled')),
    -- The SEPA file, made on validation.
    message_id      varchar(35) UNIQUE,
    xml             text,
    created_by_id   uuid        NOT NULL REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    submitted_by_id uuid REFERENCES users (id),
    submitted_at    timestamptz,
    approved_by_id  uuid REFERENCES users (id),
    approved_at     timestamptz,
    validated_by_id uuid REFERENCES users (id),
    validated_at    timestamptz,
    UNIQUE (year, number),
    CHECK ((status IN ('validated', 'reconciled')) = (xml IS NOT NULL)),
    CHECK ((xml IS NULL) = (message_id IS NULL)),
    CHECK (status <> 'approved' OR approved_by_id IS NOT NULL)
);

CREATE TABLE supplier_payments (
    id              uuid PRIMARY KEY        DEFAULT uuidv7(),
    number          integer        NOT NULL,
    year            integer        NOT NULL,
    reference       varchar(35)    NOT NULL UNIQUE,
    supplier_id     uuid           NOT NULL REFERENCES customers (id),
    journal_id      uuid           NOT NULL REFERENCES accounting_journals (id),
    payment_method  varchar(20)    NOT NULL CHECK (payment_method IN ('manual', 'sepa_ct')),
    payment_date    date           NOT NULL,
    amount          numeric(15, 2) NOT NULL CHECK (amount > 0),
    communication   varchar(140)   NOT NULL DEFAULT '',
    creditor_name   varchar(140)   NOT NULL,
    creditor_iban   varchar(34),
    creditor_bic    varchar(11),
    status          varchar(20)    NOT NULL DEFAULT 'in_process'
        CHECK (status IN ('in_process', 'paid', 'cancelled')),
    batch_id        uuid REFERENCES batch_payments (id),
    created_by_id   uuid           NOT NULL REFERENCES users (id),
    created_at      timestamptz    NOT NULL DEFAULT now(),
    updated_at      timestamptz    NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK (payment_method <> 'sepa_ct' OR creditor_iban IS NOT NULL),
    CHECK (batch_id IS NULL OR payment_method = 'sepa_ct'),
    CHECK (status <> 'cancelled' OR batch_id IS NULL)
);
CREATE INDEX idx_supplier_payments_batch ON supplier_payments (batch_id);
CREATE INDEX idx_supplier_payments_supplier ON supplier_payments (supplier_id);

-- What a payment pays: a purchase invoice or an open payable of the
-- opening balance (positive), or a credit note it deducts (negative).
CREATE TABLE supplier_payment_items (
    id                  uuid PRIMARY KEY        DEFAULT uuidv7(),
    payment_id          uuid           NOT NULL REFERENCES supplier_payments (id) ON DELETE CASCADE,
    purchase_invoice_id uuid REFERENCES purchase_invoices (id),
    opening_item_id     uuid REFERENCES opening_items (id),
    amount              numeric(15, 2) NOT NULL CHECK (amount <> 0),
    CHECK (num_nonnulls(purchase_invoice_id, opening_item_id) = 1),
    UNIQUE (payment_id, purchase_invoice_id),
    UNIQUE (payment_id, opening_item_id)
);
CREATE INDEX idx_supplier_payment_items_invoice ON supplier_payment_items (purchase_invoice_id);
CREATE INDEX idx_supplier_payment_items_opening ON supplier_payment_items (opening_item_id);

CREATE TRIGGER update_updated_at_on_batch_payments_table
    BEFORE UPDATE ON batch_payments
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();
CREATE TRIGGER update_updated_at_on_supplier_payments_table
    BEFORE UPDATE ON supplier_payments
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

-- What happened to payments, batches and trusted bank accounts; nobody
-- changes or deletes it.
CREATE TABLE payment_events (
    id            uuid PRIMARY KEY     DEFAULT uuidv7(),
    at            timestamptz NOT NULL DEFAULT now(),
    -- NULL: the database itself (an IBAN that changed).
    actor_user_id uuid REFERENCES users (id),
    event         varchar(32) NOT NULL CHECK (event IN
        ('payment_registered', 'payment_changed', 'payment_cancelled', 'payment_paid',
         'payment_removed', 'batch_created', 'batch_changed', 'batch_submitted',
         'batch_approved', 'batch_approval_reset', 'batch_approval_refused',
         'batch_validated', 'batch_downloaded', 'batch_cancelled', 'batch_reconciled',
         'iban_trusted', 'iban_untrusted', 'settings_changed')),
    batch_id      uuid REFERENCES batch_payments (id),
    payment_id    uuid REFERENCES supplier_payments (id),
    customer_id   uuid REFERENCES customers (id),
    detail        jsonb       NOT NULL DEFAULT '{}'::jsonb
);
CREATE INDEX idx_payment_events_batch ON payment_events (batch_id);
CREATE INDEX idx_payment_events_payment ON payment_events (payment_id);

CREATE OR REPLACE FUNCTION payment_events_append_only() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    RAISE EXCEPTION 'payment events cannot be changed or deleted' USING ERRCODE = 'check_violation';
END;
$$;
CREATE TRIGGER payment_events_append_only
    BEFORE UPDATE OR DELETE ON payment_events
    FOR EACH ROW EXECUTE FUNCTION payment_events_append_only();

-- A new contact's bank account is not trusted; a changed IBAN no longer.
CREATE OR REPLACE FUNCTION customers_iban_trust() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.iban_trusted_at := NULL;
        NEW.iban_trusted_by_id := NULL;
        RETURN NEW;
    END IF;
    IF upper(replace(coalesce(NEW.iban, ''), ' ', ''))
        IS DISTINCT FROM upper(replace(coalesce(OLD.iban, ''), ' ', '')) THEN
        IF OLD.iban_trusted_at IS NOT NULL THEN
            INSERT INTO payment_events (event, customer_id) VALUES ('iban_untrusted', NEW.id);
        END IF;
        NEW.iban_trusted_at := NULL;
        NEW.iban_trusted_by_id := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER customers_iban_trust
    BEFORE INSERT OR UPDATE ON customers
    FOR EACH ROW EXECUTE FUNCTION customers_iban_trust();

-- Whoever submitted a batch does not approve it while the setting asks
-- for approval (segregation of duties); the server checks it first.
CREATE OR REPLACE FUNCTION batch_payments_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'batch payments are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' THEN
        IF OLD.status NOT IN ('draft', 'cancelled') OR OLD.xml IS NOT NULL THEN
            RAISE EXCEPTION 'only a draft batch payment is deleted' USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status IN ('validated', 'reconciled') AND
       (NEW.xml IS DISTINCT FROM OLD.xml OR NEW.journal_id <> OLD.journal_id
        OR NEW.execution_date <> OLD.execution_date OR NEW.status NOT IN ('validated', 'reconciled')) THEN
        RAISE EXCEPTION 'a validated batch payment cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.status = 'approved' AND OLD.status <> 'approved'
       AND (SELECT batch_approval FROM payment_settings)
       AND NEW.approved_by_id IN (NEW.created_by_id, NEW.submitted_by_id) THEN
        RAISE EXCEPTION 'the batch payment is approved by another user' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.status = 'validated' AND OLD.status IN ('draft', 'to_approve')
       AND (SELECT batch_approval FROM payment_settings) THEN
        RAISE EXCEPTION 'the batch payment needs approval first' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER batch_payments_guard
    BEFORE INSERT OR UPDATE OR DELETE ON batch_payments
    FOR EACH ROW EXECUTE FUNCTION batch_payments_guard();

-- A payment in a validated batch keeps its amount, account and items.
CREATE OR REPLACE FUNCTION supplier_payments_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'payments are cancelled, not deleted' USING ERRCODE = 'check_violation';
    END IF;
    IF EXISTS (SELECT 1 FROM batch_payments b WHERE b.id = OLD.batch_id
               AND b.status IN ('validated', 'reconciled'))
       AND NEW.batch_id IS NOT DISTINCT FROM OLD.batch_id
       AND (NEW.amount <> OLD.amount OR NEW.creditor_iban IS DISTINCT FROM OLD.creditor_iban
            OR NEW.communication <> OLD.communication OR NEW.status = 'cancelled') THEN
        RAISE EXCEPTION 'a payment of a validated batch cannot change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER supplier_payments_guard
    BEFORE UPDATE OR DELETE ON supplier_payments
    FOR EACH ROW EXECUTE FUNCTION supplier_payments_guard();

-- Bank matching of a payment: one bank line can pay the invoices of a
-- payment (or of a whole batch) and deduct the supplier's credit notes in
-- the same transfer. Only such an allocation (with supplier_payment_id,
-- on a purchase credit note) may have the other sign than its line; the
-- line still carries at most its own amount, counted with signs. Without
-- payments nothing changes: every allocation has the sign of its line.
ALTER TABLE bank_allocations
    ADD COLUMN supplier_payment_id uuid REFERENCES supplier_payments (id);
CREATE INDEX idx_bank_allocations_supplier_payment ON bank_allocations (supplier_payment_id);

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
    IF sign(NEW.amount) <> sign(line_amount)
       AND NOT (NEW.supplier_payment_id IS NOT NULL AND line_amount < 0 AND EXISTS (
                SELECT 1 FROM purchase_invoices
                WHERE id = NEW.purchase_invoice_id AND kind = 'credit_note')) THEN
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
    -- With signs: the same as the sum of the absolute amounts when every
    -- allocation has the sign of the line.
    IF sign(line_amount) * ((SELECT coalesce(sum(amount), 0) FROM bank_allocations
                             WHERE line_id = NEW.line_id) + NEW.amount) > abs(line_amount) THEN
        RAISE EXCEPTION 'allocations exceed their line' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
