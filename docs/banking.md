# Bank statements (CODA, camt.053) and reconciliation

Design of reading bank statements, matching their lines with invoices and
purchase invoices, and posting them in a financial journal of the accounting
core (`docs/accounting.md`). Builds on sales (`docs/invoicing.md`) and
purchases (`docs/purchases.md`).

## Decisions (owner, 4 Dec 2026)

1. **CODA first.** Belgian CODA files (Febelfin, version 2) are read now;
   CAMT.053 later (see `docs/open-points.md`). camt.053 was added for the
   Dutch pack in D7, see "camt.053" below.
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
6. **No SEPA payment file** for suppliers yet (later).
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

## Data

```sql
ALTER TABLE accounting_journals ADD COLUMN iban varchar(34) UNIQUE;
ALTER TABLE invoicing_settings ADD COLUMN suspense_account_id uuid
    REFERENCES accounting_accounts (id);          -- default 499 if present

CREATE TABLE bank_statements (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    journal_id       uuid NOT NULL REFERENCES accounting_journals (id),
    sequence         integer NOT NULL,             -- statement number (CODA, camt.053)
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

## camt.053 (D7, 16 Dec 2026)

ISO 20022 Bank to Customer Statement, read by
`tenant/bank_statements/camt053.rs` into the same statements and lines as
CODA (`statement_file.rs`), so the checks, matching and posting above are
shared. Format key `camt053` in `CountryPack::bank_formats`; the Dutch pack
has it, the Belgian pack keeps `coda` only. The import tells the format by
the file (XML or not) and refuses a format the company's pack does not read.

| Point | Rule |
|---|---|
| Versions | any `camt.053.001.NN` namespace; tested with 001.02 (2009) and 001.08 (2019), the two Rabobank offers; ING documents 001.02 |
| Statements | every `Stmt` of the file, per account; opening balance OPBD (else PRCD), closing CLBD; opening plus the booked entries must be the closing balance, else the file is refused |
| Entries | only `Sts` BOOK (`Sts/Cd` in later versions); amount signed by `CdtDbtInd`; entry date `BookgDt`, value date `ValDt` |
| Counterparty | the debtor of money in, the creditor of money out: `RltdPties/Dbtr/Nm` (001.02) or `Dbtr/Pty/Nm` (later), the IBAN of `DbtrAcct`/`CdtrAcct`, BIC or BICFI of the agent |
| Remittance | `RmtInf/Strd/CdtrRefInf/Ref`: a valid RF reference (ISO 11649) or Belgian reference becomes the structured reference; anything else (a Dutch betalingskenmerk, issuer CUR, or an own reference) stays text. `Ustrd` is the communication; an RF or Belgian reference typed in it is found too |
| Batches | a batch entry whose transaction details carry amounts adding up to the entry is split into one line per payment (each can be matched); a batch booked as one total stays one line, its count and details as text |
| Number | `ElctrncSeqNb`, else `LglSeqNb`: ING counts from 1 each year; Rabobank writes year and book date number (`26001`), of which the last three digits are kept when the first two are the year; without either, the day of the year of the closing balance. The year is that of the closing balance |
| Read once | the statement number per journal and year as for CODA, and the bank's `Stmt/Id` per journal (`bank_statements.bank_id`, unique), so the same statement under another number is refused too |
| Matching | as for CODA; an RF reference is compared with the invoice's reference in capitals without spaces, a Belgian one by its digits |
| Safety | XML with a DTD is refused (no entities are expanded); 5 MB at most |

The format descriptions were read for the facts above; no bank sample file
is copied (the ING description is Swift MyStandards material, all rights
reserved), the test files are written by hand.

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
  "CODA inlezen" or, for a pack with camt.053, "Rekeningafschrift inlezen
  (camt.053)" (file chooser, multiple statements possible).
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
  totals, wrong balance. Golden file `be/coda_import.txt`: the parsed test
  files field by field, written before camt.053 was added.
- camt.053 parser: hand-written files in 001.02 and 001.08, RF, Dutch and
  Belgian references, references in text, batches split and whole, pending
  entries, two accounts, numbering, refusals (not XML, camt.052, DTD, wrong
  balance, no closing balance). Database test `camt053_on_a_database`:
  match by RF and amount, suggestion by RF with another amount, the same
  file and the same statement id refused.
- Matching and posting: rules above, open amount with credit notes, partial
  payments, reverse charge purchase, match after posting, duplicate import,
  order of posting, concurrency (two allocations on the same invoice).
- SQL trigger checks in `backend/testing/sql/bank_triggers.sql`.
