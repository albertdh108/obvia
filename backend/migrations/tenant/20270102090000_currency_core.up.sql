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

-- Foreign currencies, the part of the core (docs/currency.md, backlog 13).
-- Every document and entry line gets the minimal invariant: its currency
-- and, where it differs from the company currency, the rate and the
-- amounts in company currency. Rates, the ECB feed, the exchange
-- difference accounts and the screens are in the crate obvia-currency
-- (migration 20270102100000). Everything that exists gets the company
-- currency and rate 1, so nothing changes for it. No row is updated:
-- columns are added with their default, the posted and final rows stay
-- as they are (their triggers forbid any change).

-- ISO 4217 minor units. The upstream list has the codes and numbers; the
-- decimals default to 2. HUF has 2 for accounting (ISO 4217); cash is
-- rounded to 5 forint since 1 March 2008 (2007. évi LXVII. törvény,
-- the withdrawal of the 1 and 2 forint coins), kept as cash_rounding.
ALTER TABLE currencies
    ADD COLUMN decimals smallint NOT NULL DEFAULT 2 CHECK (decimals BETWEEN 0 AND 4),
    ADD COLUMN cash_rounding numeric(10, 4) CHECK (cash_rounding > 0);

INSERT INTO currencies (code, number, name) VALUES
    ('BYN', '933', 'Fehérorosz Rubel'),
    ('SLE', '925', 'Sierra Leone-i Leone'),
    ('UYW', '927', 'Uruguayi Bérindex Egység'),
    ('VED', '926', 'Venezuelai Digitális Bolívar'),
    ('VES', '928', 'Venezuelai Bolívar Soberano'),
    ('ZWG', '924', 'Zimbabwei Arany')
ON CONFLICT (code) DO NOTHING;

UPDATE currencies SET decimals = 0
WHERE code IN ('BIF', 'CLP', 'DJF', 'GNF', 'ISK', 'JPY', 'KMF', 'KRW', 'PYG', 'RWF', 'UGX',
               'UYI', 'VND', 'VUV', 'XAF', 'XOF', 'XPF');
UPDATE currencies SET decimals = 3
WHERE code IN ('BHD', 'IQD', 'JOD', 'KWD', 'LYD', 'OMR', 'TND');
UPDATE currencies SET decimals = 4 WHERE code IN ('CLF', 'UYW');
UPDATE currencies SET cash_rounding = 5 WHERE code = 'HUF';

