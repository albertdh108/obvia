# Quotes, invoices and credit notes

Design of sales documents: quotes, invoices and credit notes that post
themselves in the accounting core (`docs/accounting.md`). General, following
Belgian law where it applies (VAT Code art. 53 and royal decree no. 1, art. 5:
content of an invoice; gap-free numbering in one or more series). Peppol
(electronic invoices) is a later step and builds on these documents.

## Decisions

1. **Numbering.** One series per calendar year shared by invoices and credit
   notes, gap-free, given when a document is made final: `2027/00001`.
   Quotes have their own yearly series: `O2027/00001`. Lists can show only
   invoices or only credit notes.
2. **Language.** A customer has a language (hu, en, nl, fr). Documents, their
   PDF and their e-mail use the customer's language; when the customer has
   none, the company language (see settings), else Dutch.
3. **Payment term.** Company setting, default 30 days. A customer may have
   its own term. The due date is the invoice date plus the term and can be
   changed on the invoice.
4. **Prices.** Always entered excluding VAT. For a private customer
   (`customer_type = natural`) screens and PDF show line prices and totals
   including VAT; for a business customer excluding VAT. The VAT breakdown per
   rate is always shown.
5. **Discount.** Per line, either a percentage or an amount (excl. VAT) per
   line.
6. **PDF and e-mail.** Quotes and invoices have a PDF and can be e-mailed to
   the customer from Obvia (with the PDF attached). Without mail settings the
   e-mail is not sent and the user is told so.

## Calculation

Per line: `gross = quantity × unit_price` (unit price up to 4 decimals),
`discount = gross × percent / 100` or the discount amount, `net = gross −
discount`, rounded to cents (half away from zero). The net can not be
negative. VAT is calculated per VAT rate on the sum of the nets of that rate,
rounded to cents. Total excl. VAT = sum of nets; total VAT = sum of VAT per
rate; total incl. VAT = both. The amounts incl. VAT shown to private
customers per line are `net × (1 + rate)` rounded for display only; the
totals are always the per-rate calculation above. Exempt, reverse-charge,
intra-Community and export rates (no rate applies) have 0 VAT and their
legal mention is printed on the document.

## Currency

An invoice or credit note may be in another active currency
(`currency.md`): `currency_code`, `currency_rate` (units per unit of
company currency) and its date are stored, the rate is taken from the
table at the invoice date unless one was typed (the agreed rate, WBTW art.
27 §2). The VAT is computed on each tax's base converted once, and the
company totals are stored in `total_net_company`, `total_vat_company` and
`total_company`. A credit note takes the rate of the invoice it credits.
The margin scheme is invoiced in company currency only.

## Posting

Making an invoice final posts a journal entry in the sales journal of the
settings, in the same transaction as the number:

| Line | Account | Debit | Credit |
|---|---|---|---|
| Customer | receivable account of the settings (400), with `customer_id` | total incl. VAT | |
| Revenue, grouped per account | the product's or the settings' revenue account (700) | | nets |
| VAT, one line per rate with VAT | the tax rate's account, else the settings' VAT account (451) | | VAT |

A credit note posts the same with debit and credit swapped. The entry's
description is the document number and customer name; the document keeps
the id of its entry. Making final fails (and nothing is saved) when the
settings are incomplete, there is no open fiscal year for the date, or the
document has no lines.

## Immutability

A final invoice or credit note never changes (database triggers, like the
journal entries): no update of the document or its lines, no delete. A
mistake is corrected with a credit note. At making final, the seller (owner
profile: name, address, VAT number) and the customer (name, address, VAT
number, type, language) are copied into the document, so later changes to
the customer do not change an issued invoice.

## Database (tenant migration)

