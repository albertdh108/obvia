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

-- Purchase orders, receipts and the three-way match of vendor bills
-- (docs/purchase-orders.md). The flow follows Odoo 18 Purchase
-- (purchase, purchase_stock): request for quotation, purchase order,
-- receipts with backorders and returns, bills on ordered or received
-- quantities.

-- One row: the purchase settings of the company (Odoo: Purchase >
-- Configuration > Settings).
CREATE TABLE purchase_settings (
    id                      boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- Bill control of goods: received (Odoo's default for storable
    -- products) or ordered quantities. Services are billed as ordered.
    bill_policy             varchar(10)   NOT NULL DEFAULT 'received'
                            CHECK (bill_policy IN ('received', 'ordered')),
    -- Lock confirmed orders (Odoo po_lock = 'lock').
    lock_confirmed          boolean       NOT NULL DEFAULT false,
    -- Order approval (Odoo po_double_validation = 'two_step'): orders of
    -- at least this amount (excl. VAT) wait for a user with approve.
    approval_enabled        boolean       NOT NULL DEFAULT false,
    approval_amount         numeric(15, 2) NOT NULL DEFAULT 0 CHECK (approval_amount >= 0),
    -- Three-way match: a bill price that differs more than this from the
    -- order price is a warning, or blocks making the bill final.
    price_tolerance_percent numeric(5, 2) NOT NULL DEFAULT 2 CHECK (price_tolerance_percent BETWEEN 0 AND 100),
    price_tolerance_block   boolean       NOT NULL DEFAULT false,
    -- The expense account of bill lines when the supplier has none.
    expense_account_id      uuid REFERENCES accounting_accounts (id),
    updated_at              timestamptz   NOT NULL DEFAULT now()
);
INSERT INTO purchase_settings DEFAULT VALUES;

CREATE TABLE purchase_orders (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    -- The number is given when the request for quotation is made, as in
    -- Odoo (P2027/00001); it is not an accounting document.
    number           integer      NOT NULL,
    year             integer      NOT NULL,
    supplier_id      uuid         NOT NULL REFERENCES customers (id),
    order_date       date         NOT NULL,
    -- Expected arrival (Odoo date_planned), the default of the lines.
    planned_date     date         NOT NULL,
    vendor_reference varchar(100) NOT NULL DEFAULT '',
    payment_days     integer CHECK (payment_days BETWEEN 0 AND 365),
    currency_code    varchar(3)   NOT NULL REFERENCES currencies (code),
    language         varchar(2)   NOT NULL CHECK (language IN ('hu', 'en', 'nl', 'fr')),
    warehouse_id     uuid REFERENCES warehouses (id),
    -- Odoo's states: draft (RFQ), sent (RFQ Sent), to_approve,
    -- purchase (Purchase Order), done (Locked), cancel.
    status           varchar(20)  NOT NULL DEFAULT 'draft'
                     CHECK (status IN ('draft', 'sent', 'to_approve', 'purchase', 'done', 'cancel')),
    notes            text         NOT NULL DEFAULT '',
    confirmed_at     timestamptz,
    approved_by_id   uuid REFERENCES users (id),
    created_by_id    uuid         NOT NULL REFERENCES users (id),
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK (planned_date >= order_date),
    CHECK ((status IN ('purchase', 'done')) <= (confirmed_at IS NOT NULL))
);

CREATE TABLE purchase_order_lines (
    id                uuid PRIMARY KEY DEFAULT uuidv7(),
    purchase_order_id uuid           NOT NULL REFERENCES purchase_orders (id) ON DELETE CASCADE,
    line_no           integer        NOT NULL,
    product_id        uuid REFERENCES products (id),
    description       varchar(500)   NOT NULL,
    quantity          numeric(15, 3) NOT NULL CHECK (quantity > 0),
    unit_price        numeric(15, 4) NOT NULL CHECK (unit_price >= 0),
    discount_percent  numeric(5, 2)  NOT NULL DEFAULT 0 CHECK (discount_percent BETWEEN 0 AND 100),
    tax_id            uuid           NOT NULL REFERENCES taxes (id),
    vat_rate          numeric(5, 2),
    tax_label         varchar(255)   NOT NULL DEFAULT '',
    net               numeric(15, 2) NOT NULL CHECK (net >= 0),
    planned_date      date           NOT NULL,
    -- Bill control of the line (Odoo product purchase_method): received
    -- or ordered; a line without a product is always ordered.
    bill_policy       varchar(10)    NOT NULL CHECK (bill_policy IN ('received', 'ordered')),
    UNIQUE (purchase_order_id, line_no),
    CHECK (product_id IS NOT NULL OR bill_policy = 'ordered'),
    -- Goods are received in hundredths (stock movements).
    CHECK (product_id IS NULL OR quantity = round(quantity, 2))
);