-- The company currency: one row. Derived here from the company's country
-- the way the packs set it (countries/<cc>/setup.json: forint for HU,
-- euro elsewhere and for a company of unknown country); onboarding sets
-- it from the chosen pack. It cannot change once an entry is posted.
CREATE TABLE company_currency (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    currency_code varchar(3) NOT NULL REFERENCES currencies (code),
    updated_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO company_currency (currency_code)
SELECT CASE WHEN (SELECT country_code FROM company_country) = 'HU' THEN 'HUF' ELSE 'EUR' END;

CREATE OR REPLACE FUNCTION company_currency_code() RETURNS varchar
    LANGUAGE sql STABLE AS
$$
SELECT coalesce((SELECT currency_code FROM company_currency), 'EUR')::varchar
$$;

CREATE OR REPLACE FUNCTION company_currency_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' OR NEW.currency_code IS DISTINCT FROM OLD.currency_code THEN
        PERFORM 1 FROM accounting_entries WHERE status = 'posted' LIMIT 1;
        IF FOUND THEN
            RAISE EXCEPTION 'the company currency cannot change once an entry is posted'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER company_currency_guard
    BEFORE UPDATE OR DELETE ON company_currency
    FOR EACH ROW EXECUTE FUNCTION company_currency_guard();

-- Documents: the document currency, the rate (units of the document
-- currency for one unit of the company currency, as Odoo and the ECB
-- quote it: 1 EUR = 1.0850 USD), the date of that rate and whether it was
-- typed (agreed between the parties, WBTW art. 27 §2) rather than taken
-- from the rate table.
ALTER TABLE quotes
    ADD COLUMN currency_code varchar(3) NOT NULL DEFAULT company_currency_code() REFERENCES currencies (code),
    ADD COLUMN currency_rate numeric(30, 18) NOT NULL DEFAULT 1 CHECK (currency_rate > 0),
    ADD COLUMN currency_rate_date date,
    ADD COLUMN currency_rate_manual boolean NOT NULL DEFAULT false;

ALTER TABLE sales_orders
    ADD COLUMN currency_code varchar(3) NOT NULL DEFAULT company_currency_code() REFERENCES currencies (code),
    ADD COLUMN currency_rate numeric(30, 18) NOT NULL DEFAULT 1 CHECK (currency_rate > 0),
    ADD COLUMN currency_rate_date date,
    ADD COLUMN currency_rate_manual boolean NOT NULL DEFAULT false;

ALTER TABLE purchase_orders
    ADD COLUMN currency_rate numeric(30, 18) NOT NULL DEFAULT 1 CHECK (currency_rate > 0),
    ADD COLUMN currency_rate_date date,
    ADD COLUMN currency_rate_manual boolean NOT NULL DEFAULT false;

-- Invoices and purchase invoices also keep their totals in company
-- currency once final (NULL: the document is in company currency, the
-- totals are the same). The check reads only the row (rate 1: company
-- currency), not company_currency: a restore (pg_restore) copies the rows
-- with an empty search_path and before that table may be filled.
ALTER TABLE invoices
    ADD COLUMN currency_code varchar(3) NOT NULL DEFAULT company_currency_code() REFERENCES currencies (code),
    ADD COLUMN currency_rate numeric(30, 18) NOT NULL DEFAULT 1 CHECK (currency_rate > 0),
    ADD COLUMN currency_rate_date date,
    ADD COLUMN currency_rate_manual boolean NOT NULL DEFAULT false,
    ADD COLUMN total_net_company numeric(15, 2),
    ADD COLUMN total_vat_company numeric(15, 2),
    ADD COLUMN total_company numeric(15, 2),
    ADD CONSTRAINT invoices_company_totals_check
        CHECK (status = 'draft' OR currency_rate = 1 OR total_company IS NOT NULL);

ALTER TABLE purchase_invoices
    ADD COLUMN currency_code varchar(3) NOT NULL DEFAULT company_currency_code() REFERENCES currencies (code),
    ADD COLUMN currency_rate numeric(30, 18) NOT NULL DEFAULT 1 CHECK (currency_rate > 0),
    ADD COLUMN currency_rate_date date,
    ADD COLUMN currency_rate_manual boolean NOT NULL DEFAULT false,
    ADD COLUMN total_net_company numeric(15, 2),
    ADD COLUMN total_vat_company numeric(15, 2),
    ADD COLUMN total_deductible_vat_company numeric(15, 2),
    ADD COLUMN total_company numeric(15, 2),
    ADD CONSTRAINT purchase_invoices_company_totals_check
        CHECK (status = 'draft' OR currency_rate = 1 OR total_company IS NOT NULL);

-- Entry lines stay in company currency (debit, credit); a line of a
-- foreign document also keeps its amount in that currency, signed
-- (debit positive), as Odoo's amount_currency.
ALTER TABLE accounting_entry_lines
    ADD COLUMN currency_code varchar(3) REFERENCES currencies (code),
    ADD COLUMN amount_currency numeric(15, 2),
    ADD CONSTRAINT accounting_entry_lines_currency_check
        CHECK ((currency_code IS NULL) = (amount_currency IS NULL));

-- A bank journal may hold an account in another currency (NULL: the
-- company currency); its statements carry that currency and the rate of
-- their date.
ALTER TABLE accounting_journals
    ADD COLUMN currency_code varchar(3) REFERENCES currencies (code);

ALTER TABLE bank_statements
    ADD COLUMN currency_code varchar(3) NOT NULL DEFAULT company_currency_code() REFERENCES currencies (code),
    ADD COLUMN currency_rate numeric(30, 18) NOT NULL DEFAULT 1 CHECK (currency_rate > 0),
    ADD COLUMN currency_rate_date date;

-- An allocation: `amount` in the currency of the bank line (as before),
-- `amount_company` its value in company currency, `amount_currency` what
-- it settles in the currency of the document, and the realised exchange
-- difference in company currency (positive: a gain). NULL: the same as
-- `amount` (everything in company currency).
ALTER TABLE bank_allocations
    ADD COLUMN amount_currency numeric(15, 2),
    ADD COLUMN amount_company numeric(15, 2),
    ADD COLUMN exchange_difference numeric(15, 2) NOT NULL DEFAULT 0;

-- The lines of an opening balance: an open item in another currency
-- carries its code and the amount still open in it.
ALTER TABLE opening_balance_lines
    ADD COLUMN currency_code varchar(3) REFERENCES currencies (code),
    ADD COLUMN amount_currency numeric(15, 2),
    ADD CONSTRAINT opening_balance_lines_currency_check
        CHECK ((currency_code IS NULL) = (amount_currency IS NULL) AND (amount_currency IS NULL OR amount_currency > 0));

-- Open items of an opening balance or an import in another currency:
-- `amount` stays the company-currency value that was booked.
ALTER TABLE opening_items
    ADD COLUMN currency_code varchar(3) REFERENCES currencies (code),
    ADD COLUMN amount_currency numeric(15, 2) CHECK (amount_currency > 0),
    ADD CONSTRAINT opening_items_currency_check
        CHECK ((currency_code IS NULL) = (amount_currency IS NULL));

-- Open amounts: `open_amount` in the document currency (as before for a
-- document in company currency); new at the end, the currency and the
-- open amount in company currency (the carrying value: the amount at the
-- document rate minus the allocations at that rate). A document whose
-- open amount in its currency is nothing has nothing open in company
-- currency either: the exchange difference took the rest.
CREATE OR REPLACE VIEW invoice_open_amounts AS
WITH docs AS (
    SELECT i.id, i.kind, coalesce(i.credited_invoice_id, i.id) AS group_id, i.total AS amount,
           coalesce(i.total_company, i.total) AS amount_company,
           coalesce((SELECT sum(coalesce(a.amount_currency, a.amount))
                     FROM bank_allocations a WHERE a.invoice_id = i.id), 0) AS allocated,
           coalesce((SELECT sum(coalesce(a.amount_company, a.amount) - a.exchange_difference)
                     FROM bank_allocations a WHERE a.invoice_id = i.id), 0) AS allocated_company,
           i.currency_code
    FROM invoices i
    WHERE i.status = 'final'
), groups AS (
    SELECT group_id,
           sum(CASE WHEN kind = 'invoice' THEN amount ELSE -amount END) - sum(allocated) AS open,
           sum(CASE WHEN kind = 'invoice' THEN amount_company ELSE -amount_company END)
               - sum(allocated_company) AS open_company
    FROM docs GROUP BY group_id
), amounts AS (
    SELECT d.id, d.amount, d.allocated, d.currency_code,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open, 0)
                ELSE least(d.amount + d.allocated, greatest(-g.open, 0)) END AS open_amount,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open_company, 0)
                ELSE least(d.amount_company + d.allocated_company, greatest(-g.open_company, 0))
               END AS open_company
    FROM docs d JOIN groups g ON g.group_id = d.group_id
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN allocated = 0 THEN 'open'
            ELSE 'partial' END AS payment_status,
       currency_code,
       (CASE WHEN open_amount = 0 THEN 0 ELSE open_company END)::numeric(15, 2) AS open_amount_company
