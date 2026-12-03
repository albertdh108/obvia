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

-- Quotes, invoices and credit notes. See docs/invoicing.md.

CREATE TABLE invoicing_settings (
    id                    uuid PRIMARY KEY DEFAULT uuidv7(),
    payment_days          integer     NOT NULL DEFAULT 30 CHECK (payment_days BETWEEN 0 AND 365),
    quote_validity_days   integer     NOT NULL DEFAULT 30 CHECK (quote_validity_days BETWEEN 1 AND 365),
    language              varchar(2)  NOT NULL DEFAULT 'nl' CHECK (language IN ('hu', 'en', 'nl', 'fr')),
    sales_journal_id      uuid REFERENCES accounting_journals (id),
    receivable_account_id uuid REFERENCES accounting_accounts (id),
    revenue_account_id    uuid REFERENCES accounting_accounts (id),
    vat_account_id        uuid REFERENCES accounting_accounts (id),
    iban                  varchar(34),
    bic                   varchar(11),
    updated_at            timestamptz NOT NULL DEFAULT now()
);

INSERT INTO invoicing_settings DEFAULT VALUES;

ALTER TABLE customers ADD COLUMN language varchar(2) CHECK (language IN ('hu', 'en', 'nl', 'fr'));
ALTER TABLE customers ADD COLUMN payment_days integer CHECK (payment_days BETWEEN 0 AND 365);
ALTER TABLE products ADD COLUMN sale_price numeric(15, 4) CHECK (sale_price >= 0);
ALTER TABLE products ADD COLUMN default_tax_id uuid REFERENCES taxes (id);
ALTER TABLE products ADD COLUMN revenue_account_id uuid REFERENCES accounting_accounts (id);
ALTER TABLE taxes ADD COLUMN account_id uuid REFERENCES accounting_accounts (id);

CREATE TABLE quotes (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    number        integer,
    year          integer,
    customer_id   uuid        NOT NULL REFERENCES customers (id),
    quote_date    date        NOT NULL,
    valid_until   date        NOT NULL,
    language      varchar(2)  NOT NULL CHECK (language IN ('hu', 'en', 'nl', 'fr')),
    status        varchar(20) NOT NULL DEFAULT 'draft'
                  CHECK (status IN ('draft', 'issued', 'accepted', 'rejected', 'invoiced')),
    notes         text        NOT NULL DEFAULT '',
    created_by_id uuid        NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK (valid_until >= quote_date),
    CHECK ((status = 'draft') = (number IS NULL)),
    CHECK ((number IS NULL) = (year IS NULL))
);

CREATE TABLE invoices (
    id                   uuid PRIMARY KEY DEFAULT uuidv7(),
    kind                 varchar(20) NOT NULL CHECK (kind IN ('invoice', 'credit_note')),
    number               integer,
    year                 integer,
    customer_id          uuid        NOT NULL REFERENCES customers (id),
    invoice_date         date        NOT NULL,
    due_date             date        NOT NULL,
    language             varchar(2)  NOT NULL CHECK (language IN ('hu', 'en', 'nl', 'fr')),
    status               varchar(20) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'final')),
    credited_invoice_id  uuid REFERENCES invoices (id),
    quote_id             uuid REFERENCES quotes (id),
    structured_reference varchar(20),
    seller               jsonb,
    customer             jsonb,
    total_net            numeric(15, 2),
    total_vat            numeric(15, 2),
    total                numeric(15, 2),
    journal_entry_id     uuid UNIQUE REFERENCES accounting_entries (id),
    notes                text        NOT NULL DEFAULT '',
    finalized_at         timestamptz,
    finalized_by_id      uuid REFERENCES users (id),
    created_by_id        uuid        NOT NULL REFERENCES users (id),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK (due_date >= invoice_date),
    CHECK ((kind = 'credit_note') = (credited_invoice_id IS NOT NULL)),
    CHECK ((status = 'final') = (number IS NOT NULL)),
    CHECK ((status = 'final') = (year IS NOT NULL)),
    CHECK ((status = 'final') = (journal_entry_id IS NOT NULL)),
    CHECK ((status = 'final') = (finalized_at IS NOT NULL)),
    CHECK ((status = 'final') = (structured_reference IS NOT NULL)),
    CHECK ((status = 'final') = (total IS NOT NULL AND total_net IS NOT NULL AND total_vat IS NOT NULL)),
    CHECK ((status = 'final') = (seller IS NOT NULL AND customer IS NOT NULL))
);

CREATE TABLE quote_lines (
    id             uuid PRIMARY KEY DEFAULT uuidv7(),
    quote_id       uuid           NOT NULL REFERENCES quotes (id) ON DELETE CASCADE,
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
    UNIQUE (quote_id, line_no),
    CHECK (discount_type <> 'percent' OR discount_value <= 100),
    CHECK (discount_type <> 'none' OR discount_value = 0)
);

