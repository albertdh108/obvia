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

-- Suppliers and purchase invoices (docs/purchases.md).

ALTER TABLE customers
    ADD COLUMN is_customer        boolean NOT NULL DEFAULT true,
    ADD COLUMN is_supplier        boolean NOT NULL DEFAULT false,
    ADD COLUMN iban               varchar(34),
    ADD COLUMN bic                varchar(11),
    ADD COLUMN expense_account_id uuid REFERENCES accounting_accounts (id);

ALTER TABLE invoicing_settings
    ADD COLUMN purchase_journal_id       uuid REFERENCES accounting_journals (id),
    ADD COLUMN payable_account_id        uuid REFERENCES accounting_accounts (id),
    ADD COLUMN deductible_vat_account_id uuid REFERENCES accounting_accounts (id);

CREATE TABLE purchase_invoices (
    id                   uuid PRIMARY KEY DEFAULT uuidv7(),
    kind                 varchar(20)  NOT NULL CHECK (kind IN ('invoice', 'credit_note')),
    number               integer,
    year                 integer,
    supplier_id          uuid         NOT NULL REFERENCES customers (id),
    supplier_number      varchar(100) NOT NULL CHECK (btrim(supplier_number) <> ''),
    invoice_date         date         NOT NULL,
    due_date             date         NOT NULL,
    reverse_charge       boolean      NOT NULL DEFAULT false,
    status               varchar(20)  NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'final')),
    credited_invoice_id  uuid REFERENCES purchase_invoices (id),
    supplier             jsonb,
    total_net            numeric(15, 2),
    total_vat            numeric(15, 2),
    total_deductible_vat numeric(15, 2),
    total                numeric(15, 2),
    journal_entry_id     uuid UNIQUE REFERENCES accounting_entries (id),
    notes                text         NOT NULL DEFAULT '',
    finalized_at         timestamptz,
    finalized_by_id      uuid REFERENCES users (id),
    created_by_id        uuid         NOT NULL REFERENCES users (id),
    created_at           timestamptz  NOT NULL DEFAULT now(),
    updated_at           timestamptz  NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    UNIQUE (supplier_id, kind, supplier_number),
    CHECK (due_date >= invoice_date),
    CHECK ((kind = 'credit_note') = (credited_invoice_id IS NOT NULL)),
    CHECK ((status = 'final') = (number IS NOT NULL)),
    CHECK ((status = 'final') = (year IS NOT NULL)),
    CHECK ((status = 'final') = (journal_entry_id IS NOT NULL)),
    CHECK ((status = 'final') = (finalized_at IS NOT NULL)),
    CHECK ((status = 'final') = (supplier IS NOT NULL)),
    CHECK ((status = 'final') = (total IS NOT NULL AND total_net IS NOT NULL
                                 AND total_vat IS NOT NULL AND total_deductible_vat IS NOT NULL))
);

CREATE TABLE purchase_invoice_lines (
    id                  uuid PRIMARY KEY DEFAULT uuidv7(),
    purchase_invoice_id uuid           NOT NULL REFERENCES purchase_invoices (id) ON DELETE CASCADE,
    line_no             integer        NOT NULL,
    description         varchar(500)   NOT NULL,
    quantity            numeric(15, 3) NOT NULL CHECK (quantity > 0),
    unit_price          numeric(15, 4) NOT NULL CHECK (unit_price >= 0),
    tax_id              uuid           NOT NULL REFERENCES taxes (id),
    vat_rate            numeric(5, 2),          -- copy of the tax rate (NULL: no rate applies)
    tax_label           varchar(255)   NOT NULL DEFAULT '',
    deductible_percent  numeric(5, 2)  NOT NULL DEFAULT 100 CHECK (deductible_percent BETWEEN 0 AND 100),
    expense_account_id  uuid           NOT NULL REFERENCES accounting_accounts (id),
    net                 numeric(15, 2) NOT NULL CHECK (net >= 0),
    UNIQUE (purchase_invoice_id, line_no)
);