FROM amounts;

CREATE OR REPLACE VIEW purchase_invoice_open_amounts AS
WITH docs AS (
    SELECT p.id, p.kind, coalesce(p.credited_invoice_id, p.id) AS group_id,
           CASE WHEN p.reverse_charge THEN p.total_net ELSE p.total END AS amount,
           CASE WHEN p.reverse_charge THEN coalesce(p.total_net_company, p.total_net)
                ELSE coalesce(p.total_company, p.total) END AS amount_company,
           coalesce((SELECT sum(coalesce(a.amount_currency, a.amount)) FROM bank_allocations a
                     WHERE a.purchase_invoice_id = p.id), 0) AS allocated,
           coalesce((SELECT sum(coalesce(a.amount_company, a.amount) - a.exchange_difference)
                     FROM bank_allocations a WHERE a.purchase_invoice_id = p.id), 0)
               AS allocated_company,
           p.currency_code
    FROM purchase_invoices p
    WHERE p.status = 'final'
), groups AS (
    SELECT group_id,
           sum(CASE WHEN kind = 'invoice' THEN amount ELSE -amount END) + sum(allocated) AS open,
           sum(CASE WHEN kind = 'invoice' THEN amount_company ELSE -amount_company END)
               + sum(allocated_company) AS open_company
    FROM docs GROUP BY group_id
), amounts AS (
    SELECT d.id, d.amount, d.allocated, d.currency_code,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open, 0)
                ELSE least(d.amount - d.allocated, greatest(-g.open, 0)) END AS open_amount,
           CASE WHEN d.kind = 'invoice' THEN greatest(g.open_company, 0)
                ELSE least(d.amount_company - d.allocated_company, greatest(-g.open_company, 0))
               END AS open_company
    FROM docs d JOIN groups g ON g.group_id = d.group_id
)
SELECT id, open_amount::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount = 0 THEN 'paid'
            WHEN allocated = 0 THEN 'open'
            ELSE 'partial' END AS payment_status,
       currency_code,
       (CASE WHEN open_amount = 0 THEN 0 ELSE open_company END)::numeric(15, 2) AS open_amount_company