CREATE TABLE invoice_lines (
    id             uuid PRIMARY KEY DEFAULT uuidv7(),
    invoice_id     uuid           NOT NULL REFERENCES invoices (id) ON DELETE CASCADE,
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
    UNIQUE (invoice_id, line_no),
    CHECK (discount_type <> 'percent' OR discount_value <= 100),
    CHECK (discount_type <> 'none' OR discount_value = 0)
);

-- A final invoice or credit note never changes: only the step from draft to
-- final is allowed, and that step needs lines and, for a credit note, a
-- final credited invoice.
CREATE OR REPLACE FUNCTION invoices_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'invoices are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'final' THEN
        RAISE EXCEPTION 'final invoice % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.status = 'final' THEN
        PERFORM 1 FROM invoice_lines WHERE invoice_id = NEW.id;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'invoice % has no lines', NEW.id USING ERRCODE = 'check_violation';
        END IF;
        IF NEW.kind = 'credit_note' THEN
            PERFORM 1 FROM invoices WHERE id = NEW.credited_invoice_id AND status = 'final' FOR SHARE;
            IF NOT FOUND THEN
                RAISE EXCEPTION 'credit note % credits an invoice that is not final', NEW.id
                    USING ERRCODE = 'check_violation';
            END IF;
        END IF;
        PERFORM 1 FROM accounting_entries WHERE id = NEW.journal_entry_id AND status = 'posted';
        IF NOT FOUND THEN
            RAISE EXCEPTION 'invoice % needs a posted journal entry', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER invoices_guard
    BEFORE INSERT OR UPDATE OR DELETE ON invoices
    FOR EACH ROW EXECUTE FUNCTION invoices_guard();

CREATE OR REPLACE FUNCTION invoice_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(20);
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        SELECT status INTO parent_status FROM invoices WHERE id = OLD.invoice_id FOR SHARE;
        IF parent_status = 'final' THEN
            RAISE EXCEPTION 'lines of final invoice % cannot change', OLD.invoice_id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        SELECT status INTO parent_status FROM invoices WHERE id = NEW.invoice_id FOR SHARE;
        IF parent_status = 'final' THEN
            RAISE EXCEPTION 'lines of final invoice % cannot change', NEW.invoice_id
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    RETURN OLD;
END;
$$;

CREATE TRIGGER invoice_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON invoice_lines
    FOR EACH ROW EXECUTE FUNCTION invoice_lines_guard();

-- Lines of an issued quote do not change either (the quote can still move
-- from issued to accepted, rejected or invoiced).
CREATE OR REPLACE FUNCTION quote_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    parent_status varchar(20);
BEGIN
    SELECT status INTO parent_status FROM quotes
        WHERE id = CASE WHEN TG_OP = 'DELETE' THEN OLD.quote_id ELSE NEW.quote_id END FOR SHARE;
    IF parent_status IS NOT NULL AND parent_status <> 'draft' THEN
        RAISE EXCEPTION 'lines of issued quote cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER quote_lines_guard
    BEFORE INSERT OR UPDATE OR DELETE ON quote_lines
    FOR EACH ROW EXECUTE FUNCTION quote_lines_guard();

CREATE OR REPLACE FUNCTION quotes_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status <> 'draft' THEN
            RAISE EXCEPTION 'issued quote % cannot be deleted', OLD.id USING ERRCODE = 'check_violation';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status <> 'draft' AND (
        NEW.customer_id IS DISTINCT FROM OLD.customer_id OR NEW.quote_date IS DISTINCT FROM OLD.quote_date
        OR NEW.valid_until IS DISTINCT FROM OLD.valid_until OR NEW.language IS DISTINCT FROM OLD.language
        OR NEW.number IS DISTINCT FROM OLD.number OR NEW.year IS DISTINCT FROM OLD.year
        OR NEW.notes IS DISTINCT FROM OLD.notes OR NEW.status = 'draft'
    ) THEN
        RAISE EXCEPTION 'issued quote % cannot be changed', OLD.id USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER quotes_guard
    BEFORE UPDATE OR DELETE ON quotes
    FOR EACH ROW EXECUTE FUNCTION quotes_guard();

CREATE INDEX idx_invoices_customer ON invoices (customer_id);
CREATE INDEX idx_quotes_customer ON quotes (customer_id);
CREATE INDEX idx_invoice_lines_invoice ON invoice_lines (invoice_id);
CREATE INDEX idx_quote_lines_quote ON quote_lines (quote_id);
