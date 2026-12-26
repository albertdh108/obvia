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


-- Legal retention (backlog 17, decision 35 in docs/country-pack.md): the
-- row triggers already refuse to delete posted entries, closed fiscal years,
-- final invoices and purchase invoices (with their lines and attachments),
-- closed VAT returns and audit rows; TRUNCATE skips row triggers, so it is
-- refused here while such rows exist. A table with only drafts can still be
-- emptied. The company delete itself is checked by the server
-- (crate::retention), DROP DATABASE has no trigger.
CREATE OR REPLACE FUNCTION retention_no_truncate() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    kept boolean;
BEGIN
    -- TG_ARGV[0]: the condition on the rows (alias t) that are kept.
    EXECUTE format('SELECT EXISTS (SELECT 1 FROM %I.%I AS t WHERE %s)',
                   TG_TABLE_SCHEMA, TG_TABLE_NAME, TG_ARGV[0])
        INTO kept;
    IF kept THEN
        RAISE EXCEPTION '% holds data kept for the legal retention period: it cannot be truncated', TG_TABLE_NAME
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;

CREATE TRIGGER accounting_entries_retention
    BEFORE TRUNCATE ON accounting_entries
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate($$t.status = 'posted'$$);
CREATE TRIGGER accounting_entry_lines_retention
    BEFORE TRUNCATE ON accounting_entry_lines
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate(
        $$EXISTS (SELECT 1 FROM accounting_entries e WHERE e.id = t.entry_id AND e.status = 'posted')$$);
CREATE TRIGGER accounting_fiscal_years_retention
    BEFORE TRUNCATE ON accounting_fiscal_years
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate(
        $$t.status = 'closed' OR EXISTS (SELECT 1 FROM accounting_entries e
                                         WHERE e.fiscal_year_id = t.id AND e.status = 'posted')$$);
CREATE TRIGGER invoices_retention
    BEFORE TRUNCATE ON invoices
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate($$t.status = 'final'$$);
CREATE TRIGGER invoice_lines_retention
    BEFORE TRUNCATE ON invoice_lines
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate(
        $$EXISTS (SELECT 1 FROM invoices i WHERE i.id = t.invoice_id AND i.status = 'final')$$);
CREATE TRIGGER purchase_invoices_retention
    BEFORE TRUNCATE ON purchase_invoices
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate($$t.status = 'final'$$);
CREATE TRIGGER purchase_invoice_lines_retention
    BEFORE TRUNCATE ON purchase_invoice_lines
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate(
        $$EXISTS (SELECT 1 FROM purchase_invoices i WHERE i.id = t.purchase_invoice_id AND i.status = 'final')$$);
CREATE TRIGGER purchase_invoice_attachments_retention
    BEFORE TRUNCATE ON purchase_invoice_attachments
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate(
        $$EXISTS (SELECT 1 FROM purchase_invoices i WHERE i.id = t.purchase_invoice_id AND i.status = 'final')$$);
CREATE TRIGGER vat_returns_retention
    BEFORE TRUNCATE ON vat_returns
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate($$t.status = 'closed'$$);
-- Audit rows: append-only already for UPDATE and DELETE.
CREATE TRIGGER payment_events_retention
    BEFORE TRUNCATE ON payment_events
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate('true');
CREATE TRIGGER followup_events_retention
    BEFORE TRUNCATE ON followup_events
    FOR EACH STATEMENT EXECUTE FUNCTION retention_no_truncate('true');
