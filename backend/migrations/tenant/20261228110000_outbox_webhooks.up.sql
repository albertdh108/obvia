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

-- The transactional outbox and the webhooks (docs/webhooks.md).
--
-- outbox_events: a business event, written by the triggers below in the
-- transaction of the change itself, so it exists exactly when the change
-- is committed. An event is written only while an active webhook
-- subscription of an active integration wants it; the delivery job fans
-- it out to webhook_deliveries and deletes old events.

CREATE TABLE outbox_events
(
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id       uuid        NOT NULL DEFAULT uuidv7() UNIQUE,
    event_type     varchar(64) NOT NULL,
    aggregate_type varchar(32) NOT NULL,
    aggregate_id   uuid        NOT NULL,
    data           jsonb       NOT NULL,
    occurred_at    timestamptz NOT NULL DEFAULT now(),
    dispatched_at  timestamptz
);

CREATE INDEX idx_outbox_events_pending ON outbox_events (id) WHERE dispatched_at IS NULL;

CREATE TABLE webhook_subscriptions
(
    id             uuid PRIMARY KEY DEFAULT uuidv7(),
    integration_id uuid         NOT NULL REFERENCES integrations (id),
    name           varchar(100) NOT NULL CHECK (btrim(name) <> ''),
    url            text         NOT NULL CHECK (url ~ '^https?://' AND length(url) <= 2000),
    events         text[]       NOT NULL CHECK (cardinality(events) > 0),
    -- Sealed with [secrets] key (common::secrets), the row id as owner.
    secret         text         NOT NULL,
    active         boolean      NOT NULL DEFAULT true,
    created_by_id  uuid         NOT NULL REFERENCES users (id),
    created_at     timestamptz  NOT NULL DEFAULT now(),
    updated_at     timestamptz  NOT NULL DEFAULT now(),
    deleted_at     timestamptz
);

CREATE INDEX idx_webhook_subscriptions_events ON webhook_subscriptions USING gin (events)
    WHERE active AND deleted_at IS NULL;

CREATE TABLE webhook_deliveries
(
    id              uuid PRIMARY KEY DEFAULT uuidv7(),
    subscription_id uuid        NOT NULL REFERENCES webhook_subscriptions (id),
    -- The event as sent: the outbox row may be deleted before the log.
    event_id        uuid        NOT NULL,
    event_seq       bigint      NOT NULL,
    event_type      varchar(64) NOT NULL,
    body            jsonb       NOT NULL,
    status          varchar(16) NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'delivered', 'dead')),
    attempts        integer     NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    last_attempt_at timestamptz,
    response_status integer,
    last_error      text,
    delivered_at    timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (subscription_id, event_id)
);

CREATE INDEX idx_webhook_deliveries_due ON webhook_deliveries (subscription_id, event_seq)
    WHERE status = 'pending';
CREATE INDEX idx_webhook_deliveries_log ON webhook_deliveries (subscription_id, created_at DESC);

-- Writes an event when an active subscription of an active integration
-- wants it.
CREATE FUNCTION outbox_emit(p_type text, p_aggregate text, p_id uuid, p_data jsonb)
    RETURNS void
    LANGUAGE plpgsql AS
$$
BEGIN
    IF EXISTS (SELECT 1
               FROM webhook_subscriptions s
                        JOIN integrations i ON i.id = s.integration_id
               WHERE s.active
                 AND s.deleted_at IS NULL
                 AND i.active
                 AND p_type = ANY (s.events)) THEN
        INSERT INTO outbox_events (event_type, aggregate_type, aggregate_id, data)
        VALUES (p_type, p_aggregate, p_id, p_data);
    END IF;
END
$$;

