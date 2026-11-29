# Accounting core

Design of the double-entry bookkeeping in Obvia: chart of accounts, journals,
fiscal years, journal entries and the trial balance. It is written to be
general; Belgian law is followed as closely as possible, and a Belgian chart
of accounts template is provided. Simplified (single-entry) bookkeeping is not
part of this step.

Legal background (Belgium): Code of Economic Law (WER), book III, title 3, and
its implementing royal decree; the minimum chart of accounts (MAR/PCMN). The
exact references are collected in `docs/accounting-legal.md`.

## Rules the program enforces

1. **Double entry.** Every entry has at least two lines; the sum of debits
   equals the sum of credits. A line has either a debit or a credit amount,
   never both, never negative, never both zero.
2. **Drafts and posted entries.** An entry starts as a draft that can be
   changed or deleted. Posting makes it final.
3. **Posted entries never change.** No update or delete of a posted entry or
   its lines, enforced by the database (triggers), not only by the program.
   Corrections are made with a reversal entry (same lines, debit and credit
   swapped, referring to the original) and a new correct entry.
4. **Gap-free numbering.** A number is given at posting, per journal and per
   fiscal year, starting at 1, without gaps. Drafts have no number. Shown as
   `{journal code}/{fiscal year name}/{number padded to 4}`, e.g.
   `VER/2027/0001`.
5. **Fiscal years.** Each entry date falls in exactly one fiscal year; fiscal
   years do not overlap. A fiscal year lasts at most 24 months (a first year
   may be longer than 12 months). Posting is only allowed in an open fiscal
   year. Closing a fiscal year is final: no more posting in it; it requires
   that the year has no drafts left.
6. **Accounts.** Codes are digits only, unique. Only accounts that allow
   posting can be used on lines. An account that is used on a line cannot be
   deleted (it can be made inactive). Inactive accounts cannot be used on new
   lines.
7. **Audit trail.** Every record keeps who created it and when; posted entries
   keep who posted them and when.

## Database (tenant migration)

All amounts are `NUMERIC(15, 2)` in the company currency.

```sql
CREATE TABLE accounting_accounts (
    id             uuid PRIMARY KEY DEFAULT uuidv7(),
    code           varchar(20)  NOT NULL UNIQUE CHECK (code ~ '^[0-9]+$'),
    name           varchar(255) NOT NULL,
    allows_posting boolean      NOT NULL DEFAULT true,
    is_active      boolean      NOT NULL DEFAULT true,
    created_by_id  uuid         NOT NULL REFERENCES users (id),
    created_at     timestamptz  NOT NULL DEFAULT now(),
    updated_at     timestamptz  NOT NULL DEFAULT now()
);

CREATE TABLE accounting_fiscal_years (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    name          varchar(50) NOT NULL UNIQUE,          -- e.g. "2027"
    start_date    date        NOT NULL,
    end_date      date        NOT NULL,
    status        varchar(20) NOT NULL DEFAULT 'open'   -- open | closed
                  CHECK (status IN ('open', 'closed')),
    closed_at     timestamptz,
    closed_by_id  uuid REFERENCES users (id),
    created_by_id uuid        NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (end_date > start_date),
    CHECK (end_date < start_date + interval '24 months'),
    EXCLUDE USING gist (daterange(start_date, end_date, '[]') WITH &&)
);

CREATE TABLE accounting_journals (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    code          varchar(10)  NOT NULL UNIQUE,
    name          varchar(255) NOT NULL,
    journal_type  varchar(20)  NOT NULL
                  CHECK (journal_type IN ('sale', 'purchase', 'financial', 'miscellaneous')),
    account_id    uuid REFERENCES accounting_accounts (id),  -- financial journals: bank or cash account
    is_active     boolean      NOT NULL DEFAULT true,
    created_by_id uuid         NOT NULL REFERENCES users (id),
    created_at    timestamptz  NOT NULL DEFAULT now(),
    updated_at    timestamptz  NOT NULL DEFAULT now(),
    CHECK ((journal_type = 'financial') = (account_id IS NOT NULL))
);

CREATE TABLE accounting_entries (
    id             uuid PRIMARY KEY DEFAULT uuidv7(),
    journal_id     uuid         NOT NULL REFERENCES accounting_journals (id),
    fiscal_year_id uuid         NOT NULL REFERENCES accounting_fiscal_years (id),
    number         integer,                                  -- set at posting
    entry_date     date         NOT NULL,
    description    varchar(255) NOT NULL DEFAULT '',
    status         varchar(20)  NOT NULL DEFAULT 'draft'
                   CHECK (status IN ('draft', 'posted')),
    reversal_of_id uuid UNIQUE REFERENCES accounting_entries (id),
    posted_at      timestamptz,
    posted_by_id   uuid REFERENCES users (id),
    created_by_id  uuid         NOT NULL REFERENCES users (id),
    created_at     timestamptz  NOT NULL DEFAULT now(),
    updated_at     timestamptz  NOT NULL DEFAULT now(),
    UNIQUE (journal_id, fiscal_year_id, number),
    CHECK ((status = 'posted') = (number IS NOT NULL AND posted_at IS NOT NULL AND posted_by_id IS NOT NULL))
);

CREATE TABLE accounting_entry_lines (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    entry_id    uuid           NOT NULL REFERENCES accounting_entries (id) ON DELETE CASCADE,
    line_no     integer        NOT NULL,
    account_id  uuid           NOT NULL REFERENCES accounting_accounts (id),
    description varchar(255)   NOT NULL DEFAULT '',
    debit       numeric(15, 2) NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit      numeric(15, 2) NOT NULL DEFAULT 0 CHECK (credit >= 0),
    customer_id uuid REFERENCES customers (id),
    UNIQUE (entry_id, line_no),
    CHECK (NOT (debit > 0 AND credit > 0)),
    CHECK (debit > 0 OR credit > 0)
);
```

