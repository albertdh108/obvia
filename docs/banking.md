# Bank statements (CODA) and reconciliation

Design of reading bank statements, matching their lines with invoices and
purchase invoices, and posting them in a financial journal of the accounting
core (`docs/accounting.md`). Builds on sales (`docs/invoicing.md`) and
purchases (`docs/purchases.md`).

## Decisions (owner, 4 Dec 2026)

1. **CODA first.** Belgian CODA files (Febelfin, version 2) are read now;
   CAMT.053 later (see `docs/open-points.md`).
2. **Upload by hand.** The user uploads a CODA file; automatic retrieval from
   the bank or a service such as Codabox comes later.
3. **Automatic match** when a line carries the structured reference of an
   open invoice and the amount equals its open amount. Visible on the line
   and undoable as long as the statement is not posted.
4. **Remembered account per counterparty.** When the user books a line to an
   account (for example 6570 bank charges), that account is proposed next
   time for the same counterparty. Always changeable.
5. **No automatic write-off** of small differences: the invoice stays partly
   paid; the user decides.
6. **SEPA payment file** for suppliers: built 23 Dec 2026, see
   [payments.md](payments.md) (payments, batch payments, pain.001,
   approval). The CODA reader keeps the end-to-end identification of a line
   (`end_to_end_id`, record 2.2 positions 64-98) for matching a payment;
   payment suggestions (`batch_reference`, `batch_amount`,
   `payment_reference`, `payment_iban`) come before the others, and a
   credit note deducted in a payment is the only allocation with the
   opposite sign of its line.
7. **No cash journal** yet (later).

## Rules

- **Bank journal per own account.** A financial journal gets an `iban`
  (unique, checked with mod 97). Its `account_id` is the bank account
  (550x). The import finds the journal by the IBAN in the CODA file; an
  unknown IBAN is refused with a message to create the bank journal first.
- **One statement per CODA statement.** A CODA file can hold several
  statements (records 1 to 8); each becomes one `bank_statements` row.
- **Checks at import** (refuse the whole file on failure, nothing stored):
  - every record is 128 characters, record 9 totals match the movements;
  - new balance = old balance + sum of the lines, per statement;
  - the same statement (journal + year + statement number) cannot be
    imported twice. The statement number is the number of the coded
    statement (record 1, positions 126-128: from 001 each year, +1 for every
    file, with or without movements); the year is that of the file creation
    date (record 0). Positions 3-5 (paper number, Julian date or zeros) only
    count when 126-128 is zero;
  - a statement older than a posted statement of the journal is refused;
  - the currency is the company currency (EUR).
  A gap with the previous statement of the journal (its new balance is not
  this old balance) is not refused but shown as a warning on the statement;
  importing a statement recomputes the warning of the next one. The
  journals of the file are locked before anything is read.
  Statements without movements are not stored (a file with only such
  statements is refused: nothing to read).
- **Lines.** Only the movements that are booked on the account count: with
  globalisation, the global movement is a line and its details are kept only
  as information (no double amounts). Stored per line: date (entry date),
  value date, amount (positive = money in), counterparty name, IBAN and BIC,
  communication (free text) or structured reference (12 digits), bank
  reference, transaction code. A movement of 0.00 is no line: its text goes
  to the details of the movement before it.
- **Matching.** A line is split over one or more allocations, each with an
  amount and a target:
  - `invoice`: a final invoice or credit note of a customer (money in for an
    invoice, money out for a credit note);
  - `purchase_invoice`: a final purchase invoice or purchase credit note;
  - `account`: any postable account, with an optional contact.
  The sum of the allocations is at most the line amount (same sign); the
  rest goes to the suspense account at posting. An allocation on a document
  is at most its open amount.
- **Open amount** of a document = amount to pay (invoice: `total`; purchase
  invoice: `total`, or `total_net` with reverse charge) minus its
  allocations on posted and draft statements, minus final credit notes that
  credit it. A credit note itself counts as settled for the part it credits.
  `payment_status`: `paid` (open amount 0), `open` (no allocation on the
  document), else `partial`; a credit note alone does not make an invoice
  partly paid. Drafts have no payment status.
