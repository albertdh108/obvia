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

-- Proves that the database itself enforces the rules of bank statements
-- (migrations/tenant/20261205090000_bank_statements.up.sql): statements are
-- created as drafts, a posted statement and its lines never change, lines
-- never change at all, an allocation has the sign of its line and never
-- exceeds it, only final documents are matched, a posted statement takes
-- only allocations with their own entry, statements of a journal are posted
-- in order, and the IBAN of a journal is unique and only on financial ones.
--
-- Run it on a scratch database that has all tenant migrations applied, never
-- on a real tenant database:
--
--   docker exec obvia-db psql -U obvia -d postgres -c 'CREATE DATABASE obvia_scratch_bank'
--   for f in backend/migrations/tenant/*.up.sql; do
--     docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -q -U obvia -d obvia_scratch_bank < "$f"
--   done
--   docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -U obvia -d obvia_scratch_bank \
--     < backend/testing/sql/bank_triggers.sql
--   docker exec obvia-db psql -U obvia -d postgres -c 'DROP DATABASE obvia_scratch_bank'
--
-- Each check raises an exception when a rule is NOT enforced. Everything runs
-- in one transaction that is rolled back at the end.

BEGIN;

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
VALUES ('00000000-0000-0000-0000-00000000a550', '550000', 'Bank', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a499', '499000', 'Suspense', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, account_id, iban, created_by_id)
VALUES ('00000000-0000-0000-0000-00000000000b', 'BNK', 'Bank', 'financial',
        '00000000-0000-0000-0000-00000000a550', 'BE21001234567803', '00000000-0000-0000-0000-000000000001');
INSERT INTO customers (id, name, status, customer_type, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000c0001', 'Test Customer', 'active', 'company',
        '00000000-0000-0000-0000-000000000001');

-- The IBAN of a journal.
SELECT pg_temp.must_fail('the same IBAN on two journals',
    $q$INSERT INTO accounting_journals (code, name, journal_type, account_id, iban, created_by_id)
       VALUES ('BNK2', 'Bank 2', 'financial', '00000000-0000-0000-0000-00000000a550', 'BE21001234567803',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('an IBAN on a sales journal',
    $q$INSERT INTO accounting_journals (code, name, journal_type, iban, created_by_id)
       VALUES ('VER', 'Sales', 'sale', 'BE57063000000035', '00000000-0000-0000-0000-000000000001')$q$);

-- Statements are created as drafts and once per journal, year and number.
SELECT pg_temp.must_fail('inserting a posted statement',
    $q$INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date, new_balance,
           new_balance_date, status, file_name, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000b', 9, 2027, 0, '2027-01-14', 0, '2027-01-15', 'posted',
               'x.cod', '00000000-0000-0000-0000-000000000001')$q$);
INSERT INTO bank_statements (id, journal_id, sequence, year, old_balance, old_balance_date, new_balance,
                             new_balance_date, file_name, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000b0001', '00000000-0000-0000-0000-00000000000b', 1, 2027, 0,
        '2027-01-14', 100, '2027-01-15', 'a.cod', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-0000000b0002', '00000000-0000-0000-0000-00000000000b', 2, 2027, 100,
        '2027-01-15', 100, '2027-01-16', 'b.cod', '00000000-0000-0000-0000-000000000001');
SELECT pg_temp.must_fail('the same statement twice',
    $q$INSERT INTO bank_statements (journal_id, sequence, year, old_balance, old_balance_date, new_balance,
           new_balance_date, file_name, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000b', 1, 2027, 0, '2027-01-14', 0, '2027-01-15',
               'c.cod', '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('changing the balances of a statement',
    $q$UPDATE bank_statements SET new_balance = 1 WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);

INSERT INTO bank_statement_lines (id, statement_id, line_no, entry_date, amount, counterparty_name)
VALUES ('00000000-0000-0000-0000-0000000a0001', '00000000-0000-0000-0000-0000000b0001', 1, '2027-01-15', 100,
        'Test Customer');
SELECT pg_temp.must_fail('a line of zero',
    $q$INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount)
       VALUES ('00000000-0000-0000-0000-0000000b0001', 2, '2027-01-15', 0)$q$);
SELECT pg_temp.must_fail('changing a line',
    $q$UPDATE bank_statement_lines SET amount = 99 WHERE id = '00000000-0000-0000-0000-0000000a0001'$q$);

-- Allocations: sign of the line, never more than the line, final documents.
SELECT pg_temp.must_fail('an allocation with the other sign',
    $q$INSERT INTO bank_allocations (line_id, target, account_id, amount, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000a0001', 'account', '00000000-0000-0000-0000-00000000a499', -10,
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('an allocation above the line',
    $q$INSERT INTO bank_allocations (line_id, target, account_id, amount, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000a0001', 'account', '00000000-0000-0000-0000-00000000a499', 100.01,
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('an allocation without its target',
    $q$INSERT INTO bank_allocations (line_id, target, amount, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000a0001', 'invoice', 10, '00000000-0000-0000-0000-000000000001')$q$);
INSERT INTO invoices (id, kind, customer_id, invoice_date, due_date, language, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000d0001', 'invoice', '00000000-0000-0000-0000-0000000c0001',
        '2027-01-10', '2027-02-10', 'nl', '00000000-0000-0000-0000-000000000001');
SELECT pg_temp.must_fail('matching a draft invoice',
    $q$INSERT INTO bank_allocations (line_id, target, invoice_id, amount, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000a0001', 'invoice', '00000000-0000-0000-0000-0000000d0001', 10,
               '00000000-0000-0000-0000-000000000001')$q$);
INSERT INTO bank_allocations (id, line_id, target, account_id, amount, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000aa001', '00000000-0000-0000-0000-0000000a0001', 'account',
        '00000000-0000-0000-0000-00000000a499', 60, '00000000-0000-0000-0000-000000000001');
SELECT pg_temp.must_fail('two allocations above the line',
    $q$INSERT INTO bank_allocations (line_id, target, account_id, amount, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000a0001', 'account', '00000000-0000-0000-0000-00000000a499', 41,
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('changing an allocation',
    $q$UPDATE bank_allocations SET amount = 50 WHERE id = '00000000-0000-0000-0000-0000000aa001'$q$);

-- Posting needs a posted entry in the journal of the statement, in order.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000b',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-15', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000b',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-16', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a550', 100, 0),
       ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a499', 0, 100),
       ('00000000-0000-0000-0000-0000000e0002', 1, '00000000-0000-0000-0000-00000000a550', 1, 0),
       ('00000000-0000-0000-0000-0000000e0002', 2, '00000000-0000-0000-0000-00000000a499', 0, 1);
SELECT pg_temp.must_fail('posting with a draft entry',
    $q$UPDATE bank_statements SET status = 'posted', journal_entry_id = '00000000-0000-0000-0000-0000000e0001',
           posted_at = now(), posted_by_id = '00000000-0000-0000-0000-000000000001'
       WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
UPDATE accounting_entries SET status = 'posted', number = id_number, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
FROM (VALUES ('00000000-0000-0000-0000-0000000e0001'::uuid, 1), ('00000000-0000-0000-0000-0000000e0002'::uuid, 2))
     AS n(entry, id_number)
WHERE id = n.entry;
SELECT pg_temp.must_fail('posting a statement before an earlier draft',
    $q$UPDATE bank_statements SET status = 'posted', journal_entry_id = '00000000-0000-0000-0000-0000000e0002',
           posted_at = now(), posted_by_id = '00000000-0000-0000-0000-000000000001'
       WHERE id = '00000000-0000-0000-0000-0000000b0002'$q$);
UPDATE bank_statements SET status = 'posted', journal_entry_id = '00000000-0000-0000-0000-0000000e0001',
       posted_at = now(), posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000b0001';

-- A posted statement, its lines and allocations stay as they are.
SELECT pg_temp.must_fail('changing a posted statement',
    $q$UPDATE bank_statements SET file_name = 'x' WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
SELECT pg_temp.must_fail('deleting a posted statement',
    $q$DELETE FROM bank_statements WHERE id = '00000000-0000-0000-0000-0000000b0001'$q$);
SELECT pg_temp.must_fail('a line on a posted statement',
    $q$INSERT INTO bank_statement_lines (statement_id, line_no, entry_date, amount)
       VALUES ('00000000-0000-0000-0000-0000000b0001', 3, '2027-01-15', 5)$q$);
SELECT pg_temp.must_fail('removing an allocation of the posting',
    $q$DELETE FROM bank_allocations WHERE id = '00000000-0000-0000-0000-0000000aa001'$q$);
SELECT pg_temp.must_fail('an allocation on a posted statement without its own entry',
    $q$INSERT INTO bank_allocations (line_id, target, account_id, amount, created_by_id)
       VALUES ('00000000-0000-0000-0000-0000000a0001', 'account', '00000000-0000-0000-0000-00000000a499', 10,
               '00000000-0000-0000-0000-000000000001')$q$);

-- A draft statement goes with its lines and allocations.
INSERT INTO bank_statement_lines (id, statement_id, line_no, entry_date, amount)
VALUES ('00000000-0000-0000-0000-0000000a0002', '00000000-0000-0000-0000-0000000b0002', 1, '2027-01-16', -5);
INSERT INTO bank_allocations (line_id, target, account_id, amount, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000a0002', 'account', '00000000-0000-0000-0000-00000000a499', -5,
        '00000000-0000-0000-0000-000000000001');
DELETE FROM bank_statements WHERE id = '00000000-0000-0000-0000-0000000b0002';

ROLLBACK;
