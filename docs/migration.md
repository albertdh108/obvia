# Data import (migration)

Bringing a company's data into Obvia from another program: a CSV or Excel
file, UBL invoices, or an Odoo 16, 17 or 18 database. Built 25 Dec 2026,
branch `migrate` (point 10 of the plan, P3 of the production brief).
Code: crate `obvia-migration` (`backend/crates/migration/`), module
`data_import`, screen Settings > Gegevens importeren (`/adat-import`).

Functional reference: Odoo 18 Community `base_import` (upload, column
mapping with suggestions, Test, Import, saved mappings) and `ir.model.data`
(external IDs), LGPL-3.0, read for the flow and the terms only; no code
was copied (ADR 0013, `THIRD_PARTY_NOTICES.md`). The deviations are listed
below.

## Who

| | |
|---|---|
| Permission | `data_import:view` (list, report, templates, connections), `create` (upload, mapping, test, templates, Odoo fetch), `post` (execute), `delete` (a job, a template), `administer` (Odoo connections) |
| Standard roles | bedrijfsbeheerder and boekhouder: all; financieel directeur and auditor: view. Decision 33, approved by the owner, 25 Dec 2026 |
| Not | externe accountant, verkoper, aankoper, magazijnmedewerker, lid (overgang), any API key (`integrations::forbidden_for_keys`) |
| And the target | each target needs the permissions of what it writes, checked when a job is made and when it runs: contacts create and update; products create and update; accounts create and update; opening balances and open items opening_balances create and update; stock stock create and stock_valuation post; UBL purchase_invoices create |
| Audit log | `access_audit` event `data_import`: `started`, `execute`, `done`, `rolled_back`, `deleted`, `connection_created`, `connection_changed`, `connection_deleted`, each with the job or connection id |

## The flow

1. **Upload** a file for one target (or fetch from Odoo, below). CSV (any
   separator: `;`, `,`, tab, `|`, found from the first line; UTF-8 or
   Windows-1252) or XLSX (the first sheet, converted to CSV on upload);
   for UBL one XML file or a ZIP of XML files. The file is read once to
   count the rows and keep five rows of preview. A file over a limit
   ("Limits" below) is refused, never cut.
2. **Mapping**: every column is suggested a field from its header, in
   Dutch, French, English or Hungarian and as Odoo exports it
   (`Partner/ID` is the `Partner` field); a saved template of the same
   target wins over the suggestion. A field takes one column; a column
   not mapped is not imported. Required fields are marked.
3. **Test**: the whole file runs in one transaction, each row in a
   savepoint, and the transaction is rolled back at the end, so nothing
   changes. The report lists every row with an error or a warning (row
   number, field, message, value) and the counts: new, updated,
   unchanged. The report is downloadable as CSV.
4. **Import**: only after a test without errors, and the same as the
   test, committed. All rows or none: one error (also one that was not
   there at the test, e.g. an account removed in between) rolls the
   whole job back. Test and import run in the background; the screen
   looks again every 3 seconds. Once committed the job is done: a step
   after the commit that fails (the audit entry, removing the file) is
   logged and shown as a warning, it never marks the job failed.
5. **Summary** and **history**: every job stays listed with its status,
   who started it, the counts and the report. The file itself is
   deleted after the import, or after `keep_days` if it is never
   imported.

One test or import at a time per company (a unique index). A job whose
worker died (server restart) is marked failed after 5 minutes without a
heartbeat, by the hourly clean-up; a fetch from Odoo has the same
heartbeat. The clean-up deletes a file of no job only when nothing
wrote to it for an hour, so an upload in progress keeps its file.

## Transactions

A job runs in one transaction. A run goes first straight through,
without a savepoint per row: an import follows a test without errors,
so that is the usual path, and a file of 100,000 rows then opens no
subtransaction per row. When a row fails, the run starts again from the
first row, each row in its own savepoint (rolled back when the row
fails), so the report lists every bad row. Why: in PostgreSQL every
savepoint that writes is a subtransaction with its own id, and past 64
of them in one transaction the other sessions of the server must look
them up when they take a snapshot (the subtransaction cache overflows),
for as long as the import runs. Measured on the development server: 100,000 inserts in
one transaction take 2.6 s, with a savepoint around each 7.8 s (three
statements instead of one); the time is not the risk, the overflow is.
Only a test or import with errors pays for the savepoints, and that one
is rolled back.

## Re-running: external IDs

