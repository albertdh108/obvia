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

-- Proves that the database itself enforces the rules of purchase invoices
-- and credit notes (migrations/tenant/20261204090000_purchase_invoices.up.sql):
-- they are created as drafts, a final one and its lines and attachments
-- never change, it becomes final only with lines and a posted journal entry,
-- numbers are unique per year and follow the dates, a supplier number is
-- entered once per supplier, a credit note credits a final invoice, and
-- deductible percentages and attachment sizes stay within their limits.
--
-- Run it on a scratch database that has all tenant migrations applied, never
-- on a real tenant database:
--
--   docker exec obvia-db psql -U obvia -d postgres -c 'CREATE DATABASE obvia_scratch_purchases'
--   for f in backend/migrations/tenant/*.up.sql; do
--     docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -q -U obvia -d obvia_scratch_purchases < "$f"
--   done
--   docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -U obvia -d obvia_scratch_purchases \
--     < backend/testing/sql/purchase_invoices_triggers.sql
--   docker exec obvia-db psql -U obvia -d postgres -c 'DROP DATABASE obvia_scratch_purchases'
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
VALUES ('00000000-0000-0000-0000-00000000a440', '440000', 'Suppliers', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a604', '604000', 'Goods', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a411', '411000', 'VAT deductible', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id)
VALUES ('00000000-0000-0000-0000-00000000000b', 'AAN', 'Purchases', 'purchase', '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, is_customer, is_supplier, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000c0001', 'Test Supplier', 'active', 'company', false, true,
        '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id)
VALUES ('00000000-0000-0000-0000-000000000021', 21, 'VAT 21%', 'BE', 'standard', '00000000-0000-0000-0000-000000000001');

-- The new columns: a contact is a customer by default, not a supplier.
DO $$
BEGIN
    INSERT INTO customers (id, name, status, customer_type, created_by_id)
    VALUES ('00000000-0000-0000-0000-0000000c0002', 'Plain', 'active', 'company',
            '00000000-0000-0000-0000-000000000001');
    IF NOT (SELECT is_customer AND NOT is_supplier FROM customers
            WHERE id = '00000000-0000-0000-0000-0000000c0002') THEN
        RAISE EXCEPTION 'NOT ENFORCED: contact defaults';
    END IF;
END;
$$;

-- Created as drafts, with a supplier number and dates in order.
SELECT pg_temp.must_fail('inserting a final purchase invoice',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, status, created_by_id)
       VALUES ('invoice', '00000000-0000-0000-0000-0000000c0001', 'F1', '2027-01-15', '2027-02-14', 'final',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('an empty supplier number',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, created_by_id)
       VALUES ('invoice', '00000000-0000-0000-0000-0000000c0001', '  ', '2027-01-15', '2027-02-14',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('a due date before the invoice date',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, created_by_id)
       VALUES ('invoice', '00000000-0000-0000-0000-0000000c0001', 'F0', '2027-01-15', '2027-01-14',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('a credit note without the invoice it credits',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, created_by_id)
       VALUES ('credit_note', '00000000-0000-0000-0000-0000000c0001', 'C0', '2027-01-15', '2027-01-15',
               '00000000-0000-0000-0000-000000000001')$q$);

INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date, due_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0001', 'invoice', '00000000-0000-0000-0000-0000000c0001', 'F1',
        '2027-01-15', '2027-02-14', '00000000-0000-0000-0000-000000000001');

SELECT pg_temp.must_fail('the same supplier number twice for one supplier',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, created_by_id)
       VALUES ('invoice', '00000000-0000-0000-0000-0000000c0001', 'F1', '2027-01-16', '2027-02-14',
               '00000000-0000-0000-0000-000000000001')$q$);

-- A journal entry for it, posted.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000b',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-15', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit, customer_id)
VALUES ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a604', 100.00, 0, NULL),
       ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a411', 21.00, 0, NULL),
       ('00000000-0000-0000-0000-0000000e0001', 3, '00000000-0000-0000-0000-00000000a440', 0, 121.00,
        '00000000-0000-0000-0000-0000000c0001');
UPDATE accounting_entries SET status = 'posted', number = 1, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000e0001';

SELECT pg_temp.must_fail('a final purchase invoice without lines',
    $q$UPDATE purchase_invoices SET status = 'final', number = 1, year = 2027, supplier = '{}',
           total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);

INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity, unit_price, tax_id,
                                    vat_rate, expense_account_id, net)
VALUES ('00000000-0000-0000-0000-0000000d0001', 1, 'Goods', 1, 100, '00000000-0000-0000-0000-000000000021', 21,
        '00000000-0000-0000-0000-00000000a604', 100);
SELECT pg_temp.must_fail('a deductible percentage above 100',
    $q$INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity, unit_price, tax_id,
           deductible_percent, expense_account_id, net)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 2, 'x', 1, 1, '00000000-0000-0000-0000-000000000021', 101,
               '00000000-0000-0000-0000-00000000a604', 1)$q$);
SELECT pg_temp.must_fail('a line without an expense account',
    $q$INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity, unit_price, tax_id, net)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 2, 'x', 1, 1, '00000000-0000-0000-0000-000000000021', 1)$q$);
SELECT pg_temp.must_fail('an empty attachment',
    $q$INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name, content_type, size, sha256, data, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 'a.pdf', 'application/pdf', 0, repeat('0', 64), '',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('an attachment above 10 MB',
    $q$INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name, content_type, size, sha256, data, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 'a.pdf', 'application/pdf', 10485761, repeat('0', 64), 'x',
               '00000000-0000-0000-0000-000000000001')$q$);
-- A draft may have attachments, and lose them again.
INSERT INTO purchase_invoice_attachments (id, purchase_invoice_id, file_name, content_type, size, sha256, data, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000a0001', '00000000-0000-0000-0000-0000000d0001', 'a.pdf', 'application/pdf',
        8, encode(sha256('%PDF-1.7'::bytea), 'hex'), '%PDF-1.7', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-0000000a0002', '00000000-0000-0000-0000-0000000d0001', 'b.pdf', 'application/pdf',
        8, encode(sha256('%PDF-1.7'::bytea), 'hex'), '%PDF-1.7', '00000000-0000-0000-0000-000000000001');
DELETE FROM purchase_invoice_attachments WHERE id = '00000000-0000-0000-0000-0000000a0002';

SELECT pg_temp.must_fail('a final purchase invoice without a number',
    $q$UPDATE purchase_invoices SET status = 'final', supplier = '{}',
           total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('a final purchase invoice without a journal entry',
    $q$UPDATE purchase_invoices SET status = 'final', number = 1, year = 2027, supplier = '{}',
           total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121, finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('a final purchase invoice without the deductible VAT total',
    $q$UPDATE purchase_invoices SET status = 'final', number = 1, year = 2027, supplier = '{}',
           total_net = 100, total_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);

UPDATE purchase_invoices SET status = 'final', number = 1, year = 2027, supplier = '{"name": "Test Supplier"}',
       total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
       journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now(),
       finalized_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000d0001';

-- A final purchase invoice, its lines and attachments never change.
SELECT pg_temp.must_fail('changing a final purchase invoice',
    $q$UPDATE purchase_invoices SET notes = 'changed' WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('back to draft',
    $q$UPDATE purchase_invoices SET status = 'draft' WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('deleting a final purchase invoice',
    $q$DELETE FROM purchase_invoices WHERE id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('changing a line of a final purchase invoice',
    $q$UPDATE purchase_invoice_lines SET net = 1 WHERE purchase_invoice_id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('deleting a line of a final purchase invoice',
    $q$DELETE FROM purchase_invoice_lines WHERE purchase_invoice_id = '00000000-0000-0000-0000-0000000d0001'$q$);
SELECT pg_temp.must_fail('adding a line to a final purchase invoice',
    $q$INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity, unit_price, tax_id,
           expense_account_id, net)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 2, 'x', 1, 1, '00000000-0000-0000-0000-000000000021',
               '00000000-0000-0000-0000-00000000a604', 1)$q$);
SELECT pg_temp.must_fail('deleting an attachment of a final purchase invoice',
    $q$DELETE FROM purchase_invoice_attachments WHERE id = '00000000-0000-0000-0000-0000000a0001'$q$);
SELECT pg_temp.must_fail('adding an attachment to a final purchase invoice',
    $q$INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name, content_type, size, sha256, data, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000d0001', 'c.pdf', 'application/pdf', 1, repeat('0', 64), 'x',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('changing an attachment of a final purchase invoice',
    $q$UPDATE purchase_invoice_attachments SET file_name = 'x.pdf' WHERE id = '00000000-0000-0000-0000-0000000a0001'$q$);

-- A credit note: of a final invoice, with its own supplier number; the
-- series and dates are shared with the invoices.
SELECT pg_temp.must_fail('crediting a credit note or draft (unknown id)',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, credited_invoice_id, created_by_id)
       VALUES ('credit_note', '00000000-0000-0000-0000-0000000c0001', 'C1', '2027-01-20', '2027-01-20',
               '00000000-0000-0000-0000-0000000c0001', '00000000-0000-0000-0000-000000000001')$q$);
INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date, due_date, credited_invoice_id, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0002', 'credit_note', '00000000-0000-0000-0000-0000000c0001', 'F1',
        '2027-01-10', '2027-01-10', '00000000-0000-0000-0000-0000000d0001', '00000000-0000-0000-0000-000000000001');
INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity, unit_price, tax_id,
                                    vat_rate, expense_account_id, net)
VALUES ('00000000-0000-0000-0000-0000000d0002', 1, 'Goods', 1, 100, '00000000-0000-0000-0000-000000000021', 21,
        '00000000-0000-0000-0000-00000000a604', 100);
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000b',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-20', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit, customer_id)
VALUES ('00000000-0000-0000-0000-0000000e0002', 1, '00000000-0000-0000-0000-00000000a440', 121.00, 0,
        '00000000-0000-0000-0000-0000000c0001'),
       ('00000000-0000-0000-0000-0000000e0002', 2, '00000000-0000-0000-0000-00000000a604', 0, 100.00, NULL),
       ('00000000-0000-0000-0000-0000000e0002', 3, '00000000-0000-0000-0000-00000000a411', 0, 21.00, NULL);
UPDATE accounting_entries SET status = 'posted', number = 2, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000e0002';
SELECT pg_temp.must_fail('the number of the invoice again',
    $q$UPDATE purchase_invoices SET status = 'final', number = 1, year = 2027, supplier = '{}',
           total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0002'$q$);
SELECT pg_temp.must_fail('two documents with one journal entry',
    $q$UPDATE purchase_invoices SET status = 'final', number = 2, year = 2027, supplier = '{}',
           total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0001', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0002'$q$);
SELECT pg_temp.must_fail('a higher number with an earlier date',
    $q$UPDATE purchase_invoices SET status = 'final', number = 2, year = 2027, supplier = '{}',
           total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
           journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
       WHERE id = '00000000-0000-0000-0000-0000000d0002'$q$);
UPDATE purchase_invoices SET invoice_date = '2027-01-20', due_date = '2027-01-20'
WHERE id = '00000000-0000-0000-0000-0000000d0002';
UPDATE purchase_invoices SET status = 'final', number = 2, year = 2027, supplier = '{}',
       total_net = 100, total_vat = 21, total_deductible_vat = 21, total = 121,
       journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
WHERE id = '00000000-0000-0000-0000-0000000d0002';
SELECT pg_temp.must_fail('crediting a credit note',
    $q$INSERT INTO purchase_invoices (kind, supplier_id, supplier_number, invoice_date, due_date, credited_invoice_id, created_by_id)
       VALUES ('credit_note', '00000000-0000-0000-0000-0000000c0001', 'C2', '2027-01-21', '2027-01-21',
               '00000000-0000-0000-0000-0000000d0002', '00000000-0000-0000-0000-000000000001')$q$);

-- A draft can be deleted with its lines and attachments.
INSERT INTO purchase_invoices (id, kind, supplier_id, supplier_number, invoice_date, due_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0003', 'invoice', '00000000-0000-0000-0000-0000000c0001', 'F3',
        '2027-01-25', '2027-02-25', '00000000-0000-0000-0000-000000000001');
INSERT INTO purchase_invoice_lines (purchase_invoice_id, line_no, description, quantity, unit_price, tax_id,
                                    vat_rate, expense_account_id, net)
VALUES ('00000000-0000-0000-0000-0000000d0003', 1, 'Goods', 1, 10, '00000000-0000-0000-0000-000000000021', 21,
        '00000000-0000-0000-0000-00000000a604', 10);
INSERT INTO purchase_invoice_attachments (purchase_invoice_id, file_name, content_type, size, sha256, data, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0003', 'a.pdf', 'application/pdf', 8,
        encode(sha256('%PDF-1.7'::bytea), 'hex'), '%PDF-1.7', '00000000-0000-0000-0000-000000000001');
DELETE FROM purchase_invoices WHERE id = '00000000-0000-0000-0000-0000000d0003';

ROLLBACK;
