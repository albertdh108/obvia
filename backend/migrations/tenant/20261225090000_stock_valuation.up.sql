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

-- Stock valuation (docs/stock-valuation.md). The flow and the names follow
-- Odoo 18 (stock_account, stock_landed_costs, LGPL-3.0): valuation layers
-- per product, FIFO, average cost (AVCO) or standard price per product
-- category, automated (perpetual) or manual (periodic) valuation, landed
-- costs, the Stock Valuation report. Rebuilt here, not translated.
--
-- Nothing changes for a company until it sets a start date: only
-- movements from that date on get layers. Stock already on hand at the
-- start gets its value from the opening stock entry (explicit, no
-- automatic back-fill). No existing table changes.

CREATE TABLE stock_valuation_settings (
    id         boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- Movements dated on or after this day are valued; empty: valuation off.
    start_date date,
    -- The journal of the valuation entries (Odoo: "Inventory Valuation").
    journal_id uuid REFERENCES accounting_journals (id),
    updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO stock_valuation_settings DEFAULT VALUES;

-- Odoo's product category with its valuation properties.
CREATE TABLE stock_valuation_categories (
    id                uuid PRIMARY KEY      DEFAULT uuidv7(),
    name              varchar(255) NOT NULL,
    -- fifo, average (AVCO) or standard (standard price).
    cost_method       varchar(20)  NOT NULL DEFAULT 'fifo'
        CHECK (cost_method IN ('fifo', 'average', 'standard')),
    -- perpetual: Odoo "automated", every layer is booked; periodic: Odoo
    -- "manual", nothing is booked, a closing entry from the report.
    valuation         varchar(20)  NOT NULL DEFAULT 'periodic'
        CHECK (valuation IN ('perpetual', 'periodic')),
    stock_account_id  uuid REFERENCES accounting_accounts (id),
    input_account_id  uuid REFERENCES accounting_accounts (id),
    output_account_id uuid REFERENCES accounting_accounts (id),
    -- Products without a category of their own use the default one.
    is_default        boolean      NOT NULL DEFAULT false,
    created_by_id     uuid         NOT NULL REFERENCES users (id),
    created_at        timestamptz  NOT NULL DEFAULT now(),
    updated_at        timestamptz  NOT NULL DEFAULT now(),
    CHECK (valuation = 'periodic' OR (stock_account_id IS NOT NULL
        AND input_account_id IS NOT NULL AND output_account_id IS NOT NULL))
);
CREATE UNIQUE INDEX stock_valuation_categories_one_default
    ON stock_valuation_categories (is_default) WHERE is_default;
CREATE UNIQUE INDEX stock_valuation_categories_name ON stock_valuation_categories (lower(name));
CREATE TRIGGER update_updated_at_on_stock_valuation_categories_table
    BEFORE UPDATE ON stock_valuation_categories
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

-- The valuation data of a product: its category, its cost (Odoo
-- standard_price: set by hand for standard, computed for FIFO and AVCO),
-- weight and volume for landed costs. A row is made when needed.
CREATE TABLE stock_valuation_products (
    product_id  uuid PRIMARY KEY REFERENCES products (id),
    category_id uuid REFERENCES stock_valuation_categories (id),
    cost        numeric(15, 4) NOT NULL DEFAULT 0 CHECK (cost >= 0),
    weight      numeric(15, 4) NOT NULL DEFAULT 0 CHECK (weight >= 0),
    volume      numeric(15, 4) NOT NULL DEFAULT 0 CHECK (volume >= 0),
    updated_at  timestamptz    NOT NULL DEFAULT now()
);

-- Odoo's stock.valuation.layer. Incoming layers keep what is left of them
-- (remaining_qty, remaining_value) for FIFO; an outgoing layer has a
-- negative remaining_qty when it took more than the layers held (negative
-- stock in the valuation), corrected at the next receipt. Value-only
-- layers (quantity 0) adjust the layer in parent_id: price difference,
-- landed cost, correction of negative stock.
CREATE TABLE stock_valuation_layers (
    id              uuid PRIMARY KEY        DEFAULT uuidv7(),
    product_id      uuid           NOT NULL REFERENCES products (id),
    warehouse_id    uuid REFERENCES warehouses (id),
    movement_id     uuid REFERENCES inventory_movements (id),
    parent_id       uuid REFERENCES stock_valuation_layers (id),
    kind            varchar(20)    NOT NULL CHECK (kind IN
        ('in', 'out', 'return', 'opening', 'price_difference', 'landed_cost', 'negative_correction')),
    layer_date      date           NOT NULL,
    quantity        numeric(15, 2) NOT NULL,
    unit_cost       numeric(15, 4) NOT NULL DEFAULT 0,
    value           numeric(15, 2) NOT NULL,
    remaining_qty   numeric(15, 2) NOT NULL DEFAULT 0,
    remaining_value numeric(15, 2) NOT NULL DEFAULT 0,
    description     varchar(255)   NOT NULL DEFAULT '',
    -- Booked (perpetual categories): the entry; needs_entry and no entry
    -- yet: waiting for an open fiscal year.
    needs_entry     boolean        NOT NULL DEFAULT false,
    entry_id        uuid REFERENCES accounting_entries (id),
    -- Why the last attempt to post the entry failed (shown on the report);
    -- cleared when it is posted.
    entry_error     varchar(255),
    purchase_invoice_id uuid REFERENCES purchase_invoices (id),
    landed_cost_id  uuid,
    created_by_id   uuid           NOT NULL REFERENCES users (id),
    created_at      timestamptz    NOT NULL DEFAULT clock_timestamp(),
    CHECK ((kind IN ('price_difference', 'landed_cost', 'negative_correction')) = (quantity = 0
        AND parent_id IS NOT NULL)),
    CHECK (kind NOT IN ('in', 'return', 'opening') OR (quantity > 0 AND remaining_qty >= 0)),
    CHECK (kind <> 'out' OR (quantity < 0 AND remaining_qty <= 0))
);
CREATE INDEX stock_valuation_layers_product ON stock_valuation_layers (product_id, layer_date, created_at);
CREATE INDEX stock_valuation_layers_open ON stock_valuation_layers (product_id, layer_date, created_at)
    WHERE remaining_qty <> 0;
CREATE INDEX stock_valuation_layers_movement ON stock_valuation_layers (movement_id);
CREATE INDEX stock_valuation_layers_pending ON stock_valuation_layers (layer_date)
    WHERE needs_entry AND entry_id IS NULL;

-- The movements the valuation has seen (a transfer between warehouses
-- gets no layer, as in Odoo, but is seen).
CREATE TABLE stock_valuation_movements (
    movement_id uuid PRIMARY KEY REFERENCES inventory_movements (id),
    valued_at   timestamptz NOT NULL DEFAULT now()
);

-- Layers are history: never deleted, only their remaining quantity and
-- value and the entry change.
CREATE OR REPLACE FUNCTION stock_valuation_layers_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'valuation layers are not deleted' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.product_id <> OLD.product_id OR NEW.kind <> OLD.kind OR NEW.quantity <> OLD.quantity
        OR NEW.value <> OLD.value OR NEW.layer_date <> OLD.layer_date
        OR NEW.movement_id IS DISTINCT FROM OLD.movement_id
        OR NEW.parent_id IS DISTINCT FROM OLD.parent_id
        OR (OLD.entry_id IS NOT NULL AND NEW.entry_id IS DISTINCT FROM OLD.entry_id) THEN
        RAISE EXCEPTION 'a valuation layer does not change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER stock_valuation_layers_guard
    BEFORE UPDATE OR DELETE ON stock_valuation_layers
    FOR EACH ROW EXECUTE FUNCTION stock_valuation_layers_guard();

-- A valued movement is not deleted (its layer would lose its source).
CREATE OR REPLACE FUNCTION inventory_movements_valued_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF EXISTS (SELECT 1 FROM stock_valuation_movements WHERE movement_id = OLD.id) THEN
        RAISE EXCEPTION 'a valued stock movement is not deleted; book a correcting movement'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN OLD;
END;
$$;
CREATE TRIGGER inventory_movements_valued_guard
    BEFORE DELETE ON inventory_movements
    FOR EACH ROW EXECUTE FUNCTION inventory_movements_valued_guard();

-- Landed costs (Odoo stock.landed.cost): extra costs of receipts spread
-- over their layers.
CREATE TABLE landed_costs (
    id                  uuid PRIMARY KEY     DEFAULT uuidv7(),
    number              varchar(30),
    cost_date           date        NOT NULL,
    status              varchar(20) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'done', 'cancelled')),
    description         varchar(255) NOT NULL DEFAULT '',
    purchase_invoice_id uuid REFERENCES purchase_invoices (id),
    entry_id            uuid REFERENCES accounting_entries (id),
    validated_at        timestamptz,
    validated_by_id     uuid REFERENCES users (id),
    created_by_id       uuid        NOT NULL REFERENCES users (id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    UNIQUE (number),
    CHECK ((status = 'done') = (validated_at IS NOT NULL AND number IS NOT NULL))
);
CREATE TRIGGER update_updated_at_on_landed_costs_table
    BEFORE UPDATE ON landed_costs
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();
ALTER TABLE stock_valuation_layers
    ADD CONSTRAINT stock_valuation_layers_landed_cost_fkey
    FOREIGN KEY (landed_cost_id) REFERENCES landed_costs (id);

