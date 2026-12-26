# Suppliers and purchase invoices

Design of purchase invoices that post themselves in the accounting core
(`docs/accounting.md`), with the same rules as the sales documents
(`docs/invoicing.md`). Belgian law followed where it applies (deductible VAT,
reverse charge on intra-Community acquisitions).

## Decisions (owner, 3 Dec 2026)

1. **One contact list.** The existing customers become contacts with two
   flags, `is_customer` (default true) and `is_supplier` (default false). The
   same company can be both. Supplier fields: IBAN, BIC, default expense
   account; language and payment term already exist.
2. **Entry by hand.** A purchase invoice is typed in and the supplier's PDF
   is attached (Peppol reception comes later, see `docs/open-points.md`).
3. **Expense account** per supplier, prefilled on each line and changeable
   per line.
4. **Belgian, EU and non-EU suppliers.** Belgian and EU are handled now;
   imports from outside the EU are entered like a Belgian purchase without
   VAT; the import VAT comes from the customs declaration linked to the
   invoice (`docs/vat-regimes.md`).
5. **Deductible percentage** per line, default 100 %.
6. **Draft, then final.** No approval step (later, see open points).
7. **Stock link through purchase orders** (25 Dec 2026): a bill made from a
   purchase order, or a draft linked to one, carries the order line on each
   line; over-billing is refused, the price is checked against the order,
   and the price difference against the stock valuation is booked when the
   bill is made final (`docs/purchase-orders.md`).

## Rules

- **Own number** at making final: a yearly series `AAN/2027/00001` (prefix
  from the purchase journal code) from `document_counters`
  (`purchase_invoice`), gap-free, in the same transaction as the posting.
- **Supplier's number** is required and unique per supplier (not counting
  deleted drafts): the same supplier invoice cannot be entered twice.
- **Calculation** as for sales: net per line rounded to cents; VAT per rate on
  the sum of the nets of that rate. Deductible VAT = VAT × percentage,
  rounded to cents per rate; the rest is cost.
- **Posting** in the purchase journal of the settings:

| Line | Account | Debit | Credit |
|---|---|---|---|
| Cost, grouped per account | the line's expense account (60/61) | net + non-deductible VAT | |
| Deductible VAT | settings' deductible VAT account (411) | deductible VAT | |
| Supplier | settings' payable account (440), with the contact id | | total incl. VAT |

- **Reverse charge** (invoice flag `reverse_charge`, default on for a
  supplier in another EU country): the supplier is owed the net only; the
  VAT is posted twice: debit 411 (deductible part) and credit the VAT payable
  account of the invoicing settings (451); a non-deductible part goes to
  cost. The legal basis (art. 25ter VAT Code) is shown on the document.
- **Purchase credit notes** post the same with debit and credit swapped, and
  may not exceed the credited invoice per rate.
- **Immutability** as for sales invoices: a final purchase invoice and its
  lines never change (database triggers); the date may not be earlier than
  the last final purchase document of that year.
- **Attachment**: one or more PDF or image files per purchase invoice
  (max. 10 MB each), stored in the database, kept with the final invoice.

## Currency

A purchase invoice may be in another active currency, as a sales invoice
(`currency.md`, `invoicing.md` "Currency"); a bill of a purchase order
takes the order's currency, and a received Peppol invoice its
`DocumentCurrencyCode`. The deductible VAT is booked in company currency
(`total_deductible_vat_company`).

## Database (tenant migration)

```sql
ALTER TABLE customers ADD COLUMN is_customer boolean NOT NULL DEFAULT true;
ALTER TABLE customers ADD COLUMN is_supplier boolean NOT NULL DEFAULT false;
ALTER TABLE customers ADD COLUMN iban varchar(34);
ALTER TABLE customers ADD COLUMN bic varchar(11);
ALTER TABLE customers ADD COLUMN expense_account_id uuid REFERENCES accounting_accounts (id);

ALTER TABLE invoicing_settings ADD COLUMN purchase_journal_id uuid REFERENCES accounting_journals (id);
ALTER TABLE invoicing_settings ADD COLUMN payable_account_id uuid REFERENCES accounting_accounts (id);
ALTER TABLE invoicing_settings ADD COLUMN deductible_vat_account_id uuid REFERENCES accounting_accounts (id);

CREATE TABLE purchase_invoices (
    id, kind ('invoice' | 'credit_note'), number, year, supplier_id,
    supplier_number varchar(100) NOT NULL, invoice_date, due_date,
    reverse_charge boolean, status ('draft' | 'final'),
    credited_invoice_id, total_net, total_vat, total_deductible_vat, total,
    supplier_copy jsonb, journal_entry_id, notes,
    finalized_at, finalized_by_id, created_by_id, created_at, updated_at
    -- same constraints and triggers as invoices
);
CREATE TABLE purchase_invoice_lines (
    id, purchase_invoice_id, line_no, description, quantity, unit_price,
    tax_id, vat_rate (copy), deductible_percent numeric(5,2) DEFAULT 100,
    expense_account_id NOT NULL, net
);
CREATE TABLE purchase_invoice_attachments (
    id, purchase_invoice_id, file_name, content_type, size, sha256, data bytea,
    created_by_id, created_at
);
```

## API

`/api/purchase_invoices`: get, list (filter kind, supplier, status, date),
create, update (draft), delete (draft), POST `/finalize` (`{ id, updated_at }`),
POST `/credit`, POST `/attachments/upload` (multipart), GET
`/attachments/get?uuid=`, DELETE `/attachments/delete` (draft only);
`/api/customers/select_list?role=supplier` for suppliers. All numbers are
sent as text (as everywhere in Obvia).

## Screens

Menu group "Purchases": Suppliers (the contact list filtered on
`is_supplier`), Purchase invoices (list with filter all / invoices / credit
notes, status, supplier). Form: supplier, supplier number, dates (due date
from the supplier's term), reverse charge, lines (description, quantity,
unit price excl. VAT, VAT rate, deductible %, expense account), totals with
deductible VAT, attachments (upload, open, remove while draft), save / make
final with confirmation. Contact form: flags customer/supplier, IBAN, BIC,
expense account. Invoicing settings: purchase journal, payable account,
deductible VAT account.