FROM amounts;

-- Open items keep `open_amount` in company currency (their `amount` is);
-- new: the currency and the open amount in it.
CREATE OR REPLACE VIEW opening_item_open_amounts AS
WITH amounts AS (
    SELECT o.id, o.amount,
           greatest(o.amount - coalesce((SELECT sum(CASE WHEN o.incoming
                                                         THEN coalesce(a.amount_company, a.amount) - a.exchange_difference
                                                         ELSE -(coalesce(a.amount_company, a.amount) - a.exchange_difference) END)
                                         FROM bank_allocations a WHERE a.opening_item_id = o.id), 0),
                    0) AS open_amount,
           coalesce(o.currency_code, company_currency_code()) AS currency_code,
           greatest(coalesce(o.amount_currency, o.amount)
                        - coalesce((SELECT sum(CASE WHEN o.incoming THEN coalesce(a.amount_currency, a.amount)
                                                    ELSE -coalesce(a.amount_currency, a.amount) END)
                                    FROM bank_allocations a WHERE a.opening_item_id = o.id), 0),
                    0) AS open_amount_currency
    FROM opening_items o
)
SELECT id, (CASE WHEN open_amount_currency = 0 THEN 0 ELSE open_amount END)::numeric(15, 2) AS open_amount,
       CASE WHEN open_amount_currency = 0 THEN 'paid'
            WHEN open_amount = amount THEN 'open'
            ELSE 'partial' END AS payment_status,
       currency_code,
       open_amount_currency::numeric(15, 2) AS open_amount_currency
FROM amounts;

-- invoice.paid: the open amount of the group in the document currency.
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
               - COALESCE((SELECT sum(coalesce(a.amount_currency, a.amount))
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
