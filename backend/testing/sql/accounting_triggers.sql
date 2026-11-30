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

-- Proves that the database itself enforces the accounting rules of
-- migrations/tenant/20261201090000_accounting_core.up.sql and
-- migrations/tenant/20261202090000_accounting_safeguards.up.sql.
--
-- Run it on a scratch database that has all tenant migrations applied, never
-- on a real tenant database:
--
--   docker exec obvia-db psql -U obvia -d postgres -c 'CREATE DATABASE obvia_scratch_accounting'
--   for f in backend/migrations/tenant/*.up.sql; do
--     docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -q -U obvia -d obvia_scratch_accounting < "$f"
--   done
--   docker exec -i obvia-db psql -v ON_ERROR_STOP=1 -U obvia -d obvia_scratch_accounting \
--     < backend/testing/sql/accounting_triggers.sql
--   docker exec obvia-db psql -U obvia -d postgres -c 'DROP DATABASE obvia_scratch_accounting'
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

-- Posts a draft the way the program does.
CREATE FUNCTION pg_temp.post(entry uuid, num integer) RETURNS void
    LANGUAGE sql AS
$$
UPDATE accounting_entries SET status = 'posted', number = num, posted_at = now(),
       posted_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = entry;
$$;

INSERT INTO users (id, email) VALUES ('00000000-0000-0000-0000-000000000001', 'test@example.com');
INSERT INTO accounting_accounts (id, code, name, created_by_id)
VALUES ('00000000-0000-0000-0000-00000000a400', '400000', 'Customers', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a700', '700000', 'Sales', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a451', '451000', 'VAT payable', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000a499', '499000', 'Suspense', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000f2027', '2027', '2027-01-01', '2027-12-31', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-0000000f2028', '2028', '2028-01-01', '2028-12-31', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id)
VALUES ('00000000-0000-0000-0000-00000000000a', 'VER', 'Sales', 'sale', '00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000000b', 'DIV', 'Miscellaneous', 'miscellaneous', '00000000-0000-0000-0000-000000000001');

-- Fiscal years
SELECT pg_temp.must_fail('overlapping fiscal years',
    $q$INSERT INTO accounting_fiscal_years (name, start_date, end_date, created_by_id)
       VALUES ('2027b', '2027-06-01', '2028-05-31', '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('fiscal year longer than 24 months',
    $q$INSERT INTO accounting_fiscal_years (name, start_date, end_date, created_by_id)
       VALUES ('2030', '2030-01-01', '2032-01-01', '00000000-0000-0000-0000-000000000001')$q$);

-- Creating entries
SELECT pg_temp.must_fail('inserting a posted entry',
    $q$INSERT INTO accounting_entries (journal_id, fiscal_year_id, number, entry_date, status, posted_at, posted_by_id, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2027', 1, '2027-01-10', 'posted', now(),
               '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('a draft with a number',
    $q$INSERT INTO accounting_entries (journal_id, fiscal_year_id, number, entry_date, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2027', 5, '2027-01-10',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('a draft dated outside its fiscal year',
    $q$INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2027', '2028-03-01',
               '00000000-0000-0000-0000-000000000001')$q$);

-- An unbalanced draft cannot be posted.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-10', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0001', 1, '00000000-0000-0000-0000-00000000a400', 121.00, 0),
       ('00000000-0000-0000-0000-0000000e0001', 2, '00000000-0000-0000-0000-00000000a700', 0, 100.00);
SELECT pg_temp.must_fail('posting an unbalanced entry',
    $q$SELECT pg_temp.post('00000000-0000-0000-0000-0000000e0001', 1)$q$);
SELECT pg_temp.must_fail('line with debit and credit',
    $q$INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
       VALUES ('00000000-0000-0000-0000-0000000e0001', 9, '00000000-0000-0000-0000-00000000a451', 1, 1)$q$);
SELECT pg_temp.must_fail('line without amount',
    $q$INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
       VALUES ('00000000-0000-0000-0000-0000000e0001', 9, '00000000-0000-0000-0000-00000000a451', 0, 0)$q$);
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0001', 3, '00000000-0000-0000-0000-00000000a451', 0, 21.00);

-- An account that is inactive or does not allow posting blocks posting.
UPDATE accounting_accounts SET is_active = false WHERE code = '451000';
SELECT pg_temp.must_fail('posting with an inactive account',
    $q$SELECT pg_temp.post('00000000-0000-0000-0000-0000000e0001', 1)$q$);
UPDATE accounting_accounts SET is_active = true, allows_posting = false WHERE code = '451000';
SELECT pg_temp.must_fail('posting with an account that does not allow posting',
    $q$SELECT pg_temp.post('00000000-0000-0000-0000-0000000e0001', 1)$q$);
UPDATE accounting_accounts SET allows_posting = true WHERE code = '451000';

-- Balanced, dated in an open year, with usable accounts: it posts.
SELECT pg_temp.post('00000000-0000-0000-0000-0000000e0001', 1);

-- A posted entry and its lines never change.
SELECT pg_temp.must_fail('changing a posted entry',
    $q$UPDATE accounting_entries SET description = 'changed' WHERE id = '00000000-0000-0000-0000-0000000e0001'$q$);
SELECT pg_temp.must_fail('deleting a posted entry',
    $q$DELETE FROM accounting_entries WHERE id = '00000000-0000-0000-0000-0000000e0001'$q$);
SELECT pg_temp.must_fail('changing a line of a posted entry',
    $q$UPDATE accounting_entry_lines SET debit = 200 WHERE entry_id = '00000000-0000-0000-0000-0000000e0001' AND line_no = 1$q$);
SELECT pg_temp.must_fail('deleting a line of a posted entry',
    $q$DELETE FROM accounting_entry_lines WHERE entry_id = '00000000-0000-0000-0000-0000000e0001'$q$);
SELECT pg_temp.must_fail('adding a line to a posted entry',
    $q$INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
       VALUES ('00000000-0000-0000-0000-0000000e0001', 4, '00000000-0000-0000-0000-00000000a451', 5, 0)$q$);

-- The shown number (journal code / fiscal year name / number) is fixed.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-02-01', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0002', 1, '00000000-0000-0000-0000-00000000a400', 10, 0),
       ('00000000-0000-0000-0000-0000000e0002', 2, '00000000-0000-0000-0000-00000000a700', 0, 10);
SELECT pg_temp.must_fail('reusing an entry number in the same journal and year',
    $q$SELECT pg_temp.post('00000000-0000-0000-0000-0000000e0002', 1)$q$);
DELETE FROM accounting_entries WHERE id = '00000000-0000-0000-0000-0000000e0002';
SELECT pg_temp.must_fail('changing the code of a journal with posted entries',
    $q$UPDATE accounting_journals SET code = 'VK' WHERE id = '00000000-0000-0000-0000-00000000000a'$q$);
SELECT pg_temp.must_fail('renaming a fiscal year with posted entries',
    $q$UPDATE accounting_fiscal_years SET name = 'FY2027' WHERE id = '00000000-0000-0000-0000-0000000f2027'$q$);
UPDATE accounting_journals SET code = 'D' WHERE id = '00000000-0000-0000-0000-00000000000b';
UPDATE accounting_fiscal_years SET name = 'FY2028' WHERE id = '00000000-0000-0000-0000-0000000f2028';

-- A reversal cannot be dated before the original.
SELECT pg_temp.must_fail('a reversal dated before the original',
    $q$INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, reversal_of_id, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2027', '2027-01-09',
               '00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-000000000001')$q$);
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, reversal_of_id, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0009', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-01-10', '00000000-0000-0000-0000-0000000e0001',
        '00000000-0000-0000-0000-000000000001');
SELECT pg_temp.must_fail('reversing the same entry twice',
    $q$INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, reversal_of_id, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2027', '2027-02-01',
               '00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-000000000001')$q$);
DELETE FROM accounting_entries WHERE id = '00000000-0000-0000-0000-0000000e0009';

-- Fiscal year: no closing with drafts, no date change with entries.
INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
VALUES ('00000000-0000-0000-0000-0000000e0003', '00000000-0000-0000-0000-00000000000a',
        '00000000-0000-0000-0000-0000000f2027', '2027-05-01', '00000000-0000-0000-0000-000000000001');
SELECT pg_temp.must_fail('closing a fiscal year that has drafts',
    $q$UPDATE accounting_fiscal_years SET status = 'closed', closed_at = now(),
           closed_by_id = '00000000-0000-0000-0000-000000000001'
       WHERE id = '00000000-0000-0000-0000-0000000f2027'$q$);
SELECT pg_temp.must_fail('moving the dates of a fiscal year that has entries',
    $q$UPDATE accounting_fiscal_years SET end_date = '2027-11-30' WHERE id = '00000000-0000-0000-0000-0000000f2027'$q$);
SELECT pg_temp.must_fail('moving a draft to a date outside its fiscal year',
    $q$UPDATE accounting_entries SET entry_date = '2028-05-01' WHERE id = '00000000-0000-0000-0000-0000000e0003'$q$);

-- Without drafts it can be closed; then nothing about it changes and no
-- entry can be created in it or moved into it.
UPDATE accounting_entries SET fiscal_year_id = '00000000-0000-0000-0000-0000000f2028', entry_date = '2028-05-01'
WHERE id = '00000000-0000-0000-0000-0000000e0003';
UPDATE accounting_fiscal_years SET status = 'closed', closed_at = now(),
       closed_by_id = '00000000-0000-0000-0000-000000000001'
WHERE id = '00000000-0000-0000-0000-0000000f2027';
SELECT pg_temp.must_fail('changing a closed fiscal year',
    $q$UPDATE accounting_fiscal_years SET end_date = '2027-12-30' WHERE id = '00000000-0000-0000-0000-0000000f2027'$q$);
SELECT pg_temp.must_fail('reopening a closed fiscal year',
    $q$UPDATE accounting_fiscal_years SET status = 'open', closed_at = NULL, closed_by_id = NULL
       WHERE id = '00000000-0000-0000-0000-0000000f2027'$q$);
SELECT pg_temp.must_fail('a draft in a closed fiscal year',
    $q$INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, created_by_id)
       VALUES ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-0000000f2027', '2027-06-01',
               '00000000-0000-0000-0000-000000000001')$q$);
SELECT pg_temp.must_fail('moving a draft into a closed fiscal year',
    $q$UPDATE accounting_entries SET fiscal_year_id = '00000000-0000-0000-0000-0000000f2027', entry_date = '2027-05-01'
       WHERE id = '00000000-0000-0000-0000-0000000e0003'$q$);

-- A draft can still be deleted, lines included.
INSERT INTO accounting_entry_lines (entry_id, line_no, account_id, debit, credit)
VALUES ('00000000-0000-0000-0000-0000000e0003', 1, '00000000-0000-0000-0000-00000000a400', 10, 0);
DELETE FROM accounting_entries WHERE id = '00000000-0000-0000-0000-0000000e0003';

DO $$ BEGIN RAISE NOTICE 'all accounting trigger checks passed'; END $$;

ROLLBACK;
