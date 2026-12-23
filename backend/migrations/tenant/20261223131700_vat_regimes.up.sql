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

-- A margin-scheme tax (E, no rate) next to the art. 44 exemption (E, no
-- rate), a co-contractor tax next to plain reverse charge: one tax per
-- rate, country, category and supply kind.
ALTER TABLE taxes DROP CONSTRAINT taxes_rate_country_code_tax_category_deleted_at_key;
ALTER TABLE taxes ADD CONSTRAINT taxes_rate_country_code_tax_category_supply_kind_deleted_at_key
    UNIQUE NULLS NOT DISTINCT (rate, country_code, tax_category, supply_kind, deleted_at);

-- The purchase price per unit of the goods of a line under the margin
-- scheme (art. 58 §4 WBTW); NULL on other lines.
ALTER TABLE quote_lines ADD COLUMN purchase_price numeric(15, 4) CHECK (purchase_price >= 0);
ALTER TABLE sales_order_lines ADD COLUMN purchase_price numeric(15, 4) CHECK (purchase_price >= 0);
ALTER TABLE invoice_lines ADD COLUMN purchase_price numeric(15, 4) CHECK (purchase_price >= 0);

-- What a final margin-scheme line put in the books and the return, fixed at
-- finalization so the grids always match the entry: the VAT on the margin,
-- the margin without it and the purchase price for grid 00. On a credit
-- note: what it takes back (docs/vat-regimes.md). NULL on other lines.
ALTER TABLE invoice_lines
    ADD COLUMN margin_vat      numeric(15, 2),
    ADD COLUMN margin_base     numeric(15, 2),
    ADD COLUMN margin_purchase numeric(15, 2);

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

-- One customs declaration is entered once: the MRN is unique, and the same
-- declaration twice would deduct its VAT twice.
CREATE UNIQUE INDEX import_declarations_document_number
    ON import_declarations (upper(btrim(document_number)));

CREATE TABLE import_declaration_purchase_invoices (
    import_declaration_id uuid NOT NULL REFERENCES import_declarations (id) ON DELETE CASCADE,
    purchase_invoice_id   uuid NOT NULL REFERENCES purchase_invoices (id),
    PRIMARY KEY (import_declaration_id, purchase_invoice_id)
);
-- A purchase invoice belongs to one declaration (docs/vat-regimes.md).
CREATE UNIQUE INDEX import_declaration_purchase_invoices_invoice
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

-- The supply kind and the rate of a tax decide the VAT return grids: fixed
-- once a final document with recorded grids uses the tax, so recomputing
-- grids can never move them away from what was booked. A tax of a document
-- still without grids (not mapped) can be corrected.
CREATE OR REPLACE FUNCTION tax_vat_facts_fixed(tax uuid) RETURNS boolean
    LANGUAGE sql STABLE AS
$$
    SELECT EXISTS (SELECT 1 FROM invoice_lines l
                       JOIN invoices i ON i.id = l.invoice_id
                       JOIN accounting_entry_vat_done d ON d.entry_id = i.journal_entry_id
                   WHERE l.tax_id = tax)
        OR EXISTS (SELECT 1 FROM purchase_invoice_lines l
                       JOIN purchase_invoices p ON p.id = l.purchase_invoice_id
                       JOIN accounting_entry_vat_done d ON d.entry_id = p.journal_entry_id
                   WHERE l.tax_id = tax)
$$;

CREATE OR REPLACE FUNCTION taxes_vat_facts_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF (NEW.supply_kind IS DISTINCT FROM OLD.supply_kind
        OR NEW.rate IS DISTINCT FROM OLD.rate
        OR NEW.is_rate_applicable IS DISTINCT FROM OLD.is_rate_applicable)
       AND tax_vat_facts_fixed(OLD.id) THEN
        RAISE EXCEPTION 'tax % is used on final documents: supply kind and rate are fixed', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER taxes_vat_facts_guard
    BEFORE UPDATE ON taxes
    FOR EACH ROW EXECUTE FUNCTION taxes_vat_facts_guard();