Every record an import creates or updates is remembered in
`external_ids` (source system, source name, source model, source id →
Obvia table and id). Running the same file again updates those records
instead of creating new ones; a row whose values did not change counts
as unchanged. The source system is `import` for a file, `odoo` for an
Odoo CSV export and for the Odoo connection. The source name keeps two
sources apart, so that neither updates the other's records: for a fetch
it is the Odoo database (`host/database`, e.g.
`odoo.example.com/proef`), for a file the *Source name* given with it
(empty when none). Give an Odoo CSV export the same `host/database` to
match a fetch of that database. Odoo's own ids are its XML ids
(`__export__.res_partner_42_abc`, `base.main_company`), as in an Odoo
CSV export. A fetch also keeps each record's database id (`odoo_id`):
a record fetched without an XML id (`__obvia__.res_partner_42`) that has
one later (an export in Odoo gives it `__export__…`) is found by that
id and its external id moves, instead of a second record. An Odoo CSV
export can bring it too, as a column `odoo_id`.

Without an external id (a file without such a column), a row is matched
to an existing record by its natural key, when *Match existing* is on
(the default): contacts by VAT number, else by name; products by their
reference (`default_code`), else by name; accounts by code.

## Targets

The fields of each target, and an example file (download *Example file*
on the screen, or the files in [examples/migration/](examples/migration/),
Dutch headers, `;`, decimal comma, dates day/month/year).

| Target | Writes | Required | Other fields | Example |
|---|---|---|---|---|
| `contacts` | customers and suppliers (one contact, the flags *customer* and *supplier*), with billing address and bank account | name | external_id, company_type, contact_name, is_customer, is_supplier, vat_number, email, phone, street, house_number, postal_code, city, country_code, language, payment_days, iban, bic, expense_account | [contacts.csv](examples/migration/contacts.csv) |
| `products` | products, with tax, unit and revenue account | name | external_id, default_code, description, unit, sale_price, vat_rate, revenue_account, active | [products.csv](examples/migration/products.csv) |
| `accounts` | the mapping of the old chart of accounts to Obvia's, and accounts Obvia does not have | code | name, obvia_code | [accounts.csv](examples/migration/accounts.csv) |
| `opening_balance` | lines of the draft opening balance (balance-sheet accounts) | account | contact, debit, credit, balance | [opening_balance.csv](examples/migration/opening_balance.csv) |
| `open_items` | open customer and supplier invoices and credit notes on the draft opening balance | contact, document_number, amount | external_id, kind, document_date, due_date, account, payment_reference | [open_items.csv](examples/migration/open_items.csv) |
| `stock` | the opening stock with its FIFO layers (needs the module stock_valuation) | product, quantity, unit_cost | warehouse | [stock.csv](examples/migration/stock.csv) |
| `ubl` | draft purchase invoices from UBL 2.1 / Peppol BIS 3.0 (needs the module peppol) | the file | – | the Peppol fixtures |

Import in this order: accounts, contacts, products, opening balance and
open items, stock. Suppliers are contacts with *supplier* set (Odoo: a
`supplier_rank`); a row with only *supplier* set is not a customer.

Per target, as built:

- **Contacts.** Through the contact's own checks (VAT number, IBAN,
  e-mail; the address as one block: a row whose address is incomplete
  keeps the contact's address, with a warning). A phone number loses its
  spaces and separators, `00` becomes `+` (the contact stores E.164).
  A national number (`09 123 45 67`, `0475 12 34 56`) is read in the
  contact's country, else the company's: Belgium, the Netherlands,
  France, Germany, Luxembourg and Hungary (`06 …`); another country's
  national number is refused (give it with its `+` code).
  Country by ISO code or name, language by code or name.
- **Products.** VAT by rate (`21`, `21 %`, `21% S`) in the company's
  country, preferring the default tax; or by the tax's name. Unit by name;
  a unit Obvia does not know is created. The reference is kept as an
  external id (`product.default_code`): products have no code column.
- **Accounts.** A code with `obvia_code` maps to that Obvia account; a
  code that is also an Obvia code maps to itself; any other code with a
  name is created (option *Create accounts*). The opening balance, open
  items, contacts and products then read the old codes through this
  mapping.
- **Opening balance.** On the draft opening balance of the first fiscal
  year (as on its own screen, which posts it). A line per account (and
  contact); a re-run replaces it. The draft must balance after the
  import, else the job fails: import the balances of all accounts in one
  file.