CREATE TABLE landed_cost_lines (
    id             uuid PRIMARY KEY        DEFAULT uuidv7(),
    landed_cost_id uuid           NOT NULL REFERENCES landed_costs (id) ON DELETE CASCADE,
    line_no        integer        NOT NULL,
    description    varchar(255)   NOT NULL,
    -- Negative: a correction of a validated landed cost (as in Odoo).
    amount         numeric(15, 2) NOT NULL CHECK (amount <> 0),
    split_method   varchar(20)    NOT NULL DEFAULT 'equal'
        CHECK (split_method IN ('equal', 'by_quantity', 'by_current_cost', 'by_weight', 'by_volume')),
    -- Where the cost was booked (the vendor bill line); credited when the
    -- landed cost is validated. Empty: the stock input account.
    account_id     uuid REFERENCES accounting_accounts (id),
    UNIQUE (landed_cost_id, line_no)
);

-- The receipts (incoming movements) the costs go to.
CREATE TABLE landed_cost_receipts (
    landed_cost_id uuid NOT NULL REFERENCES landed_costs (id) ON DELETE CASCADE,
    movement_id    uuid NOT NULL REFERENCES inventory_movements (id),
    PRIMARY KEY (landed_cost_id, movement_id)
);

-- Odoo's valuation adjustment lines: the share of each cost line per
-- receipt, kept once validated.
CREATE TABLE landed_cost_adjustments (
    id               uuid PRIMARY KEY        DEFAULT uuidv7(),
    landed_cost_id   uuid           NOT NULL REFERENCES landed_costs (id) ON DELETE CASCADE,
    cost_line_id     uuid           NOT NULL REFERENCES landed_cost_lines (id) ON DELETE CASCADE,
    movement_id      uuid           NOT NULL REFERENCES inventory_movements (id),
    product_id       uuid           NOT NULL REFERENCES products (id),
    quantity         numeric(15, 2) NOT NULL,
    weight           numeric(15, 4) NOT NULL DEFAULT 0,
    volume           numeric(15, 4) NOT NULL DEFAULT 0,
    former_cost      numeric(15, 2) NOT NULL,
    additional_cost  numeric(15, 2) NOT NULL
);