CREATE TABLE purchase_invoice_attachments (
    id                  uuid PRIMARY KEY DEFAULT uuidv7(),
    purchase_invoice_id uuid         NOT NULL REFERENCES purchase_invoices (id) ON DELETE CASCADE,
    file_name           varchar(255) NOT NULL,
    content_type        varchar(100) NOT NULL,
    size                integer      NOT NULL CHECK (size > 0 AND size <= 10485760),
    sha256              char(64)     NOT NULL,
    data                bytea        NOT NULL,
    created_by_id       uuid         NOT NULL REFERENCES users (id),
    created_at          timestamptz  NOT NULL DEFAULT now()
);

-- A final purchase invoice never changes; the step to final needs lines, a
-- posted journal entry, a final credited invoice (credit notes) and keeps
-- the series of a year in date order.
CREATE OR REPLACE FUNCTION purchase_invoices_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'purchase invoices are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        IF NEW.kind = 'credit_note' THEN
            PERFORM 1 FROM purchase_invoices
                WHERE id = NEW.credited_invoice_id AND kind = 'invoice' AND status = 'final';
            IF NOT FOUND THEN
                RAISE EXCEPTION 'a purchase credit note credits a final purchase invoice'
                    USING ERRCODE = 'check_violation';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'final' THEN
        RAISE EXCEPTION 'final purchase invoice % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.status = 'final' THEN
        PERFORM 1 FROM purchase_invoice_lines WHERE purchase_invoice_id = NEW.id;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'purchase invoice % has no lines', NEW.id USING ERRCODE = 'check_violation';
        END IF;
        IF NEW.kind = 'credit_note' THEN
            PERFORM 1 FROM purchase_invoices
                WHERE id = NEW.credited_invoice_id AND kind = 'invoice' AND status = 'final' FOR SHARE;
            IF NOT FOUND THEN
                RAISE EXCEPTION 'purchase credit note % does not credit a final invoice', NEW.id
                    USING ERRCODE = 'check_violation';
            END IF;
        END IF;
        PERFORM 1 FROM accounting_entries WHERE id = NEW.journal_entry_id AND status = 'posted';
        IF NOT FOUND THEN
            RAISE EXCEPTION 'purchase invoice % needs a posted journal entry', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
        PERFORM 1 FROM purchase_invoices
            WHERE status = 'final' AND year = NEW.year AND id <> NEW.id
              AND ((number < NEW.number AND invoice_date > NEW.invoice_date)
                OR (number > NEW.number AND invoice_date < NEW.invoice_date));
        IF FOUND THEN
            RAISE EXCEPTION 'purchase invoice % breaks the date order of its series', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER purchase_invoices_guard
    BEFORE INSERT OR UPDATE OR DELETE ON purchase_invoices
    FOR EACH ROW EXECUTE FUNCTION purchase_invoices_guard();

-- Lines and attachments of a final purchase invoice do not change.
CREATE OR REPLACE FUNCTION purchase_invoice_children_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(20);
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        SELECT status INTO parent_status FROM purchase_invoices
            WHERE id = OLD.purchase_invoice_id FOR SHARE;
        IF parent_status = 'final' THEN
            RAISE EXCEPTION 'final purchase invoice % cannot change', OLD.purchase_invoice_id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        SELECT status INTO parent_status FROM purchase_invoices
            WHERE id = NEW.purchase_invoice_id FOR SHARE;
        IF parent_status = 'final' THEN
            RAISE EXCEPTION 'final purchase invoice % cannot change', NEW.purchase_invoice_id
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    RETURN OLD;
END;
$$;

CREATE TRIGGER purchase_invoice_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON purchase_invoice_lines
    FOR EACH ROW EXECUTE FUNCTION purchase_invoice_children_guard();

CREATE TRIGGER purchase_invoice_attachments_guard
    BEFORE INSERT OR UPDATE OR DELETE ON purchase_invoice_attachments
    FOR EACH ROW EXECUTE FUNCTION purchase_invoice_children_guard();

CREATE INDEX idx_purchase_invoices_supplier ON purchase_invoices (supplier_id);
CREATE INDEX idx_purchase_invoice_lines_invoice ON purchase_invoice_lines (purchase_invoice_id);
CREATE INDEX idx_purchase_invoice_attachments_invoice ON purchase_invoice_attachments (purchase_invoice_id);
