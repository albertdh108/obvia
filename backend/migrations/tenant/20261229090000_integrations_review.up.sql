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

-- Review of the integration API (25 Dec 2026, docs/integrations.md).
--
-- 1. A replayed response keeps its Location and Content-Disposition.
-- 2. A running data export proves it is alive (heartbeat), so the clean-up
--    does not take a long export for a dead one.
-- 3. invoice.paid is sent once per invoice by a lasting mark, not by
--    looking for an earlier event in outbox_events (those are purged).
-- 4. No event is written while the module integrations is switched off
--    for the company, and the triggers of bank allocations and contacts do
--    no work without a subscriber.

ALTER TABLE idempotency_keys ADD COLUMN response_headers jsonb;

ALTER TABLE data_exports ADD COLUMN heartbeat_at timestamptz;

CREATE TABLE outbox_once
(
    event_type   varchar(64) NOT NULL,
    aggregate_id uuid        NOT NULL,
    emitted_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (event_type, aggregate_id)
);

INSERT INTO outbox_once (event_type, aggregate_id, emitted_at)
SELECT event_type, aggregate_id, min(occurred_at)
FROM outbox_events
WHERE event_type = 'invoice.paid'
GROUP BY event_type, aggregate_id
ON CONFLICT DO NOTHING;

-- Whether an event of this type is wanted now: the module integrations is
-- on for the company (no row means the default, on) and an active
-- subscription of an active integration wants it.
CREATE FUNCTION outbox_wanted(p_type text) RETURNS boolean
    LANGUAGE sql
    STABLE AS
$$
SELECT NOT EXISTS (SELECT 1 FROM company_modules WHERE module = 'integrations' AND NOT active)
           AND EXISTS (SELECT 1
                       FROM webhook_subscriptions s
                                JOIN integrations i ON i.id = s.integration_id
                       WHERE s.active
                         AND s.deleted_at IS NULL
                         AND i.active
                         AND p_type = ANY (s.events))
$$;

CREATE OR REPLACE FUNCTION outbox_emit(p_type text, p_aggregate text, p_id uuid, p_data jsonb)
    RETURNS void
    LANGUAGE plpgsql AS
$$
BEGIN
    IF outbox_wanted(p_type) THEN
        INSERT INTO outbox_events (event_type, aggregate_type, aggregate_id, data)
        VALUES (p_type, p_aggregate, p_id, p_data);
    END IF;
END
$$;

-- invoice.paid, once per invoice (outbox_once): what is open of its group
-- (the invoice and its final credit notes, as invoice_open_amounts) is
-- nothing.
CREATE OR REPLACE FUNCTION outbox_invoice_paid(p_invoice uuid) RETURNS void
    LANGUAGE plpgsql AS
$$
DECLARE
    inv  invoices%ROWTYPE;
    open numeric;
BEGIN
    IF NOT outbox_wanted('invoice.paid')
        OR EXISTS (SELECT 1 FROM outbox_once WHERE event_type = 'invoice.paid' AND aggregate_id = p_invoice) THEN
        RETURN;
    END IF;
    SELECT * INTO inv FROM invoices WHERE id = p_invoice AND kind = 'invoice' AND status = 'final';
    IF NOT FOUND THEN
        RETURN;
    END IF;
    SELECT COALESCE(sum(CASE WHEN d.kind = 'invoice' THEN d.total ELSE -d.total END), 0)
               - COALESCE((SELECT sum(a.amount)
                           FROM bank_allocations a
                                    JOIN invoices g ON g.id = a.invoice_id
                           WHERE COALESCE(g.credited_invoice_id, g.id) = p_invoice
                             AND g.status = 'final'), 0)
    INTO open
    FROM invoices d
    WHERE COALESCE(d.credited_invoice_id, d.id) = p_invoice
      AND d.status = 'final';
    IF open <= 0 THEN
        INSERT INTO outbox_once (event_type, aggregate_id) VALUES ('invoice.paid', p_invoice)
        ON CONFLICT DO NOTHING;
        IF FOUND THEN
            PERFORM outbox_emit('invoice.paid', 'invoice', p_invoice,
                                jsonb_build_object('id', inv.id, 'number', inv.number, 'year', inv.year,
                                                   'customer_id', inv.customer_id, 'total', inv.total));
        END IF;
    END IF;
END
$$;

CREATE OR REPLACE FUNCTION outbox_bank_allocations() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF NOT outbox_wanted('invoice.paid') THEN
        RETURN NULL;
    END IF;
    PERFORM outbox_invoice_paid(i.id)
    FROM invoices i
    WHERE i.id = NEW.invoice_id;
    PERFORM outbox_invoice_paid(i.credited_invoice_id)
    FROM invoices i
    WHERE i.id = NEW.invoice_id AND i.credited_invoice_id IS NOT NULL;
    RETURN NULL;
END
$$;

CREATE OR REPLACE FUNCTION outbox_customers() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    v_type text := CASE TG_OP WHEN 'INSERT' THEN 'contact.created' ELSE 'contact.updated' END;
BEGIN
    IF NOT outbox_wanted(v_type) THEN
        RETURN NULL;
    END IF;
    -- A change of bookkeeping columns only (the Peppol check) is no event.
    IF TG_OP = 'UPDATE' AND (to_jsonb(NEW) - 'updated_at' - 'peppol_checked_at')
        = (to_jsonb(OLD) - 'updated_at' - 'peppol_checked_at') THEN
        RETURN NULL;
    END IF;
    PERFORM outbox_emit(v_type, 'contact', NEW.id,
                        jsonb_build_object('id', NEW.id, 'name', NEW.name, 'is_customer', NEW.is_customer,
                                           'is_supplier', NEW.is_supplier, 'vat_number', NEW.vat_number,
                                           'status', NEW.status, 'deleted', NEW.deleted_at IS NOT NULL));
    RETURN NULL;
END
$$;