- **Suggestions** (computed at import and on reading a draft statement):
  1. structured reference equal to that of a final invoice, amount equal to
     its open amount: allocated automatically (decision 3), marked `auto`;
  2. structured reference found but amount differs: suggestion only;
  3. money out, counterparty IBAN equal to a supplier's IBAN and amount
     equal to the open amount of one of its purchase invoices: suggestion
     (automatic if exactly one such invoice);
  4. money in, counterparty IBAN equal to a customer's IBAN and amount
     equal to the open amount of one of its invoices: suggestion only
     (owner, 4 Dec 2026);
  5. a remembered account for the counterparty IBAN (or name when there is
     no IBAN): suggestion.
- **Posting** (`/post` with `{ id, updated_at }`, 409 on mismatch): one entry
  in the bank journal, dated at the new balance date, which must lie in an
  open fiscal year. Per line:
  - bank account (journal `account_id`): debit for money in, credit for money
    out;
  - per allocation: invoice -> receivable account of the invoice posting
    with its `customer_id`; purchase invoice -> payable account with the
    supplier; account -> that account (contact optional);
  - rest -> suspense account (setting, default 499).
  Entry line descriptions: counterparty name and communication. After
  posting a statement and its allocations are read-only.
- **Matching after posting.** A line of a posted statement with a rest on
  the suspense account can still be matched: this posts a separate entry in
  the same bank journal, dated at the new balance date of the statement
  (suspense -> receivable/payable/account), and adds the allocation. Undoing
  such a match reverses that entry.
- **Delete** only a draft statement (with its allocations).
- **Statements are posted in order** per journal: a statement cannot be
  posted while an earlier one (lower sequence, same journal) is still draft.

## Currency