Triggers (same migration):

- `accounting_entries` BEFORE UPDATE OR DELETE: if `OLD.status = 'posted'`,
  raise an exception. (Posting is the update from draft to posted, so it is
  allowed.)
- `accounting_entries` BEFORE UPDATE when `NEW.status = 'posted'` and
  `OLD.status = 'draft'`: check that the entry has at least two lines, that
  the debit and credit totals are equal, that the fiscal year is open and
  contains `entry_date`; otherwise raise an exception.
- `accounting_entry_lines` BEFORE INSERT OR UPDATE OR DELETE: if the entry of
  the line (old or new) is posted, raise an exception. The cascade from
  deleting a draft entry is allowed (its status is draft).
- `accounting_fiscal_years` BEFORE UPDATE: once `OLD.status = 'closed'`, no
  change at all. Dates cannot change while the year has entries.

The program checks the same rules first, so the user gets a clear message;
the triggers are the safety net.

Posting runs in one transaction: lock the journal row (`SELECT ... FOR
UPDATE`), check the rules, take `max(number) + 1` for the journal and fiscal
year, update the entry.

## API

Same conventions as the other tenant modules (see `warehouses`):
`{ "data": ..., "meta": ... }` on success, `{ "error": { "message", "fields" } }`
on errors, list endpoints with the usual `q` query (paging, ordering,
filtering), `select_list` returning `[{ "value", "title" }]`, all behind
`require_auth` with an active tenant. Amounts are strings with two decimals
(`"121.00"`). Dates are `YYYY-MM-DD`. Messages are written in Hungarian and
translated through the server catalog (`common/i18n/catalog.rs`).

### `/api/accounts`

| Method and path | Purpose |
|---|---|
| GET `/get?uuid=` | one account |
| GET `/list?q=` | paged list, default order by code; filter by `code` or `name` |
| POST `/create` | `{ code, name, allows_posting, is_active }` |
| PUT `/update` | `{ id, code, name, allows_posting, is_active }`; the code cannot change once the account is used |
| DELETE `/delete?uuid=` | only when never used on a line |
| GET `/select_list` | active accounts that allow posting; title `"{code} {name}"` |
| POST `/load_template` | `{ template: "be_mar" }`: adds the template accounts that do not exist yet (by code); returns `{ added: n }`. Names in the request language (nl or fr; other languages get the Dutch names). |

Account: `{ id, code, name, allows_posting, is_active, created_by_id,
created_by, created_at, updated_at }`.

Template `be_mar`: the Belgian minimum chart of accounts, stored as JSON in
`backend/src/tenant/accounts/templates/be_mar.json`:
`[{ "code", "name_nl", "name_fr", "level" }]`. A template account allows
posting when no other template account's code starts with its code (a leaf).

### `/api/fiscal_years`

| Method and path | Purpose |
|---|---|
| GET `/get?uuid=`, GET `/list?q=` | as usual; default order by `start_date` descending |
| POST `/create` | `{ name, start_date, end_date }` |
| PUT `/update` | `{ id, name, start_date, end_date }`; dates only while the year has no entries; nothing once closed |
| DELETE `/delete?uuid=` | only without entries |
| POST `/close` | `{ id }`: only when the year has no drafts; final |
| GET `/select_list` | all years, title = name |

Fiscal year: `{ id, name, start_date, end_date, status, closed_at,
closed_by, created_by, created_at, updated_at }`.

### `/api/journals`

| Method and path | Purpose |
|---|---|
| GET `/get?uuid=`, GET `/list?q=` | as usual; default order by code |
| POST `/create`, PUT `/update` | `{ id?, code, name, journal_type, account_id, is_active }` |
| DELETE `/delete?uuid=` | only without entries |
| POST `/create_defaults` | adds a sale, a purchase and a miscellaneous journal when there is none of that type; codes and names follow the request language (nl: VER Verkopen, AAN Aankopen, DIV Diverse verrichtingen; fr: VEN Ventes, ACH Achats, OD Opérations diverses; en: SAL Sales, PUR Purchases, MISC Miscellaneous; hu: ÉRT Értékesítés, BESZ Beszerzés, VEGY Vegyes műveletek) |
| GET `/select_list` | active journals, title `"{code} {name}"` |