- **Open items.** Each invoice or credit note a line on the receivable or
  payable account (the first usable `400…` or `440…` account, or the
  `account` column) with the contact, document number, dates and the
  open amount; kind from `out_invoice`, `out_refund`, `in_invoice`,
  `in_refund` or plain words (`verkoopfactuur`, `creditnota`, …).
  The kind gives the side; the amount may be positive, or signed as
  Odoo's `amount_residual_signed` (debit positive): negative for a
  customer credit note or a supplier invoice. A negative customer
  invoice or supplier credit note contradicts its kind and is refused.
  Unbalanced after the import is a warning (the balances come with the
  other file).
- **Opening balance and open items, twice in a file.** A second row
  with the same account, contact and document number is refused (Odoo
  would make two lines; summing them silently hides an error in the
  file). A row that is already in the draft from an earlier import is
  replaced.
- **Stock.** Needs the valuation start date (stock valuation settings).
  Each row an incoming movement the day before the start date in its
  warehouse (by name, or the only one), at the row's unit cost; then the
  opening FIFO layers of the stock valuation, not booked (as its own
  opening). A product with an opening layer already is refused, unless it
  is the same import run again (unchanged). A product that already has
  stock before the start date (movements the valuation's opening
  proposal counts) is refused too: the import would add to it, and its
  layer would no longer equal the stock on hand. Its opening is made on
  the stock valuation screen, from that stock.
- **UBL.** Each document read as a received Peppol document (provider
  `upload`, the XML kept with it as the attachment), then imported as a
  draft purchase invoice as from the Peppol inbox: the supplier found by
  VAT number or Peppol ID, else created; the lines with their taxes; the
  total checked against the UBL payable amount (a difference is a
  warning). The same file again is unchanged (the SHA-256 of the XML).

## Options

| Option | Default | |
|---|---|---|
| separator | found from the first line | `;` `,` tab `|` |
| header | yes | the first row holds the column names |
| decimal | `,` | `.` for Odoo and English files; a thousands separator is understood (`1.234,56`, `1,234.56`) |
| dates | day/month/year | or month/day/year, year/month/day; ISO dates always work |
| match_existing | yes | match by natural key when there is no external id |
| create_accounts | yes | accounts target: create unknown codes |

## Odoo

**Connection** (bedrijfsbeheerder or boekhouder, `administer`): name, URL,
database, login and an API key (Odoo: Preferences > Account Security >
New API key). The key is sealed with `[secrets]` (as the other secrets of
the server) and never shown again; *Check* logs in and shows the Odoo
version. A change of the URL, database or login needs the key again: the
stored key only goes where it went before. An answer of Odoo is read
within 50 MB. The URL passes the same SSRF guard as webhooks
(`common::net_guard`): https, no private or local addresses (unless
`allow_local_odoo`, for development), the address resolved once and
pinned, no redirects.

**Fetch** (`create`): the data of one target are read over JSON-RPC
(`common.version`, `common.authenticate`, `object.execute_kw`;
`search_read` by pages of 500) into a CSV in the job, with its columns
already mapped; then test and import as for a file.

| Target | Odoo model | What |
|---|---|---|
| contacts | `res.partner` | companies and persons that are not a contact of a company, with country and the first bank account |
| products | `product.product` | with the sales tax and the unit |
| accounts | `account.account` | code and name (map them with a file of your own if the codes differ) |
| open_items | `account.move`, `account.move.line` | posted invoices and credit notes not (fully) paid, the open amount; and the open receivable and payable lines of payments and miscellaneous entries not (fully) reconciled, one item per entry, contact and account, on that account (without them the receivables would not add up to their balance and the opening balance would not close). A line without a contact is refused (the opening balance needs one): give it a contact in Odoo first |
| opening_balance | `account.move.line` | posted balances per account before the first Obvia fiscal year (`read_group`, else line by line); receivables and payables left out (they come with the open items); the result of the P&L accounts on the undistributed profit account |
| stock | `stock.quant` | quantities in internal locations, at the product's cost |

The Odoo CSV export is the fallback (Odoo: select the records, Action >
Export, "I want to update data (import-compatible export)"): upload it
with source *Odoo CSV export*; decimals with a point and ISO dates are
then the defaults, and its `id` column is the external id.

## Limits and configuration

`[migration]` in the server configuration; every key has a default.

| Key | Default | |
|---|---|---|
| `upload_dir` | `data/imports` | `<company id>/<job id>.<ext>`; holds company data until imported |
| `max_file_mb` | 50 | larger uploads are refused (the request body limit too) |
| `max_rows` | 100000 | more rows are refused at upload |
| `keep_days` | 7 | a file not imported is deleted after this |
| `odoo_timeout_secs` | 60 | per JSON-RPC call |
| `allow_local_odoo` | false | development only |