-- Vendor pricelists (Odoo product.supplierinfo).
CREATE TABLE purchase_supplier_prices (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    supplier_id      uuid           NOT NULL REFERENCES customers (id),
    product_id       uuid           NOT NULL REFERENCES products (id),
    vendor_code      varchar(100)   NOT NULL DEFAULT '',
    vendor_name      varchar(255)   NOT NULL DEFAULT '',
    min_qty          numeric(15, 3) NOT NULL DEFAULT 0 CHECK (min_qty >= 0),
    price            numeric(15, 4) NOT NULL CHECK (price >= 0),
    discount_percent numeric(5, 2)  NOT NULL DEFAULT 0 CHECK (discount_percent BETWEEN 0 AND 100),
    currency_code    varchar(3)     NOT NULL REFERENCES currencies (code),
    date_start       date,
    date_end         date,
    delay_days       integer        NOT NULL DEFAULT 0 CHECK (delay_days BETWEEN 0 AND 3650),
    sequence         integer        NOT NULL DEFAULT 1,
    created_by_id    uuid           NOT NULL REFERENCES users (id),
    created_at       timestamptz    NOT NULL DEFAULT now(),
    updated_at       timestamptz    NOT NULL DEFAULT now(),
    CHECK (date_end IS NULL OR date_start IS NULL OR date_end >= date_start)
);