A bank journal may be in another currency (`accounting_journals.currency_code`);
its CODA statements are read at the rate of the statement day. A payment
of a document in another currency settles its share at the rate of the
payment day and books the exchange difference (`currency.md`, "Payments
and exchange differences").

## Data

```sql
ALTER TABLE accounting_journals ADD COLUMN iban varchar(34) UNIQUE;
ALTER TABLE invoicing_settings ADD COLUMN suspense_account_id uuid
    REFERENCES accounting_accounts (id);          -- default 499 if present

CREATE TABLE bank_statements (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    journal_id       uuid NOT NULL REFERENCES accounting_journals (id),
    sequence         integer NOT NULL,             -- CODA statement number
    year             integer NOT NULL,             -- of new_balance_date
    old_balance      numeric(15,2) NOT NULL,
    old_balance_date date NOT NULL,
    new_balance      numeric(15,2) NOT NULL,
    new_balance_date date NOT NULL,
    previous_gap     boolean NOT NULL DEFAULT false,
    status           varchar(20) NOT NULL DEFAULT 'draft'
                     CHECK (status IN ('draft', 'posted')),
    journal_entry_id uuid REFERENCES accounting_entries (id),
    file_name        varchar(255) NOT NULL,
    created_by_id, created_at, updated_at, posted_at, posted_by_id,
    UNIQUE (journal_id, year, sequence)
);

CREATE TABLE bank_statement_lines (
    id                   uuid PRIMARY KEY DEFAULT uuidv7(),
    statement_id         uuid NOT NULL REFERENCES bank_statements (id) ON DELETE CASCADE,
    line_no              integer NOT NULL,
    entry_date           date NOT NULL,
    value_date           date,
    amount               numeric(15,2) NOT NULL,   -- + in, - out
    counterparty_name    varchar(255) NOT NULL DEFAULT '',
    counterparty_iban    varchar(34),
    counterparty_bic     varchar(11),
    communication        text NOT NULL DEFAULT '',
    structured_reference varchar(12),              -- 12 digits, no +++ ///
    bank_reference       varchar(21) NOT NULL DEFAULT '',
    transaction_code     varchar(8) NOT NULL DEFAULT '',
    details              text NOT NULL DEFAULT '', -- globalisation details
    UNIQUE (statement_id, line_no)
);

CREATE TABLE bank_allocations (
    id                  uuid PRIMARY KEY DEFAULT uuidv7(),
    line_id             uuid NOT NULL REFERENCES bank_statement_lines (id) ON DELETE CASCADE,
    target              varchar(20) NOT NULL
                        CHECK (target IN ('invoice', 'purchase_invoice', 'account')),
    invoice_id          uuid REFERENCES invoices (id),
    purchase_invoice_id uuid REFERENCES purchase_invoices (id),
    account_id          uuid REFERENCES accounting_accounts (id),
    customer_id         uuid REFERENCES customers (id),
    amount              numeric(15,2) NOT NULL,   -- same sign as the line
    auto                boolean NOT NULL DEFAULT false,
    journal_entry_id    uuid REFERENCES accounting_entries (id), -- match after posting
    created_by_id, created_at,
    CHECK ((target = 'invoice') = (invoice_id IS NOT NULL)),
    CHECK ((target = 'purchase_invoice') = (purchase_invoice_id IS NOT NULL)),
    CHECK ((target = 'account') = (account_id IS NOT NULL))
);

CREATE TABLE bank_counterparty_accounts (
    id                uuid PRIMARY KEY DEFAULT uuidv7(),
    counterparty_key  varchar(255) NOT NULL UNIQUE, -- IBAN, else lower(name)
    account_id        uuid NOT NULL REFERENCES accounting_accounts (id),
    customer_id       uuid REFERENCES customers (id),
    updated_at        timestamptz NOT NULL DEFAULT now()
);
```

Triggers as in the accounting core: no update or delete of a posted
statement, its lines, or allocations without `journal_entry_id` on a posted
statement. Allocations are locked with the documents they touch
(`SELECT ... FOR UPDATE` on the invoice rows, in id order) so two users
cannot pay the same open amount twice.

## Server API

All input fields are text (as in the other modules); amounts with a dot.

| Path | Calls |
|---|---|
| `/api/bank_statements` | `list` (filter journal, status), `get` (statement + lines + allocations + suggestions), POST `/import` (multipart field `file`; returns the created statement ids), `delete` (draft only), POST `/post` (`{ id, updated_at }`) |
| `/api/bank_statements/lines` | POST `/allocate` (`{ line_id, target, target_id, amount, customer_id }`), POST `/unallocate` (`{ allocation_id }`), POST `/accept_suggestion` (`{ line_id, index, target, target_id, amount }`; 409 when the suggestion at that index differs) |
| `/api/bank_statements/open_documents` | GET `?direction=in|out&customer_id=&q=`: open invoices / purchase invoices with open amount, for the match dialog |
| `/api/journals` | create/update take `iban` (financial only) |
| `/api/invoicing_settings` | `suspense_account_id` |
| `/api/invoices`, `/api/purchase_invoices` | list and get add `open_amount`, `payment_status`; list filter `payment_status`; get adds `payments` (date, statement display number, amount) |

Errors are translated (catalog), as everywhere.

## Screens

- **Bank statements** (menu under accounting): list with journal, number
  (`journal/year/sequence`), date, old and new balance, status; button
  "CODA inlezen" (file chooser, multiple statements possible).
- **Statement view**: header (balances, gap warning) and lines table: date,
  counterparty, communication or structured reference, amount, status
  (afgestemd / deels / open) with the allocations and suggestions; per line
  "Afstemmen" opens a dialog: open documents (filtered by direction and,
  when known, the counterparty), or an account with optional contact, and
  an amount (default the rest). "Boeken" asks confirmation.
- **Journals**: IBAN field for financial journals.
- **Invoicing settings**: suspense account.
- **Invoices and purchase invoices**: column "Open bedrag" and a payment
  status badge in the list, filter "Betaalstatus"; payments listed in the
  view.

## Tests

- CODA parser: fixtures for one and several statements, structured and free
  communication, globalisation, debit and credit, wrong length, wrong
  totals, wrong balance.
- Matching and posting: rules above, open amount with credit notes, partial
  payments, reverse charge purchase, match after posting, duplicate import,
  order of posting, concurrency (two allocations on the same invoice).
- SQL trigger checks in `backend/testing/sql/bank_triggers.sql`.