Files are read as a stream (CSV row by row; XLSX converted while
reading; the documents of a ZIP one by one); the report keeps at most
10 000 rows. Fixed limits, a ZIP bomb or an endless file stops at them
with an error, never with a cut file:

| | Limit |
|---|---|
| UBL ZIP | 1000 entries; 20 MB per XML document, 200 MB unpacked in all (the sizes the ZIP declares, checked at upload and at the run; and the bytes as they unpack) |
| XLSX | the sheet XML 400 MB unpacked, the shared strings 32 MB, one XML token 256 KB, one cell 128 KB, one row 1 MB, 16,384 columns; the CSV written within `max_file_mb` |
| Odoo | 50 MB per answer |

The report CSV puts a `'` before a cell that starts with `=`, `+`, `-`,
`@`, a tab or a carriage return, so a spreadsheet never runs a value
of the uploaded file as a formula.

## Deviations from Odoo

| Odoo 18 | Obvia | Why |
|---|---|---|
| A row without an external id creates a record | matched to an existing record by VAT number, reference, code or name (option, on by default) | a first migration has no external ids yet; doubles are worse than an update |
| Import keeps the rows that work when asked ("import what can be imported") | all rows or none, per job | a migration half done is hard to see and to undo |
| Opening balances and open items are journal entries | lines of the draft opening balance, posted on its own screen | the opening balance has its own checks and lock (section 9) |
| Opening stock: an inventory adjustment at the product's cost | movements the day before the valuation start date, opening FIFO layers at the row's unit cost, not booked | the valuation crate starts from those layers (`stock-valuation.md`) |
| Vendor bill import from UBL: a difference with the total is shown on the bill | a warning in the report, the draft keeps Obvia's computation | the draft is checked before it is posted |
| `ir.model.data` per record | the same in `external_ids`; a record of Odoo without an XML id gets `__obvia__.<model>_<id>` | stable ids without writing in the Odoo database |
| Import of any model and field | the listed targets and fields | each target goes through Obvia's own checks |

## API

All under `/api/data_import` (OpenAPI: tag *Data import*).

| Route | Permission |
|---|---|
| `GET targets`, `example`, `list`, `get`, `errors_csv`, `templates`, `odoo/connections` | view |
| `POST upload` (multipart: `target`, `source_system`, `source_name`, `template_id`, `options`, `file`), `PUT mapping`, `POST test`, `templates/save`, `odoo/fetch` | create |
| `POST execute` | post |
| `POST delete`, `templates/delete` | delete |
| `POST odoo/connections/save`, `odoo/connections/delete`, `odoo/connections/check` | administer |

## Tables (company database)

Migration `20261230090000_data_import` (additive; the down file removes
them and the audit rows of the module).

| Table | |
|---|---|
| `import_jobs` | one per upload or fetch: target, source, status, file, options, columns, preview, mapping, summary, heartbeat |
| `import_job_errors` | the report: row, level (error, warning), field, message, value |
| `import_mapping_templates` | saved mappings per target and name |
| `import_odoo_connections` | URL, database, login, the sealed API key, last check; deleted softly (the key wiped) |
| `external_ids` | source system, source name, model, id (and the Odoo database id) → Obvia table, id; unique per source (migration `20261230100000_data_import_sources`) |

## Tests

| What | Where |
|---|---|
| Numbers, dates, booleans, headers; separators and encodings; XLSX; mapping suggestions (four languages, Odoo headers, the example files) | unit tests in `crates/migration/src/` |
| Odoo client against a fake JSON-RPC server: login, wrong key, SSRF guard, partners with XML ids, countries and banks, the opening balance with and without `read_group`, open payments and entries, an answer over the limit; ZIP and XLSX limits; phone numbers; the report CSV against formulas | `crates/migration/src/odoo/tests.rs` |
| Per target on a real database: a test changes nothing, a second run updates; a bad row blocks the import; products with tax, unit and reference; accounts mapped and an unbalanced opening balance refused; open items on receivable and payable; opening FIFO layers; a UBL invoice imported once; interrupted jobs; the down migration; Odoo contacts fetched and imported, and fetched again once an XML id appears; a connection whose address changes needs its key; two sources apart; signed open amounts; a line twice in a file; stock on hand before the start; a unit of a failed row; an upload in progress while a job runs; the example files in order | `crates/migration/src/db_tests.rs` (`backend/testing/db_tests.sh migration`) |
| The screen: targets, upload, mapping, missing fields, execute after confirmation, report, permissions, Odoo connection | `frontend/src/components/modules/data_import/` |
