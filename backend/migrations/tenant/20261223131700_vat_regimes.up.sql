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

-- Special VAT regimes (docs/vat-regimes.md): the supply kinds of the
-- co-contractor regime and the margin scheme, the purchase price of a
-- margin-scheme line, the import VAT deferral setting and the customs
-- declarations of imports.

ALTER TABLE taxes DROP CONSTRAINT IF EXISTS taxes_supply_kind_check;
ALTER TABLE taxes ADD CONSTRAINT taxes_supply_kind_check
    CHECK (supply_kind IN ('goods', 'services', 'triangular', 'exempt_other',
                           'immovable_works', 'margin'));

-- The purchase price per unit of the goods of a line under the margin
-- scheme (art. 58 §4 WBTW); NULL on other lines.
ALTER TABLE quote_lines ADD COLUMN purchase_price numeric(15, 4) CHECK (purchase_price >= 0);
ALTER TABLE sales_order_lines ADD COLUMN purchase_price numeric(15, 4) CHECK (purchase_price >= 0);
ALTER TABLE invoice_lines ADD COLUMN purchase_price numeric(15, 4) CHECK (purchase_price >= 0);

-- The company may reverse-charge the import VAT on its periodic return
-- (licence ET 14.000, art. 5 §3 KB nr. 7) instead of paying it to customs.
ALTER TABLE invoicing_settings
    ADD COLUMN import_vat_deferral boolean NOT NULL DEFAULT false;

-- The customs declaration of an import from outside the EU, with the import
-- VAT as on the declaration. Final: posted (deductible VAT against the VAT
-- due, or against the party that paid it to customs) and never changed.
CREATE TABLE import_declarations (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    document_number  varchar(100)   NOT NULL CHECK (btrim(document_number) <> ''),
    declaration_date date           NOT NULL,
    supplier_id      uuid REFERENCES customers (id),
    paid_to_id       uuid REFERENCES customers (id),
    deferred         boolean        NOT NULL DEFAULT false,
    customs_value    numeric(15, 2) NOT NULL DEFAULT 0 CHECK (customs_value >= 0),
    duties           numeric(15, 2) NOT NULL DEFAULT 0 CHECK (duties >= 0),
    other_costs      numeric(15, 2) NOT NULL DEFAULT 0 CHECK (other_costs >= 0),
    vat_base         numeric(15, 2) NOT NULL DEFAULT 0 CHECK (vat_base >= 0),
    vat_amount       numeric(15, 2) NOT NULL DEFAULT 0 CHECK (vat_amount >= 0),
    notes            text           NOT NULL DEFAULT '',
    status           varchar(20)    NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'final')),
    journal_entry_id uuid UNIQUE REFERENCES accounting_entries (id),
    finalized_at     timestamptz,
    finalized_by_id  uuid REFERENCES users (id),
    created_by_id    uuid           NOT NULL REFERENCES users (id),
    created_at       timestamptz    NOT NULL DEFAULT now(),
    updated_at       timestamptz    NOT NULL DEFAULT now(),
    CHECK ((status = 'final') = (journal_entry_id IS NOT NULL)),
    CHECK ((status = 'final') = (finalized_at IS NOT NULL)),
    CHECK (status = 'draft' OR deferred OR paid_to_id IS NOT NULL)
);

CREATE TABLE import_declaration_purchase_invoices (
    import_declaration_id uuid NOT NULL REFERENCES import_declarations (id) ON DELETE CASCADE,
    purchase_invoice_id   uuid NOT NULL REFERENCES purchase_invoices (id),
    PRIMARY KEY (import_declaration_id, purchase_invoice_id)
);
CREATE INDEX import_declaration_purchase_invoices_invoice
    ON import_declaration_purchase_invoices (purchase_invoice_id);

-- A final declaration and its links never change; the step to final needs
-- a posted journal entry.
CREATE OR REPLACE FUNCTION import_declarations_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'import declarations are created as drafts' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'final' THEN
        RAISE EXCEPTION 'final import declaration % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.status = 'final' THEN
        PERFORM 1 FROM accounting_entries WHERE id = NEW.journal_entry_id AND status = 'posted';
        IF NOT FOUND THEN
            RAISE EXCEPTION 'import declaration % needs a posted journal entry', NEW.id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER import_declarations_guard
    BEFORE INSERT OR UPDATE OR DELETE ON import_declarations
    FOR EACH ROW EXECUTE FUNCTION import_declarations_guard();

CREATE OR REPLACE FUNCTION import_declaration_links_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        PERFORM 1 FROM import_declarations WHERE id = OLD.import_declaration_id AND status = 'final';
        IF FOUND THEN
            RAISE EXCEPTION 'final import declaration % cannot change', OLD.import_declaration_id
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        PERFORM 1 FROM import_declarations WHERE id = NEW.import_declaration_id AND status = 'final';
        IF FOUND THEN
            RAISE EXCEPTION 'final import declaration % cannot change', NEW.import_declaration_id
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    RETURN OLD;
END;
$$;

CREATE TRIGGER import_declaration_links_guard
    BEFORE INSERT OR UPDATE OR DELETE ON import_declaration_purchase_invoices
    FOR EACH ROW EXECUTE FUNCTION import_declaration_links_guard();