Journal: `{ id, code, name, journal_type, account_id, account_code,
account_name, is_active, created_by, created_at, updated_at }`.

### `/api/journal_entries`

| Method and path | Purpose |
|---|---|
| GET `/get?uuid=` | entry with its lines and totals |
| GET `/list?q=` | paged; filter by `journal_id`, `fiscal_year_id`, `status`, `description`; default order `entry_date` descending |
| POST `/create` | new draft (body below) |
| PUT `/update` | change a draft; the lines are replaced |
| DELETE `/delete?uuid=` | delete a draft |
| POST `/post` | `{ id }`: post a draft |
| POST `/reverse` | `{ id, entry_date }`: creates and posts the reversal of a posted entry in the same journal; an entry can be reversed once |

Request body for create and update:

```json
{
  "id": null,
  "journal_id": "uuid",
  "entry_date": "2027-01-15",
  "description": "Invoice 2027-001",
  "lines": [
    { "account_id": "uuid", "description": "", "debit": "121.00", "credit": "0", "customer_id": null },
    { "account_id": "uuid", "description": "", "debit": "0", "credit": "100.00", "customer_id": null },
    { "account_id": "uuid", "description": "", "debit": "0", "credit": "21.00", "customer_id": null }
  ]
}
```

The server finds the fiscal year from `entry_date` (error when no fiscal
year contains it). A draft may be unbalanced; posting requires balance.

Entry: `{ id, journal_id, journal_code, journal_name, fiscal_year_id,
fiscal_year_name, number, display_number, entry_date, description, status,
reversal_of_id, reversed_by_id, posted_at, posted_by, created_by,
created_at, updated_at, total_debit, total_credit, lines: [{ id, line_no,
account_id, account_code, account_name, description, debit, credit,
customer_id, customer_name }] }`. The list returns the same without `lines`.

Field errors use the field names of the body; problems with the lines as a
whole (fewer than two lines, not balanced, an inactive account) are reported
in `fields.lines`, and per line in `fields.line_errors`: an array with, for
each line, `null` or an object with `account_id`, `debit`, `credit` or
`description` messages.

### `/api/accounting_reports`

| Method and path | Purpose |
|---|---|
| GET `/trial_balance?fiscal_year_id=&date_to=` | per account with posted lines: `{ account_id, account_code, account_name, debit, credit, balance_debit, balance_credit }`, ordered by code, plus totals; `date_to` optional (up to and including) |
| GET `/general_ledger?account_id=&fiscal_year_id=` | posted lines of one account in date order: `{ entry_id, display_number, entry_date, description, debit, credit, running_balance }` with opening and closing totals |

Only posted entries count in reports.

## Screens

New menu group "Accounting" with: Journal entries, Chart of accounts,
Journals, Fiscal years, Trial balance. Routes follow the existing Hungarian
URL style:

| Screen | Route base |
|---|---|
| Chart of accounts | `/fokonyvi-szamla` |
| Journals | `/naplo` |
| Fiscal years | `/uzleti-ev` |
| Journal entries | `/konyveles` |
| Trial balance | `/fokonyvi-kivonat` |
| General ledger card | `/fokonyvi-karton?account_id=&fiscal_year_id=` |

Each base has `/lista`, `/letrehozas`, `/modositas/:id`, `/reszletek/:id`
where it applies, and is added to the title bar path
(`components/layout/parent_pages.ts` and `Layout.tsx`).

The entry form has a header (journal, date, description) and a table of
lines (account, description, debit, credit, customer), with "add line",
"remove line", running totals and the difference. "Save as draft" saves;
"Post" saves and posts after a confirmation that the entry cannot be changed
afterwards. A posted entry opens read-only, with "Reverse" (asks the date).
The chart of accounts offers "Load the Belgian chart of accounts"; the
journals list offers "Create the standard journals". Amounts are shown with
`Intl.NumberFormat(currentLocale())` and two decimals.

All texts go through the language files (hu, en, nl, fr); the existing tests
enforce this.

## Notes on the implementation (server)

Where the server differs from or adds to the design above:

- The five modules share one error type, `tenant/accounting_error.rs`.
- A draft may have a single line; posting needs at least two.
- The database also refuses inserting an entry that is already posted, so
  posting always goes through the checks of the draft-to-posted update.
- `POST /api/journal_entries/post` reports fewer than two lines, an
  unbalanced entry or an inactive account in `fields.lines`; a closed fiscal
  year in `message`. `POST /api/journal_entries/reverse` answers 201.
- Amounts are always serialized with two decimals, also zero (`"0.00"`).
- `create_defaults` only adds a journal for a type that has none yet and
  whose code is still free; codes and names come from the server catalog.
- `load_template` uses the French names in French, the English names when the
  template has them, and the Dutch names otherwise. Codes that are not
  digits only are skipped.
- The general ledger card has no opening balance yet: balances carried
  forward from an earlier year come with the year-end closing (section 9).
  It returns the lines with a running balance, the totals and the closing
  balance (debit minus credit).
- `testing/sql/accounting_triggers.sql` proves the database rules on a scratch
  database; how to run it is written at the top of the file.
