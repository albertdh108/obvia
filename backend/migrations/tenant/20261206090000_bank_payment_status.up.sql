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

-- Payment status from the payments only: nothing allocated to the document
-- is open, open amount 0 is paid, anything else partial. A credit note
-- lowers the open amount but does not make an invoice partly paid.

CREATE OR REPLACE VIEW invoice_open_amounts AS
WITH docs AS (
    SELECT i.id, i.kind, coalesce(i.credited_invoice_id, i.id) AS group_id, i.total AS amount,
           coalesce((SELECT sum(a.amount) FROM bank_allocations a WHERE a.invoice_id = i.id), 0)
               AS allocated
    FROM invoices i
    WHERE i.status = 'final'
), groups AS (
    SELECT group_id,
           sum(CASE WHEN kind = 'invoice' THEN amount ELSE -amount END) - sum(allocated) AS open
    FROM docs GROUP BY group_id
), amounts AS (
    SELECT d.id, d.amount, d.allocated,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open, 0)
                ELSE least(d.amount + d.allocated, greatest(-g.open, 0)) END AS open_amount
    FROM docs d JOIN groups g ON g.group_id = d.group_id
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN allocated = 0 THEN 'open'
            ELSE 'partial' END AS payment_status
FROM amounts;

-- The same for purchases, where money goes out: what the company still
-- owes is the amount to pay (net with reverse charge) minus credit notes
-- plus the allocations (payments out are negative, refunds in positive).
CREATE OR REPLACE VIEW purchase_invoice_open_amounts AS
WITH docs AS (
    SELECT p.id, p.kind, coalesce(p.credited_invoice_id, p.id) AS group_id,
           CASE WHEN p.reverse_charge THEN p.total_net ELSE p.total END AS amount,
           coalesce((SELECT sum(a.amount) FROM bank_allocations a
                     WHERE a.purchase_invoice_id = p.id), 0) AS allocated
    FROM purchase_invoices p
    WHERE p.status = 'final'
), groups AS (
    SELECT group_id,
           sum(CASE WHEN kind = 'invoice' THEN amount ELSE -amount END) + sum(allocated) AS open
    FROM docs GROUP BY group_id
), amounts AS (
    SELECT d.id, d.amount, d.allocated,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open, 0)
                ELSE least(d.amount - d.allocated, greatest(-g.open, 0)) END AS open_amount
    FROM docs d JOIN groups g ON g.group_id = d.group_id
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN allocated = 0 THEN 'open'
            ELSE 'partial' END AS payment_status
FROM amounts;
