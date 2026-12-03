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

-- Proves that the database itself enforces the rules of quotes, invoices
-- and credit notes (migrations/tenant/20261203090000_sales_documents.up.sql and
-- 20261203100000_sales_documents_guards.up.sql):
-- a final invoice and its lines never change, an invoice becomes final only
-- with lines and a posted journal entry, numbers are unique per year and
-- follow the dates, a credit note credits a final invoice, and an issued
-- quote keeps its content.
--
-- Run it on a scratch database that has all tenant migrations applied, never
-- on a real tenant database:
--
--   docker exec obvia-db psql -U obvia -d postgres -c 'CREATE DATABASE obvia_scratch_sales'
--   for f in backend/migrations/tenant/*.up.sql; do
--     docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -q -U obvia -d obvia_scratch_sales < "$f"
--   done
--   docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -U obvia -d obvia_scratch_sales \
--     < backend/testing/sql/invoicing_triggers.sql
--   docker exec obvia-db psql -U obvia -d postgres -c 'DROP DATABASE obvia_scratch_sales'
--
-- Each check raises an exception when a rule is NOT enforced. Everything runs
-- in one transaction that is rolled back at the end.

BEGIN;

-- Expects `statement` to fail; raises when it succeeds.
CREATE FUNCTION pg_temp.must_fail(label text, statement text) RETURNS void
    LANGUAGE plpgsql AS
$$
BEGIN
    BEGIN
        EXECUTE statement;
    EXCEPTION
        WHEN OTHERS THEN
            RAISE NOTICE 'ok: % (refused: %)', label, SQLERRM;
            RETURN;
    END;
    RAISE EXCEPTION 'NOT ENFORCED: %', label;
END;
$$;

INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO accounting_accounts (id, code, name, created_by_id)
VALUES ('00000000-0000-0000-0000-00000000a400', '400000', 'Customers', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a700', '700000', 'Sales', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a451', '451000', 'VAT payable', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id)
VALUES ('00000000-0000-0000-0000-00000000000a', 'VER', 'Sales', 'sale', '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000c0001', 'Test Customer', 'active', 'company', '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id)
VALUES ('00000000-0000-0000-0000-000000000021', 21, 'VAT 21%', 'BE', 'standard', '00000000-0000-0000-0000-000000000001');

-- The settings row exists once, made by the migration.
DO $$
BEGIN
    IF (SELECT count(*) FROM invoicing_settings) <> 1 THEN
        RAISE EXCEPTION 'NOT ENFORCED: one invoicing settings row';
    END IF;
END;
$$;

-- Invoices are created as drafts.
SELECT pg_temp.must_fail('inserting a final invoice',
    $q$INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, status, created_by_id)
       VALUES ('invoice', '00000000-0000-0000-0000-0000000c0001', '2027-01-15', '2027-02-14', 'nl', 'final',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('a due date before the invoice date',
    $q$INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id)
       VALUES ('invoice', '00000000-0000-0000-0000-0000000c0001', '2027-01-15', '2027-01-14', 'nl',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('a credit note without the invoice it credits',
    $q$INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id)
       VALUES ('credit_note', '00000000-0000-0000-0000-0000000c0001', '2027-01-15', '2027-01-15', 'nl',
               '00000000-0000-0000-0000-000000000001')$q$);

INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0001', 'invoice', '00000000-0000-0000-0000-0000000c0001',
        '2027-01-15', '2027-02-14', 'nl', '00000000-0000-0000-0000-000000000001');

-- A journal entry for it, posted.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-15', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit, customer_id)
VALUES ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a400', 121.00, 0,
        '00000000-0000-0000-0000-0000000c0001'),
       ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a700', 0, 100.00, NULL),
       ('00000000-0000-0000-0000-0000000e0001', 3, '00000000-0000-0000-0000-00000000a451', 0, 21.00, NULL);
UPDATE accounting_entries SET status = 'posted', number = 1, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000e0001';

-- Making it final: never without lines, never without all final fields.
SELECT pg_temp.must_fail('a final invoice without lines',
    $q$UPDATE invoices SET status = 'final', number = 1, year = 2027, structured_reference = '+++202/7000/00122+++',
           seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);

INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net, vat_rate)
VALUES ('00000000-0000-0000-0000-0000000d0001', 1, 'Service', 1, 100, '00000000-0000-0000-0000-000000000021', 100, 21);

SELECT pg_temp.must_fail('a line with a negative net',
    $q$INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 2, 'x', 1, 1, '00000000-0000-0000-0000-000000000021', -1)$q$);
SELECT pg_temp.must_fail('a percent discount above 100',
    $q$INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, discount_type, discount_value, tax_id, net)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 2, 'x', 1, 1, 'percent', 101, '00000000-0000-0000-0000-000000000021', 0)$q$);
SELECT pg_temp.must_fail('a final invoice without a number',
    $q$UPDATE invoices SET status = 'final', structured_reference = '+++202/7000/00122+++',
           seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('a final invoice without a journal entry',
    $q$UPDATE invoices SET status = 'final', number = 1, year = 2027, structured_reference = '+++202/7000/00122+++',
           seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121, finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);

UPDATE invoices SET status = 'final', number = 1, year = 2027, structured_reference = '+++202/7000/00122+++',
       seller = '{"name": "Seller"}', customer = '{"name": "Test Customer"}', total_net = 100, total_vat = 21,
       total = 121, journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now(),
       finalized_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000d0001';

-- A final invoice and its lines never change.
SELECT pg_temp.must_fail('changing a final invoice',
    $q$UPDATE invoices SET notes = 'changed' WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('back to draft',
    $q$UPDATE invoices SET status = 'draft' WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('deleting a final invoice',
    $q$DELETE FROM invoices WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('changing a line of a final invoice',
    $q$UPDATE invoice_lines SET net = 1 WHERE invoice_id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('deleting a line of a final invoice',
    $q$DELETE FROM invoice_lines WHERE invoice_id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('adding a line to a final invoice',
    $q$INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 2, 'x', 1, 1, '00000000-0000-0000-0000-000000000021', 1)$q$);

-- Numbers: one series per year for invoices and credit notes; a number is
-- used once, and the entry of one invoice cannot serve another.
INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, credited_invoice_id, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0002', 'credit_note', '00000000-0000-0000-0000-0000000c0001',
        '2027-01-20', '2027-01-20', 'nl', '00000000-0000-0000-0000-0000000d0001', '00000000-0000-0000-0000-000000000001');
INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net, vat_rate)
VALUES ('00000000-0000-0000-0000-0000000d0002', 1, 'Service', 1, 100, '00000000-0000-0000-0000-000000000021', 100, 21);
-- A second posted entry, so the number check below fails on the number only.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-20', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0002', 1, '00000000-0000-0000-0000-00000000a700', 121.00, 0),
       ('00000000-0000-0000-0000-0000000e0002', 2, '00000000-0000-0000-0000-00000000a400', 0, 121.00);
UPDATE accounting_entries SET status = 'posted', number = 2, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000e0002';
SELECT pg_temp.must_fail('a credit note with the number of an invoice of the same year',
    $q$UPDATE invoices SET status = 'final', number = 1, year = 2027, structured_reference = '+++202/7000/00122+++',
           seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0002'$q$);
SELECT pg_temp.must_fail('two documents with one journal entry',
    $q$UPDATE invoices SET status = 'final', number = 2, year = 2027, structured_reference = '+++202/7000/00225+++',
           seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0002'$q$);
-- A draft credit note can still be deleted.
DELETE FROM invoices WHERE id = '00000000-0000-0000-0000-0000000d0002';

-- A credit note credits a final invoice: not a draft, not a credit note.
INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0003', 'invoice', '00000000-0000-0000-0000-0000000c0001',
        '2027-01-10', '2027-02-10', 'nl', '00000000-0000-0000-0000-000000000001');
INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net, vat_rate)
VALUES ('00000000-0000-0000-0000-0000000d0003', 1, 'Service', 1, 100, '00000000-0000-0000-0000-000000000021', 100, 21);
SELECT pg_temp.must_fail('crediting a draft invoice',
    $q$INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, credited_invoice_id, created_by_id)
       VALUES ('credit_note', '00000000-0000-0000-0000-0000000c0001', '2027-01-20', '2027-01-20', 'nl',
               '00000000-0000-0000-0000-0000000d0003', '00000000-0000-0000-0000-000000000001')$q$);

-- The series follows the dates: number 2 cannot be dated before number 1.
SELECT pg_temp.must_fail('a higher number with an earlier date',
    $q$UPDATE invoices SET status = 'final', number = 2, year = 2027, structured_reference = '+++202/7000/00225+++',
           seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0003'$q$);
UPDATE invoices SET invoice_date = '2027-01-25' WHERE id = '00000000-0000-0000-0000-0000000d0003';
UPDATE invoices SET status = 'final', number = 2, year = 2027, structured_reference = '+++202/7000/00225+++',
       seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
       journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
WHERE id = '00000000-0000-0000-0000-0000000d0003';

-- A final credit note cannot be credited.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0003', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-26', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0003', 1, '00000000-0000-0000-0000-00000000a700', 121.00, 0),
       ('00000000-0000-0000-0000-0000000e0003', 2, '00000000-0000-0000-0000-00000000a400', 0, 121.00);
UPDATE accounting_entries SET status = 'posted', number = 3, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000e0003';
INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, credited_invoice_id, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0004', 'credit_note', '00000000-0000-0000-0000-0000000c0001',
        '2027-01-26', '2027-01-26', 'nl', '00000000-0000-0000-0000-0000000d0003', '00000000-0000-0000-0000-000000000001');
INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id, net, vat_rate)
VALUES ('00000000-0000-0000-0000-0000000d0004', 1, 'Service', 1, 100, '00000000-0000-0000-0000-000000000021', 100, 21);
UPDATE invoices SET status = 'final', number = 3, year = 2027, structured_reference = '+++202/7000/00328+++',
       seller = '{}', customer = '{}', total_net = 100, total_vat = 21, total = 121,
       journal_entry_id = '00000000-0000-0000-0000-0000000e0003', finalized_at = now()
WHERE id = '00000000-0000-0000-0000-0000000d0004';
SELECT pg_temp.must_fail('crediting a credit note',
    $q$INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, credited_invoice_id, created_by_id)
       VALUES ('credit_note', '00000000-0000-0000-0000-0000000c0001', '2027-01-27', '2027-01-27', 'nl',
               '00000000-0000-0000-0000-0000000d0004', '00000000-0000-0000-0000-000000000001')$q$);

-- The counter gives gap-free numbers per type and year.
DO $$
DECLARE
    first_number integer;
    second_number integer;
BEGIN
    INSERT INTO document_counters (document_type, year, last_value) VALUES ('invoice', 2027, 1)
        ON CONFLICT (document_type, year) DO UPDATE SET last_value = document_counters.last_value + 1
        RETURNING last_value INTO first_number;
    INSERT INTO document_counters (document_type, year, last_value) VALUES ('invoice', 2027, 1)
        ON CONFLICT (document_type, year) DO UPDATE SET last_value = document_counters.last_value + 1
        RETURNING last_value INTO second_number;
    IF second_number <> first_number + 1 THEN
        RAISE EXCEPTION 'NOT ENFORCED: consecutive numbers (% then %)', first_number, second_number;
    END IF;
END;
$$;

-- Quotes: an issued quote keeps its content and cannot be deleted.
INSERT INTO quotes (id, customer_id, quote_date, valid_until, language, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000b0001', '00000000-0000-0000-0000-0000000c0001',
        '2027-01-10', '2027-02-09', 'nl', '00000000-0000-0000-0000-000000000001');
INSERT INTO quote_lines (quote_id, line_no, description, quantity, unit_price, tax_id, net, vat_rate)
VALUES ('00000000-0000-0000-0000-0000000b0001', 1, 'Service', 1, 100, '00000000-0000-0000-0000-000000000021', 100, 21);
SELECT pg_temp.must_fail('an issued quote without a number',
    $q$UPDATE quotes SET status = 'issued' WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
UPDATE quotes SET status = 'issued', number = 1, year = 2027 WHERE id = '00000000-0000-0000-0000-0000000b0001';
SELECT pg_temp.must_fail('changing an issued quote',
    $q$UPDATE quotes SET valid_until = '2027-03-01' WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
SELECT pg_temp.must_fail('an issued quote back to draft',
    $q$UPDATE quotes SET status = 'draft', number = NULL, year = NULL WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
SELECT pg_temp.must_fail('changing a line of an issued quote',
    $q$UPDATE quote_lines SET net = 1 WHERE quote_id = '00000000-0000-0000-0000-0000000b0001'$q$);
SELECT pg_temp.must_fail('deleting an issued quote',
    $q$DELETE FROM quotes WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
SELECT pg_temp.must_fail('a second quote with the same number',
    $q$INSERT INTO quotes (customer_id, quote_date, valid_until, language, status, number, year, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000c0001', '2027-01-11', '2027-02-10', 'nl', 'issued', 1, 2027,
               '00000000-0000-0000-0000-000000000001')$q$);
-- Its status may still move on.
UPDATE quotes SET status = 'accepted' WHERE id = '00000000-0000-0000-0000-0000000b0001';
UPDATE quotes SET status = 'invoiced' WHERE id = '00000000-0000-0000-0000-0000000b0001';

ROLLBACK;
