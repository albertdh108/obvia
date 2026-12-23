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
-- trusted: which IBAN (compact), by whom, when. A changed IBAN is no
-- longer trusted; who changed it last (`obvia.actor_user_id`, set by the
-- contact screens) may not trust it.
ALTER TABLE customers
    ADD COLUMN payment_method     varchar(20) NOT NULL DEFAULT 'manual'
        CHECK (payment_method IN ('manual', 'sepa_ct')),
    ADD COLUMN iban_trusted_at    timestamptz,
    ADD COLUMN iban_trusted_by_id uuid REFERENCES users (id),
    ADD COLUMN trusted_iban       varchar(34),
    ADD COLUMN iban_changed_by_id uuid REFERENCES users (id),
    ADD CONSTRAINT customers_iban_trusted_check
        CHECK ((iban_trusted_at IS NULL) = (iban_trusted_by_id IS NULL)
               AND (iban_trusted_at IS NULL) = (trusted_iban IS NULL)),
    ADD CONSTRAINT customers_iban_trusted_needs_iban
        CHECK (iban_trusted_at IS NULL OR iban IS NOT NULL);

-- The structured communication the supplier asks (Peppol PaymentID, or
-- typed in): the communication of a payment of the bill.
ALTER TABLE purchase_invoices ADD COLUMN payment_reference varchar(35);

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
    -- Left out when the batch was reconciled (the bank did not execute
    -- it): it stays in its batch, can be reconciled later on its own or
    -- cancelled; `not_executed_line_id` is the bank line of that match, so
    -- undoing the match brings it back.
    not_executed    boolean        NOT NULL DEFAULT false,
    not_executed_line_id uuid REFERENCES bank_statement_lines (id) ON DELETE SET NULL,
    created_by_id   uuid           NOT NULL REFERENCES users (id),
    created_at      timestamptz    NOT NULL DEFAULT now(),
    updated_at      timestamptz    NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK (payment_method <> 'sepa_ct' OR creditor_iban IS NOT NULL),
    CHECK (batch_id IS NULL OR payment_method = 'sepa_ct'),
    CHECK (status <> 'cancelled' OR batch_id IS NULL OR not_executed),
    CHECK (NOT not_executed OR batch_id IS NOT NULL)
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
         'iban_trusted', 'iban_untrusted', 'iban_trust_refused', 'payment_not_executed',
         'settings_changed')),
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
-- Only the current IBAN is trusted, never by who changed it last.
CREATE OR REPLACE FUNCTION customers_iban_trust() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    actor uuid := nullif(current_setting('obvia.actor_user_id', true), '')::uuid;
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.iban_trusted_at := NULL;
        NEW.iban_trusted_by_id := NULL;
        NEW.trusted_iban := NULL;
        NEW.iban_changed_by_id := CASE WHEN NEW.iban IS NOT NULL THEN actor END;
        RETURN NEW;
    END IF;
    IF upper(replace(coalesce(NEW.iban, ''), ' ', ''))
        IS DISTINCT FROM upper(replace(coalesce(OLD.iban, ''), ' ', '')) THEN
        IF OLD.iban_trusted_at IS NOT NULL THEN
            INSERT INTO payment_events (actor_user_id, event, customer_id, detail)
            VALUES (actor, 'iban_untrusted', NEW.id, jsonb_build_object('reason', 'iban_changed'));
        END IF;
        NEW.iban_trusted_at := NULL;
        NEW.iban_trusted_by_id := NULL;
        NEW.trusted_iban := NULL;
        NEW.iban_changed_by_id := actor;
        RETURN NEW;
    END IF;
    IF NEW.trusted_iban IS NOT NULL
       AND NEW.trusted_iban <> upper(replace(coalesce(NEW.iban, ''), ' ', '')) THEN
        RAISE EXCEPTION 'only the current IBAN is trusted' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.iban_trusted_by_id IS NOT NULL
       AND NEW.iban_trusted_by_id IS DISTINCT FROM OLD.iban_trusted_by_id
       AND NEW.iban_trusted_by_id = NEW.iban_changed_by_id THEN
        RAISE EXCEPTION 'who changed the IBAN does not trust it' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER customers_iban_trust
    BEFORE INSERT OR UPDATE ON customers
    FOR EACH ROW EXECUTE FUNCTION customers_iban_trust();

-- Why `actor` may not approve the batch (segregation of duties), or
-- NULL: he made or submitted it, registered or changed one of its
-- payments, changed the batch, or trusted or changed the IBAN of one of
-- its vendors. The server asks the same before it approves.
CREATE OR REPLACE FUNCTION batch_payments_conflict(batch uuid, actor uuid) RETURNS text
    LANGUAGE sql STABLE AS