-- invoice.finalized, credit_note.finalized; invoice.paid when a final
-- credit note settles the invoice it credits.
CREATE FUNCTION outbox_invoices() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit(
            CASE NEW.kind WHEN 'credit_note' THEN 'credit_note.finalized' ELSE 'invoice.finalized' END,
            'invoice', NEW.id,
            jsonb_build_object(
                    'id', NEW.id, 'kind', NEW.kind, 'number', NEW.number, 'year', NEW.year,
                    'invoice_date', NEW.invoice_date, 'due_date', NEW.due_date,
                    'customer_id', NEW.customer_id, 'total_net', NEW.total_net,
                    'total_vat', NEW.total_vat, 'total', NEW.total,
                    'credited_invoice_id', NEW.credited_invoice_id,
                    'sales_order_id', NEW.sales_order_id));
    IF NEW.credited_invoice_id IS NOT NULL THEN
        PERFORM outbox_invoice_paid(NEW.credited_invoice_id);
    END IF;
    RETURN NULL;
END
$$;

-- invoice.paid, once per invoice: what is open of its group (the invoice
-- and its final credit notes, as invoice_open_amounts) is nothing.
CREATE FUNCTION outbox_invoice_paid(p_invoice uuid) RETURNS void
    LANGUAGE plpgsql AS
$$
DECLARE
    inv invoices%ROWTYPE;
    open numeric;
BEGIN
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
    IF open <= 0 AND NOT EXISTS (SELECT 1
                                 FROM outbox_events
                                 WHERE event_type = 'invoice.paid' AND aggregate_id = p_invoice) THEN
        PERFORM outbox_emit('invoice.paid', 'invoice', p_invoice,
                            jsonb_build_object('id', inv.id, 'number', inv.number, 'year', inv.year,
                                               'customer_id', inv.customer_id, 'total', inv.total));
    END IF;
END
$$;

CREATE FUNCTION outbox_bank_allocations() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_invoice_paid(i.id)
    FROM invoices i
    WHERE i.id = NEW.invoice_id;
    PERFORM outbox_invoice_paid(i.credited_invoice_id)
    FROM invoices i
    WHERE i.id = NEW.invoice_id AND i.credited_invoice_id IS NOT NULL;
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_sales_orders() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('sales_order.confirmed', 'sales_order', NEW.id,
                        jsonb_build_object('id', NEW.id, 'number', NEW.number, 'year', NEW.year,
                                           'customer_id', NEW.customer_id, 'quote_id', NEW.quote_id,
                                           'order_date', NEW.order_date,
                                           'delivery_date', NEW.delivery_date));
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_delivery_notes() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('delivery.done', 'delivery_note', NEW.id,
                        jsonb_build_object('id', NEW.id, 'number', NEW.number, 'year', NEW.year,
                                           'sales_order_id', NEW.sales_order_id,
                                           'warehouse_id', NEW.warehouse_id,
                                           'delivery_date', NEW.delivery_date));
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_purchase_orders() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('purchase_order.confirmed', 'purchase_order', NEW.id,
                        jsonb_build_object('id', NEW.id, 'number', NEW.number, 'year', NEW.year,
                                           'supplier_id', NEW.supplier_id, 'order_date', NEW.order_date,
                                           'planned_date', NEW.planned_date,
                                           'currency_code', NEW.currency_code));
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_purchase_receipts() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('receipt.done', 'purchase_receipt', NEW.id,
                        jsonb_build_object('id', NEW.id, 'kind', NEW.kind, 'number', NEW.number,
                                           'year', NEW.year, 'purchase_order_id', NEW.purchase_order_id,
                                           'warehouse_id', NEW.warehouse_id, 'done_date', NEW.done_date));
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_purchase_invoices() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('purchase_invoice.finalized', 'purchase_invoice', NEW.id,
                        jsonb_build_object('id', NEW.id, 'kind', NEW.kind, 'number', NEW.number,
                                           'year', NEW.year, 'supplier_id', NEW.supplier_id,
                                           'invoice_date', NEW.invoice_date, 'due_date', NEW.due_date,
                                           'total', NEW.total,
                                           'credited_invoice_id', NEW.credited_invoice_id,
                                           'purchase_order_id', NEW.purchase_order_id));
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_batch_payments() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('payment.sent', 'batch_payment', NEW.id,
                        jsonb_build_object('id', NEW.id, 'number', NEW.number, 'year', NEW.year,
                                           'reference', NEW.reference,
                                           'payment_method', NEW.payment_method,
                                           'execution_date', NEW.execution_date));
    RETURN NULL;