-- Receipts (Odoo: incoming transfers) and returns to the vendor.
CREATE TABLE purchase_receipts (
    id                uuid PRIMARY KEY DEFAULT uuidv7(),
    kind              varchar(10) NOT NULL DEFAULT 'receipt' CHECK (kind IN ('receipt', 'return')),
    number            integer,
    year              integer,
    purchase_order_id uuid        NOT NULL REFERENCES purchase_orders (id),
    -- A return: the receipt it sends goods back from.
    origin_id         uuid REFERENCES purchase_receipts (id),
    warehouse_id      uuid REFERENCES warehouses (id),
    planned_date      date        NOT NULL,
    -- The day it was validated (Odoo date_done); planned until then.
    done_date         date        NOT NULL,
    status            varchar(10) NOT NULL DEFAULT 'ready' CHECK (status IN ('ready', 'done')),
    notes             text        NOT NULL DEFAULT '',
    validated_at      timestamptz,
    validated_by_id   uuid REFERENCES users (id),
    created_by_id     uuid        NOT NULL REFERENCES users (id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    UNIQUE (kind, year, number),
    CHECK ((number IS NULL) = (year IS NULL)),
    CHECK ((status = 'ready') = (number IS NULL)),
    CHECK ((status = 'ready') = (validated_at IS NULL)),
    CHECK (status = 'ready' OR warehouse_id IS NOT NULL),
    CHECK ((kind = 'return') = (origin_id IS NOT NULL))
);

CREATE TABLE purchase_receipt_lines (
    id                     uuid PRIMARY KEY DEFAULT uuidv7(),
    receipt_id             uuid           NOT NULL REFERENCES purchase_receipts (id) ON DELETE CASCADE,
    purchase_order_line_id uuid           NOT NULL REFERENCES purchase_order_lines (id),
    -- A return line: the receipt line it sends back.
    origin_line_id         uuid REFERENCES purchase_receipt_lines (id),
    line_no                integer        NOT NULL,
    product_id             uuid           NOT NULL REFERENCES products (id),
    description            varchar(500)   NOT NULL,
    quantity               numeric(15, 2) NOT NULL CHECK (quantity >= 0),
    -- The stock movement of the validated line.
    movement_id            uuid REFERENCES inventory_movements (id),
    UNIQUE (receipt_id, line_no),
    UNIQUE NULLS NOT DISTINCT (receipt_id, purchase_order_line_id, origin_line_id)
);

-- A bill made from or linked to an order, and per bill line the order
-- line it bills; a credit note of such a bill keeps both.
ALTER TABLE purchase_invoices ADD COLUMN purchase_order_id uuid REFERENCES purchase_orders (id);
ALTER TABLE purchase_invoice_lines ADD COLUMN purchase_order_line_id uuid REFERENCES purchase_order_lines (id);

-- The price difference of a bill line against a receipt layer (Odoo
-- purchase_stock _apply_price_difference): how much of the layer the bill
-- line covers, and the value booked on the layer (in stock) and to the
-- stock output (already out). One row per bill line and layer. A final
-- credit note of the bill releases what it credits: a row of the credit
-- note line with a negative quantity that reverses (part of) a row of the
-- bill, so the layer can be matched again by a corrected bill.
CREATE TABLE purchase_price_differences (
    id                       uuid PRIMARY KEY DEFAULT uuidv7(),
    purchase_invoice_line_id uuid           NOT NULL REFERENCES purchase_invoice_lines (id),
    layer_id                 uuid           NOT NULL REFERENCES stock_valuation_layers (id),
    quantity                 numeric(15, 3) NOT NULL,
    billed_unit_cost         numeric(15, 4) NOT NULL,
    value_in_stock           numeric(15, 2) NOT NULL DEFAULT 0,
    value_out                numeric(15, 2) NOT NULL DEFAULT 0,
    difference_layer_id      uuid REFERENCES stock_valuation_layers (id),
    reverses_id              uuid REFERENCES purchase_price_differences (id),
    created_at               timestamptz    NOT NULL DEFAULT now(),
    CHECK (CASE WHEN reverses_id IS NULL THEN quantity > 0 ELSE quantity < 0 END),
    UNIQUE NULLS NOT DISTINCT (purchase_invoice_line_id, layer_id, reverses_id)
);
CREATE INDEX purchase_price_differences_layer ON purchase_price_differences (layer_id);

-- A price difference that could not be booked (no open fiscal year, an
-- account missing): shown on the bill and in Te doen, tried again by the
-- job, gone once booked.
CREATE TABLE purchase_price_difference_failures (
    purchase_invoice_line_id uuid PRIMARY KEY REFERENCES purchase_invoice_lines (id) ON DELETE CASCADE,
    error                    varchar(255) NOT NULL,
    failed_at                timestamptz  NOT NULL DEFAULT now()
);

-- A bill line that can match no more (its order line expects no receipt
-- and every layer of it is covered): left out of the job until a receipt
-- of the order line is validated or a credit note releases a layer.
CREATE TABLE purchase_price_match_closed (
    purchase_invoice_line_id uuid PRIMARY KEY REFERENCES purchase_invoice_lines (id) ON DELETE CASCADE,
    purchase_order_line_id   uuid NOT NULL REFERENCES purchase_order_lines (id) ON DELETE CASCADE
);

-- The unit cost of a receipt comes from the order line, with up to four
-- decimals (it was two).
ALTER TABLE inventory_movements DROP COLUMN total_price;
ALTER TABLE inventory_movements ALTER COLUMN unit_price TYPE numeric(15, 4);
ALTER TABLE inventory_movements ADD COLUMN total_price numeric(15, 2) GENERATED ALWAYS AS (
    CASE WHEN unit_price IS NOT NULL THEN round(unit_price * abs(quantity), 2) END) STORED;

-- Lines of an order that is no longer a request for quotation do not
-- change; such an order is not deleted unless cancelled without receipts
-- and bills (checked by the server).
CREATE OR REPLACE FUNCTION purchase_order_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(20);
BEGIN
    SELECT status INTO parent_status FROM purchase_orders
        WHERE id = CASE WHEN TG_OP = 'DELETE' THEN OLD.purchase_order_id ELSE NEW.purchase_order_id END
        FOR SHARE;
    IF parent_status IS NOT NULL AND parent_status NOT IN ('draft', 'sent', 'cancel') THEN
        RAISE EXCEPTION 'lines of a confirmed purchase order cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER purchase_order_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON purchase_order_lines
    FOR EACH ROW EXECUTE FUNCTION purchase_order_lines_guard();

CREATE OR REPLACE FUNCTION purchase_orders_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status NOT IN ('draft', 'sent', 'cancel') THEN
            RAISE EXCEPTION 'confirmed purchase order % cannot be deleted', OLD.id USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status IN ('purchase', 'done') AND (
        NEW.supplier_id IS DISTINCT FROM OLD.supplier_id OR NEW.order_date IS DISTINCT FROM OLD.order_date
        OR NEW.currency_code IS DISTINCT FROM OLD.currency_code
        OR NEW.number IS DISTINCT FROM OLD.number OR NEW.year IS DISTINCT FROM OLD.year
        OR NEW.status NOT IN ('purchase', 'done', 'cancel')
    ) THEN
        RAISE EXCEPTION 'confirmed purchase order % cannot be changed', OLD.id USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER purchase_orders_guard
    BEFORE UPDATE OR DELETE ON purchase_orders
    FOR EACH ROW EXECUTE FUNCTION purchase_orders_guard();

-- A validated receipt or return never changes (Odoo: a done transfer is
-- corrected with a return); its lines neither.
CREATE OR REPLACE FUNCTION purchase_receipts_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status <> 'ready' THEN
            RAISE EXCEPTION 'validated receipt % cannot be deleted', OLD.id USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status = 'done' THEN
        RAISE EXCEPTION 'validated receipt % cannot change', OLD.id USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER purchase_receipts_guard
    BEFORE UPDATE OR DELETE ON purchase_receipts
    FOR EACH ROW EXECUTE FUNCTION purchase_receipts_guard();

CREATE OR REPLACE FUNCTION purchase_receipt_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(10);
BEGIN
    SELECT status INTO parent_status FROM purchase_receipts
        WHERE id = CASE WHEN TG_OP = 'DELETE' THEN OLD.receipt_id ELSE NEW.receipt_id END
        FOR SHARE;
    IF parent_status = 'done' THEN
        RAISE EXCEPTION 'lines of a validated receipt cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER purchase_receipt_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON purchase_receipt_lines
    FOR EACH ROW EXECUTE FUNCTION purchase_receipt_lines_guard();

-- Per order line: ordered, received (validated receipts minus validated
-- returns) and billed (bills, draft or final, minus final credit notes),
-- as Odoo's qty_received and qty_invoiced.
CREATE VIEW purchase_order_line_quantities AS
SELECT l.id, l.purchase_order_id, l.quantity, l.bill_policy,
       (l.product_id IS NOT NULL) AS is_goods,
       coalesce(r.received, 0)::numeric(15, 3) AS received,
       coalesce(b.billed, 0)::numeric(15, 3) AS billed
FROM purchase_order_lines l
LEFT JOIN LATERAL (
    SELECT sum(CASE WHEN pr.kind = 'receipt' THEN rl.quantity ELSE -rl.quantity END) AS received
    FROM purchase_receipt_lines rl JOIN purchase_receipts pr ON pr.id = rl.receipt_id
    WHERE rl.purchase_order_line_id = l.id AND pr.status = 'done'
) r ON TRUE
LEFT JOIN LATERAL (
    SELECT sum(CASE WHEN pi.kind = 'invoice' THEN il.quantity ELSE -il.quantity END) AS billed
    FROM purchase_invoice_lines il JOIN purchase_invoices pi ON pi.id = il.purchase_invoice_id
    WHERE il.purchase_order_line_id = l.id AND (pi.kind = 'invoice' OR pi.status = 'final')
) b ON TRUE;

CREATE INDEX idx_purchase_orders_supplier ON purchase_orders (supplier_id);
CREATE INDEX idx_purchase_order_lines_order ON purchase_order_lines (purchase_order_id);
CREATE INDEX idx_purchase_supplier_prices_product ON purchase_supplier_prices (product_id, supplier_id);
CREATE INDEX idx_purchase_receipts_order ON purchase_receipts (purchase_order_id);
CREATE INDEX idx_purchase_receipts_planned ON purchase_receipts (planned_date) WHERE status = 'ready';
CREATE INDEX idx_purchase_receipt_lines_receipt ON purchase_receipt_lines (receipt_id);
CREATE INDEX idx_purchase_receipt_lines_order_line ON purchase_receipt_lines (purchase_order_line_id);
CREATE INDEX idx_purchase_receipt_lines_movement ON purchase_receipt_lines (movement_id);
CREATE INDEX idx_purchase_invoices_purchase_order ON purchase_invoices (purchase_order_id);
CREATE INDEX idx_purchase_invoice_lines_order_line ON purchase_invoice_lines (purchase_order_line_id);
CREATE INDEX idx_purchase_price_differences_layer ON purchase_price_differences (layer_id);

-- Apps per company (ADR 0017): every company gets the module, active,
-- as every module before it (owner, 24 Dec 2026).
INSERT INTO company_modules (module, active) VALUES ('purchase_orders', true)
    ON CONFLICT (module) DO NOTHING;