-- The closing entries of a periodic valuation (stock variation), one per
-- date.
CREATE TABLE stock_valuation_closings (
    id            uuid PRIMARY KEY        DEFAULT uuidv7(),
    closing_date  date           NOT NULL UNIQUE,
    stock_value   numeric(15, 2) NOT NULL,
    booked_before numeric(15, 2) NOT NULL,
    entry_id      uuid REFERENCES accounting_entries (id),
    created_by_id uuid           NOT NULL REFERENCES users (id),
    created_at    timestamptz    NOT NULL DEFAULT now()
);

-- A movement the valuation could not value (e.g. a receipt priced in
-- another currency than the company's). Tried again at every run; the
-- later movements of the product wait (the order matters for FIFO).
CREATE TABLE stock_valuation_failures (
    movement_id uuid PRIMARY KEY REFERENCES inventory_movements (id) ON DELETE CASCADE,
    product_id  uuid         NOT NULL REFERENCES products (id),
    error       varchar(255) NOT NULL,
    failed_at   timestamptz  NOT NULL DEFAULT now()
);

-- The valuation entries carry no VAT: like the year-end entries they keep
-- their date in a closed VAT period (Odoo's tax lock date only stops
-- entries with taxes); an open fiscal year is still needed. Their kind
-- lets the VAT lock through: stock_valuation (a layer, a price difference,
-- a landed cost), stock_closing (the periodic closing).
ALTER TABLE accounting_entries DROP CONSTRAINT accounting_entries_kind_check;
ALTER TABLE accounting_entries ADD CONSTRAINT accounting_entries_kind_check
    CHECK (kind IN ('allocation', 'opening', 'opening_balance', 'stock_closing', 'stock_valuation'));