END
$$;

CREATE FUNCTION outbox_customers() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    -- A change of bookkeeping columns only (the Peppol check) is no event.
    IF TG_OP = 'UPDATE' AND (to_jsonb(NEW) - 'updated_at' - 'peppol_checked_at')
        = (to_jsonb(OLD) - 'updated_at' - 'peppol_checked_at') THEN
        RETURN NULL;
    END IF;
    PERFORM outbox_emit(
            CASE TG_OP WHEN 'INSERT' THEN 'contact.created' ELSE 'contact.updated' END,
            'contact', NEW.id,
            jsonb_build_object('id', NEW.id, 'name', NEW.name, 'is_customer', NEW.is_customer,
                               'is_supplier', NEW.is_supplier, 'vat_number', NEW.vat_number,
                               'status', NEW.status, 'deleted', NEW.deleted_at IS NOT NULL));
    RETURN NULL;
END
$$;

-- stock.below_minimum: only where a minimum is set, when the stock on hand
-- goes from at least the minimum to below it.
CREATE FUNCTION outbox_inventory() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    PERFORM outbox_emit('stock.below_minimum', 'inventory', NEW.id,
                        jsonb_build_object('id', NEW.id, 'product_id', NEW.product_id,
                                           'warehouse_id', NEW.warehouse_id,
                                           'quantity_on_hand', NEW.quantity_on_hand,
                                           'minimum_stock', NEW.minimum_stock));
    RETURN NULL;
END
$$;

CREATE TRIGGER outbox_invoices
    AFTER UPDATE OF status ON invoices
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status AND NEW.status = 'final')
EXECUTE FUNCTION outbox_invoices();

CREATE TRIGGER outbox_bank_allocations
    AFTER INSERT ON bank_allocations
    FOR EACH ROW
    WHEN (NEW.invoice_id IS NOT NULL)
EXECUTE FUNCTION outbox_bank_allocations();

CREATE TRIGGER outbox_sales_orders
    AFTER UPDATE OF status ON sales_orders
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status AND NEW.status = 'confirmed')
EXECUTE FUNCTION outbox_sales_orders();

CREATE TRIGGER outbox_delivery_notes
    AFTER UPDATE OF status ON delivery_notes
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status AND NEW.status = 'validated')
EXECUTE FUNCTION outbox_delivery_notes();

CREATE TRIGGER outbox_purchase_orders
    AFTER UPDATE OF status ON purchase_orders
    FOR EACH ROW
    WHEN (OLD.status NOT IN ('purchase', 'done') AND NEW.status = 'purchase')
EXECUTE FUNCTION outbox_purchase_orders();

CREATE TRIGGER outbox_purchase_receipts
    AFTER UPDATE OF status ON purchase_receipts
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status AND NEW.status = 'done')
EXECUTE FUNCTION outbox_purchase_receipts();

CREATE TRIGGER outbox_purchase_invoices
    AFTER UPDATE OF status ON purchase_invoices
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status AND NEW.status = 'final')
EXECUTE FUNCTION outbox_purchase_invoices();

CREATE TRIGGER outbox_batch_payments
    AFTER UPDATE OF status ON batch_payments
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status AND NEW.status = 'validated')
EXECUTE FUNCTION outbox_batch_payments();

CREATE TRIGGER outbox_customers
    AFTER INSERT OR UPDATE ON customers
    FOR EACH ROW
EXECUTE FUNCTION outbox_customers();

CREATE TRIGGER outbox_inventory
    AFTER UPDATE OF quantity_on_hand, minimum_stock ON inventory
    FOR EACH ROW
    WHEN (NEW.minimum_stock > 0 AND NEW.quantity_on_hand < NEW.minimum_stock
        AND OLD.quantity_on_hand >= OLD.minimum_stock)
EXECUTE FUNCTION outbox_inventory();
