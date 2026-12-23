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

-- Sales orders and delivery notes. See docs/sales-orders.md.

CREATE TABLE sales_orders (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    number        integer,
    year          integer,
    customer_id   uuid        NOT NULL REFERENCES customers (id),
    quote_id      uuid REFERENCES quotes (id),
    order_date    date        NOT NULL,
    delivery_date date        NOT NULL,
    language      varchar(2)  NOT NULL CHECK (language IN ('hu', 'en', 'nl', 'fr')),
    status        varchar(20) NOT NULL DEFAULT 'draft'
                  CHECK (status IN ('draft', 'confirmed', 'cancelled')),
    notes         text        NOT NULL DEFAULT '',
    confirmed_at  timestamptz,
    created_by_id uuid        NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK (delivery_date >= order_date),
    CHECK ((status = 'draft') = (number IS NULL)),
    CHECK ((number IS NULL) = (year IS NULL))
);

-- One order per quote, unless it was cancelled.
CREATE UNIQUE INDEX sales_orders_one_per_quote ON sales_orders (quote_id)
    WHERE quote_id IS NOT NULL AND status <> 'cancelled';

CREATE TABLE sales_order_lines (
    id             uuid PRIMARY KEY DEFAULT uuidv7(),
    sales_order_id uuid           NOT NULL REFERENCES sales_orders (id) ON DELETE CASCADE,
    line_no        integer        NOT NULL,
    product_id     uuid REFERENCES products (id),
    service_id     uuid REFERENCES services (id),
    description    varchar(500)   NOT NULL,
    quantity       numeric(15, 3) NOT NULL CHECK (quantity > 0),
    unit_price     numeric(15, 4) NOT NULL CHECK (unit_price >= 0),
    discount_type  varchar(10)    NOT NULL DEFAULT 'none' CHECK (discount_type IN ('none', 'percent', 'amount')),
    discount_value numeric(15, 4) NOT NULL DEFAULT 0 CHECK (discount_value >= 0),
    tax_id         uuid           NOT NULL REFERENCES taxes (id),
    net            numeric(15, 2) NOT NULL CHECK (net >= 0),
    vat_rate       numeric(5, 2),          -- copy of the tax rate when saved (NULL: no rate applies)
    tax_label      varchar(255)   NOT NULL DEFAULT '',
    legal_text     text           NOT NULL DEFAULT '',
    UNIQUE (sales_order_id, line_no),
    CHECK (discount_type <> 'percent' OR discount_value <= 100),
    CHECK (discount_type <> 'none' OR discount_value = 0),
    -- Goods are delivered in hundredths (delivery note lines).
    CHECK (product_id IS NULL OR quantity = round(quantity, 2))
);

-- An invoice made from an order, and per invoice line the order line it
-- invoices; a credit note of such an invoice keeps both.
ALTER TABLE invoices ADD COLUMN sales_order_id uuid REFERENCES sales_orders (id);
ALTER TABLE invoice_lines ADD COLUMN sales_order_line_id uuid REFERENCES sales_order_lines (id);