```sql
CREATE TABLE invoicing_settings (            -- exactly one row
    id                     uuid PRIMARY KEY DEFAULT uuidv7(),
    payment_days           integer NOT NULL DEFAULT 30 CHECK (payment_days BETWEEN 0 AND 365),
    quote_validity_days    integer NOT NULL DEFAULT 30 CHECK (quote_validity_days BETWEEN 1 AND 365),
    language               varchar(2) NOT NULL DEFAULT 'nl' CHECK (language IN ('hu', 'en', 'nl', 'fr')),
    sales_journal_id       uuid REFERENCES accounting_journals (id),
    receivable_account_id  uuid REFERENCES accounting_accounts (id),
    revenue_account_id     uuid REFERENCES accounting_accounts (id),
    vat_account_id         uuid REFERENCES accounting_accounts (id),
    updated_at             timestamptz NOT NULL DEFAULT now()
);

ALTER TABLE customers ADD COLUMN language varchar(2) CHECK (language IN ('hu', 'en', 'nl', 'fr'));
ALTER TABLE customers ADD COLUMN payment_days integer CHECK (payment_days BETWEEN 0 AND 365);
ALTER TABLE products  ADD COLUMN sale_price numeric(15, 4);
ALTER TABLE products  ADD COLUMN default_tax_id uuid REFERENCES taxes (id);
ALTER TABLE products  ADD COLUMN revenue_account_id uuid REFERENCES accounting_accounts (id);
ALTER TABLE taxes     ADD COLUMN account_id uuid REFERENCES accounting_accounts (id);

CREATE TABLE quotes (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    number        integer,                 -- yearly series, set when the quote is issued
    year          integer,
    customer_id   uuid NOT NULL REFERENCES customers (id),
    quote_date    date NOT NULL,
    valid_until   date NOT NULL,
    language      varchar(2) NOT NULL,
    status        varchar(20) NOT NULL DEFAULT 'draft'
                  CHECK (status IN ('draft', 'issued', 'accepted', 'rejected', 'invoiced')),
    notes         text NOT NULL DEFAULT '',
    created_by_id uuid NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (year, number)
);

CREATE TABLE invoices (
    id                    uuid PRIMARY KEY DEFAULT uuidv7(),
    kind                  varchar(20) NOT NULL CHECK (kind IN ('invoice', 'credit_note')),
    number                integer,         -- shared yearly series, set when final
    year                  integer,
    customer_id           uuid NOT NULL REFERENCES customers (id),
    invoice_date          date NOT NULL,
    due_date              date NOT NULL,
    language              varchar(2) NOT NULL,
    status                varchar(20) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'final')),
    credited_invoice_id   uuid REFERENCES invoices (id),   -- credit notes
    quote_id              uuid REFERENCES quotes (id),
    structured_reference  varchar(20),     -- +++123/4567/89012+++, set when final
    seller                jsonb,           -- copy at making final
    customer              jsonb,           -- copy at making final
    total_net             numeric(15, 2),  -- stored when final
    total_vat             numeric(15, 2),
    total                 numeric(15, 2),
    journal_entry_id      uuid REFERENCES accounting_entries (id),
    notes                 text NOT NULL DEFAULT '',
    finalized_at          timestamptz,
    finalized_by_id       uuid REFERENCES users (id),
    created_by_id         uuid NOT NULL REFERENCES users (id),
    created_at            timestamptz NOT NULL DEFAULT now(),
    updated_at            timestamptz NOT NULL DEFAULT now(),
    UNIQUE (year, number),
    CHECK ((kind = 'credit_note') = (credited_invoice_id IS NOT NULL)),
    CHECK ((status = 'final') = (number IS NOT NULL)),
    CHECK ((status = 'final') = (journal_entry_id IS NOT NULL))
);

-- quote_lines and invoice_lines have the same columns:
--   id, quote_id / invoice_id (ON DELETE CASCADE), line_no, product_id NULL,
--   service_id NULL, description varchar(500) NOT NULL, quantity numeric(15,3) > 0,
--   unit_price numeric(15,4) >= 0, discount_type ('none', 'percent', 'amount'),
--   discount_value numeric(15,4) >= 0 (percent <= 100), tax_id NOT NULL,
--   net numeric(15,2) NOT NULL (calculated by the server), UNIQUE (parent, line_no)
```

Numbers come from `document_counters` (`document_type` `invoice` and
`quote`, per year), taken with the row locked in the transaction that makes
the document final or issues the quote.

Triggers: final invoices and their lines cannot be updated or deleted (only
the update from draft to final is allowed); an invoice can only become
final when it has lines; a credit note's credited invoice must be final.

Structured reference (Belgian "OGM"): 10 digits = year (4) + number (6),
check = the 10 digits mod 97 (97 when 0), written `+++DDD/DDDD/DDDCC+++`.

## API

Same conventions as the accounting modules. Amounts are strings; the server
calculates every net and total, the client only shows them.

| Path | Methods |
|---|---|
| `/api/invoicing_settings` | GET `/get`, PUT `/update` |
| `/api/quotes` | `get`, `list` (filter customer, status, date), `create`, `update` (draft only), `delete` (draft only), POST `/issue` (number, status issued), POST `/set_status` (`accepted`, `rejected`), POST `/to_invoice` (creates a draft invoice from the quote, status invoiced; refused once the quote has an order), POST `/confirm` (a confirmed order, `sales-orders.md`), GET `/print` (PDF), POST `/send` (`{ id, to }`) |
| `/api/invoices` | `get`, `list` (filter `kind`, customer, status, date, unpaid later), `create`, `update` (draft only), `delete` (draft only), POST `/finalize` (`{ id, updated_at }`, 409 when changed), POST `/credit` (`{ id }`: draft credit note with the lines of a final invoice), GET `/print` (PDF), POST `/send` (`{ id, to }`) |