$$
    SELECT CASE
        WHEN EXISTS (SELECT 1 FROM batch_payments b
                     WHERE b.id = batch AND actor IN (b.created_by_id, b.submitted_by_id))
            THEN 'same_user'
        WHEN EXISTS (SELECT 1 FROM supplier_payments p
                     WHERE p.batch_id = batch AND p.created_by_id = actor)
            THEN 'payment_registered'
        WHEN EXISTS (SELECT 1 FROM payment_events e
                     WHERE e.actor_user_id = actor
                       AND ((e.batch_id = batch
                             AND e.event IN ('batch_created', 'batch_changed', 'batch_submitted',
                                             'payment_changed', 'payment_cancelled'))
                            OR (e.event IN ('payment_registered', 'payment_changed')
                                AND e.payment_id IN (SELECT id FROM supplier_payments
                                                     WHERE batch_id = batch))))
            THEN 'payment_changed'
        WHEN EXISTS (SELECT 1 FROM supplier_payments p JOIN customers c ON c.id = p.supplier_id
                     WHERE p.batch_id = batch
                       AND actor IN (c.iban_trusted_by_id, c.iban_changed_by_id))
            THEN 'vendor_iban'
    END
$$;

-- A batch is approved by a user without a part in it (while the setting
-- asks for approval); a validated batch keeps its file and its people.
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
    IF OLD.status IN ('validated', 'reconciled') AND (
        NEW.status NOT IN ('validated', 'reconciled')
        OR (NEW.xml, NEW.message_id, NEW.journal_id, NEW.execution_date, NEW.reference,
            NEW.number, NEW.year, NEW.created_by_id, NEW.submitted_by_id, NEW.submitted_at,
            NEW.approved_by_id, NEW.approved_at, NEW.validated_by_id, NEW.validated_at)
           IS DISTINCT FROM
           (OLD.xml, OLD.message_id, OLD.journal_id, OLD.execution_date, OLD.reference,
            OLD.number, OLD.year, OLD.created_by_id, OLD.submitted_by_id, OLD.submitted_at,
            OLD.approved_by_id, OLD.approved_at, OLD.validated_by_id, OLD.validated_at)) THEN
        RAISE EXCEPTION 'a validated batch payment cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.status = 'approved' AND OLD.status <> 'approved'
       AND (SELECT batch_approval FROM payment_settings)
       AND batch_payments_conflict(NEW.id, NEW.approved_by_id) IS NOT NULL THEN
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

-- A payment of a validated batch is what the file says: only its status
-- (paid by the bank, cancelled when the bank did not execute it) and the
-- flag of a reconciliation that left it out change. Its items never.
CREATE OR REPLACE FUNCTION supplier_payments_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'payments are cancelled, not deleted' USING ERRCODE = 'check_violation';
    END IF;
    IF EXISTS (SELECT 1 FROM batch_payments b WHERE b.id = OLD.batch_id
               AND b.status IN ('validated', 'reconciled')) THEN
        IF (NEW.batch_id, NEW.number, NEW.year, NEW.reference, NEW.supplier_id, NEW.journal_id,
            NEW.payment_method, NEW.payment_date, NEW.amount, NEW.communication,
            NEW.creditor_name, NEW.creditor_iban, NEW.creditor_bic, NEW.created_by_id)
           IS DISTINCT FROM
           (OLD.batch_id, OLD.number, OLD.year, OLD.reference, OLD.supplier_id, OLD.journal_id,
            OLD.payment_method, OLD.payment_date, OLD.amount, OLD.communication,
            OLD.creditor_name, OLD.creditor_iban, OLD.creditor_bic, OLD.created_by_id)
           OR (NEW.status = 'cancelled' AND OLD.status <> 'cancelled' AND NOT NEW.not_executed)
           OR OLD.status = 'cancelled' THEN
            RAISE EXCEPTION 'a payment of a validated batch cannot change' USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER supplier_payments_guard
    BEFORE UPDATE OR DELETE ON supplier_payments
    FOR EACH ROW EXECUTE FUNCTION supplier_payments_guard();

CREATE OR REPLACE FUNCTION supplier_payment_items_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF EXISTS (SELECT 1 FROM supplier_payments p JOIN batch_payments b ON b.id = p.batch_id
               WHERE p.id = CASE WHEN TG_OP = 'DELETE' THEN OLD.payment_id ELSE NEW.payment_id END
                 AND b.status IN ('validated', 'reconciled')) THEN
        RAISE EXCEPTION 'a payment of a validated batch cannot change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
CREATE TRIGGER supplier_payment_items_guard
    BEFORE INSERT OR UPDATE OR DELETE ON supplier_payment_items
    FOR EACH ROW EXECUTE FUNCTION supplier_payment_items_guard();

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
