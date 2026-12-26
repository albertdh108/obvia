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

-- Back to euro-only documents. Works on a database that was used: the
-- books stay as they are (every entry line is in company currency); what
-- goes is the document currency, the rates and the foreign amounts of
-- documents, lines and allocations. No audit row is touched. The views and
-- the outbox function return to their earlier form.

CREATE OR REPLACE FUNCTION outbox_invoice_paid(p_invoice uuid) RETURNS void
    LANGUAGE plpgsql AS
$$
DECLARE
    inv  invoices%ROWTYPE;
    open numeric;
BEGIN
    IF NOT outbox_wanted('invoice.paid')
        OR EXISTS (SELECT 1 FROM outbox_once WHERE event_type = 'invoice.paid' AND aggregate_id = p_invoice) THEN
        RETURN;
    END IF;
    SELECT * INTO inv FROM invoices WHERE id = p_invoice AND kind = 'invoice' AND status = 'final';
    IF NOT FOUND THEN
        RETURN;
    END IF;
    SELECT COALESCE(sum(CASE WHEN d.kind = 'invoice' THEN d.total ELSE -d.total END), 0)
               - COALESCE((SELECT sum(a.amount)
                           FROM bank_allocations a
                                    JOIN invoices g ON g.id = a.invoice_id
                           WHERE COALESCE(g.credited_invoice_id, g.id) = p_invoice
                             AND g.status = 'final'), 0)
    INTO open
    FROM invoices d
    WHERE COALESCE(d.credited_invoice_id, d.id) = p_invoice
      AND d.status = 'final';
    IF open <= 0 THEN
        INSERT INTO outbox_once (event_type, aggregate_id) VALUES ('invoice.paid', p_invoice)
        ON CONFLICT DO NOTHING;
        IF FOUND THEN
            PERFORM outbox_emit('invoice.paid', 'invoice', p_invoice,
                                jsonb_build_object('id', inv.id, 'number', inv.number, 'year', inv.year,
                                                   'customer_id', inv.customer_id, 'total', inv.total));
        END IF;
    END IF;
END
$$;

DROP VIEW opening_item_open_amounts;
CREATE VIEW opening_item_open_amounts AS
WITH amounts AS (
    SELECT o.id, o.amount,
           greatest(o.amount - coalesce((SELECT sum(CASE WHEN o.incoming THEN a.amount ELSE -a.amount END)
                                         FROM bank_allocations a WHERE a.opening_item_id = o.id), 0),
                    0) AS open_amount
    FROM opening_items o
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN open_amount = amount THEN 'open'
            ELSE 'partial' END AS payment_status
FROM amounts;

DROP VIEW purchase_invoice_open_amounts;
CREATE VIEW purchase_invoice_open_amounts AS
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

DROP VIEW invoice_open_amounts;
CREATE VIEW invoice_open_amounts AS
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

ALTER TABLE opening_items
    DROP CONSTRAINT opening_items_currency_check,
    DROP COLUMN amount_currency,
    DROP COLUMN currency_code;

ALTER TABLE bank_allocations
    DROP COLUMN exchange_difference,
    DROP COLUMN amount_company,
    DROP COLUMN amount_currency;

ALTER TABLE bank_statements
    DROP COLUMN currency_rate_date,
    DROP COLUMN currency_rate,
    DROP COLUMN currency_code;

ALTER TABLE accounting_journals DROP COLUMN currency_code;

ALTER TABLE accounting_entry_lines
    DROP CONSTRAINT accounting_entry_lines_currency_check,
    DROP COLUMN amount_currency,
    DROP COLUMN currency_code;

ALTER TABLE purchase_invoices
    DROP CONSTRAINT purchase_invoices_company_totals_check,
    DROP COLUMN total_company,
    DROP COLUMN total_deductible_vat_company,
    DROP COLUMN total_vat_company,
    DROP COLUMN total_net_company,
    DROP COLUMN currency_rate_manual,
    DROP COLUMN currency_rate_date,
    DROP COLUMN currency_rate,
    DROP COLUMN currency_code;

ALTER TABLE invoices
    DROP CONSTRAINT invoices_company_totals_check,
    DROP COLUMN total_company,
    DROP COLUMN total_vat_company,
    DROP COLUMN total_net_company,
    DROP COLUMN currency_rate_manual,
    DROP COLUMN currency_rate_date,
    DROP COLUMN currency_rate,
    DROP COLUMN currency_code;

ALTER TABLE purchase_orders
    DROP COLUMN currency_rate_manual,
    DROP COLUMN currency_rate_date,
    DROP COLUMN currency_rate;

ALTER TABLE sales_orders
    DROP COLUMN currency_rate_manual,
    DROP COLUMN currency_rate_date,
    DROP COLUMN currency_rate,
    DROP COLUMN currency_code;

ALTER TABLE quotes
    DROP COLUMN currency_rate_manual,
    DROP COLUMN currency_rate_date,
    DROP COLUMN currency_rate,
    DROP COLUMN currency_code;

DROP TRIGGER company_currency_guard ON company_currency;
DROP FUNCTION company_currency_guard();
DROP TABLE company_currency;
DROP FUNCTION company_currency_code();

-- The added codes stay: products, prices or documents may use them.
ALTER TABLE currencies
    DROP COLUMN cash_rounding,
    DROP COLUMN decimals;

ALTER TABLE opening_balance_lines
    DROP CONSTRAINT opening_balance_lines_currency_check,
    DROP COLUMN amount_currency,
    DROP COLUMN currency_code;