A document returns its lines with the calculated `net`, `vat_rate`,
`unit_price_incl`, `discount_value_incl` and `net_incl` (display), and the totals `total_net`, `total_vat`, `total`,
`vat_breakdown: [{ tax_id, description, rate, base, vat, legal_text }]`,
plus `display_number`, `customer_name`, `customer_type`, `language`,
`structured_reference` and, when final, `journal_entry_id` and
`journal_entry_display_number`; a final invoice also returns `seller_copy`
and `customer_copy`.

Customer, product and tax endpoints get the new fields (`language`,
`payment_days`; `sale_price`, `default_tax_id`, `revenue_account_id`;
`account_id`).

## Implementation notes

Choices made while building the server, beyond or different from the design
above:

- **Settings.** The migration creates the single settings row. Besides the
  payment term, quote validity, language, journal and accounts it holds the
  seller's IBAN and BIC (checked, printed with the structured reference).
- **Tax copies.** Each line keeps a copy of its tax rate, name and legal
  mention (`vat_rate`, `tax_label`, `legal_text`) from when it was saved, so
  a later change of a tax never changes an issued document. Copying a quote
  to an invoice or an invoice to a credit note keeps those copies.
- **Numbers.** `document_counters` types `invoice` (shared by invoices and
  credit notes) and `quote`, per year of the document date.
- **Defaults.** Empty language: the customer's, else the settings' (default
  `nl`). Empty due date / valid-until date: document date plus the customer's
  term (else the settings') / the quote validity.
- **Making final** also refuses a zero total, an inactive sales journal, an
  account that is inactive or does not allow posting, a deleted or inactive
  tax (invoices) and a deleted customer. The seller copy also holds e-mail,
  phone, website, IBAN and BIC. The copied addresses are written in the
  document's language.
- **Credit notes.** Only a final invoice (not a credit note) can be credited
  (also enforced by the trigger), more than once (partial credits: the
  draft's lines can be edited). The draft is dated today, due today, and
  keeps the customer of the invoice. Its lines may only use the taxes of the
  invoice, with the invoice's VAT copies (even when the tax was changed or
  switched off since). Making it final fails when the final credit notes of
  the invoice, this one included, exceed the invoice per VAT rate (base or
  VAT).
- **Chronological series.** Making final fails when the date is before the
  date of the last final invoice or credit note of that year; the trigger
  refuses a higher number with an earlier date.
- **Amount limits.** A line net or document total that does not fit
  `numeric(15, 2)` is a field error (`line_errors[i].quantity`, `lines`).
- **Private customers.** `unit_price_incl` has four decimals;
  `discount_value_incl` is an amount discount with VAT (a percentage stays
  as is); `net_incl` has cents. The PDF prints these for private customers.
- **Quotes.** `set_status` moves between issued, accepted and rejected.
  Deleting the draft invoice made from a quote sets the quote back to
  accepted.
- **Lists.** Filters: quotes on `customer_id`, `customer_name`, `status`,
  `display_number`, `quote_date`; invoices also on `kind`, with
  `invoice_date`. A date filter matches text, so `2027-01` gives January.
- **E-mail.** Only an issued quote or a final invoice is sent. Empty `to`:
  the customer's e-mail. Without mail settings the message is only logged
  (dry run) and the answer is 422 with "mail is not set up; download the
  PDF".

## PDF

Typst templates `quote_view.typ` and `invoice_view.typ`, rendered in the
document's language (the server runs the rendering in that language, not the
request's). Content: seller name, address, VAT number, website; customer
name, address, VAT number; document type and number, date, due date or
valid-until date, the structured reference and the seller's bank account
when known; lines (description, quantity, unit price, discount, VAT rate,
amount; incl. or excl. VAT as decided above); VAT breakdown per rate with
the legal mentions; totals. A credit note mentions the invoice it credits.

## Screens

New menu group "Sales": Quotes, Invoices (filter all / invoices / credit
notes, status), and "Invoicing" in the settings (payment term, quote
validity, company language, sales journal and the three accounts). The
document form: customer, dates, language (prefilled from the customer),
lines table (product or service or free text, description, quantity, unit
price, discount type and value, VAT rate, amount), totals with VAT per rate;
buttons Save, Issue / Make final (with a confirmation that a final invoice
cannot be changed), PDF, Send, Credit. Customer form: language and payment
term; product form: sale price, VAT rate, revenue account; tax form: VAT
account.