CREATE TABLE delivery_notes (
    id              uuid PRIMARY KEY DEFAULT uuidv7(),
    number          integer,
    year            integer,
    sales_order_id  uuid        NOT NULL REFERENCES sales_orders (id),
    warehouse_id    uuid REFERENCES warehouses (id),
    -- The day the delivery is planned (the warehouse's agenda); the
    -- delivery date is the day it was validated (planned until then).
    planned_date    date        NOT NULL,
    delivery_date   date        NOT NULL,
    status          varchar(20) NOT NULL DEFAULT 'draft'
                    CHECK (status IN ('draft', 'validated', 'cancelled')),
    notes           text        NOT NULL DEFAULT '',
    validated_at    timestamptz,
    validated_by_id uuid REFERENCES users (id),
    cancelled_at    timestamptz,
    created_by_id   uuid        NOT NULL REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK ((number IS NULL) = (year IS NULL)),
    CHECK ((status = 'draft') = (number IS NULL)),
    CHECK ((status = 'draft') = (validated_at IS NULL)),
    CHECK (status = 'draft' OR warehouse_id IS NOT NULL)
);

CREATE TABLE delivery_note_lines (
    id                  uuid PRIMARY KEY DEFAULT uuidv7(),
    delivery_note_id    uuid           NOT NULL REFERENCES delivery_notes (id) ON DELETE CASCADE,
    sales_order_line_id uuid           NOT NULL REFERENCES sales_order_lines (id),
    line_no             integer        NOT NULL,
    product_id          uuid           NOT NULL REFERENCES products (id),
    description         varchar(500)   NOT NULL,
    -- Stock moves in two decimals (inventory_movements.quantity).
    quantity            numeric(15, 2) NOT NULL CHECK (quantity >= 0),
    UNIQUE (delivery_note_id, line_no),
    UNIQUE (delivery_note_id, sales_order_line_id)
);

-- Lines of a confirmed or cancelled order do not change; a confirmed order
-- is not deleted (it is cancelled).
CREATE OR REPLACE FUNCTION sales_order_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(20);
BEGIN
    SELECT status INTO parent_status FROM sales_orders
        WHERE id = CASE WHEN TG_OP = 'DELETE' THEN OLD.sales_order_id ELSE NEW.sales_order_id END
        FOR SHARE;
    IF parent_status IS NOT NULL AND parent_status <> 'draft' THEN
        RAISE EXCEPTION 'lines of confirmed order cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER sales_order_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON sales_order_lines
    FOR EACH ROW EXECUTE FUNCTION sales_order_lines_guard();

CREATE OR REPLACE FUNCTION sales_orders_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status <> 'draft' THEN
            RAISE EXCEPTION 'confirmed order % cannot be deleted', OLD.id USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status = 'cancelled' THEN
        RAISE EXCEPTION 'cancelled order % cannot change', OLD.id USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.status <> 'draft' AND (
        NEW.customer_id IS DISTINCT FROM OLD.customer_id OR NEW.order_date IS DISTINCT FROM OLD.order_date
        OR NEW.language IS DISTINCT FROM OLD.language
        OR NEW.number IS DISTINCT FROM OLD.number OR NEW.year IS DISTINCT FROM OLD.year
        OR NEW.notes IS DISTINCT FROM OLD.notes OR NEW.status = 'draft'
    ) THEN
        RAISE EXCEPTION 'confirmed order % cannot be changed', OLD.id USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER sales_orders_guard
    BEFORE UPDATE OR DELETE ON sales_orders
    FOR EACH ROW EXECUTE FUNCTION sales_orders_guard();

-- A validated delivery note only moves to cancelled; its lines and those
-- of a cancelled one do not change.
CREATE OR REPLACE FUNCTION delivery_notes_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status <> 'draft' THEN
            RAISE EXCEPTION 'validated delivery note % cannot be deleted', OLD.id
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status = 'cancelled' THEN
        RAISE EXCEPTION 'cancelled delivery note % cannot change', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.status = 'validated' AND (
        NEW.status <> 'cancelled' OR NEW.warehouse_id IS DISTINCT FROM OLD.warehouse_id
        OR NEW.delivery_date IS DISTINCT FROM OLD.delivery_date
        OR NEW.number IS DISTINCT FROM OLD.number OR NEW.year IS DISTINCT FROM OLD.year
        OR NEW.notes IS DISTINCT FROM OLD.notes
    ) THEN
        RAISE EXCEPTION 'validated delivery note % can only be cancelled', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER delivery_notes_guard
    BEFORE UPDATE OR DELETE ON delivery_notes
    FOR EACH ROW EXECUTE FUNCTION delivery_notes_guard();

CREATE OR REPLACE FUNCTION delivery_note_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(20);
BEGIN
    SELECT status INTO parent_status FROM delivery_notes
        WHERE id = CASE WHEN TG_OP = 'DELETE' THEN OLD.delivery_note_id ELSE NEW.delivery_note_id END
        FOR SHARE;
    IF parent_status IS NOT NULL AND parent_status <> 'draft' THEN
        RAISE EXCEPTION 'lines of validated delivery note cannot change'
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER delivery_note_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON delivery_note_lines
    FOR EACH ROW EXECUTE FUNCTION delivery_note_lines_guard();

-- Per order line: ordered, delivered (validated delivery notes) and
-- invoiced (invoices, draft or final, minus final credit notes). A line
-- with a product is goods and is delivered; any other line is a service.
CREATE VIEW sales_order_line_quantities AS
SELECT l.id, l.sales_order_id, l.quantity,
       (l.product_id IS NOT NULL) AS is_goods,
       coalesce(d.delivered, 0)::numeric(15, 3) AS delivered,
       coalesce(i.invoiced, 0)::numeric(15, 3) AS invoiced
FROM sales_order_lines l
LEFT JOIN LATERAL (
    SELECT sum(dl.quantity) AS delivered
    FROM delivery_note_lines dl JOIN delivery_notes dn ON dn.id = dl.delivery_note_id
    WHERE dl.sales_order_line_id = l.id AND dn.status = 'validated'
) d ON TRUE
LEFT JOIN LATERAL (
    SELECT sum(CASE WHEN iv.kind = 'invoice' THEN il.quantity ELSE -il.quantity END) AS invoiced
    FROM invoice_lines il JOIN invoices iv ON iv.id = il.invoice_id
    WHERE il.sales_order_line_id = l.id AND (iv.kind = 'invoice' OR iv.status = 'final')
) i ON TRUE;

CREATE INDEX idx_sales_orders_customer ON sales_orders (customer_id);
CREATE INDEX idx_sales_orders_quote ON sales_orders (quote_id);
CREATE INDEX idx_sales_order_lines_order ON sales_order_lines (sales_order_id);
CREATE INDEX idx_invoices_sales_order ON invoices (sales_order_id);
CREATE INDEX idx_invoice_lines_sales_order_line ON invoice_lines (sales_order_line_id);
CREATE INDEX idx_delivery_notes_order ON delivery_notes (sales_order_id);
CREATE INDEX idx_delivery_notes_planned ON delivery_notes (planned_date) WHERE status = 'draft';
CREATE INDEX idx_delivery_note_lines_note ON delivery_note_lines (delivery_note_id);
CREATE INDEX idx_delivery_note_lines_order_line ON delivery_note_lines (sales_order_line_id);
