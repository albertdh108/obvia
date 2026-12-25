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
| Standard roles | bedrijfsbeheerder and boekhouder: all; financieel directeur and auditor: view. Decision 33, **proposed**, not yet approved |
| Not | externe accountant, verkoper, aankoper, magazijnmedewerker, lid (overgang), any API key (`integrations::forbidden_for_keys`) |
| And the target | each target needs the permissions of what it writes, checked when a job is made and when it runs: contacts create and update; products create and update; accounts create and update; opening balances and open items opening_balances create and update; stock stock create and stock_valuation post; UBL purchase_invoices create |
| Audit log | `access_audit` event `data_import`: `started`, `execute`, `done`, `rolled_back`, `deleted`, `connection_created`, `connection_changed`, `connection_deleted`, each with the job or connection id |

## The flow

1. **Upload** a file for one target (or fetch from Odoo, below). CSV (any
   separator: `;`, `,`, tab, `|`, found from the first line; UTF-8 or
   Windows-1252) or XLSX (the first sheet, converted to CSV on upload);
   for UBL one XML file or a ZIP of XML files. The file is read once to
   count the rows and keep five rows of preview.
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
   looks again every 3 seconds.
5. **Summary** and **history**: every job stays listed with its status,
   who started it, the counts and the report. The file itself is
   deleted after the import, or after `keep_days` if it is never
   imported.

One test or import at a time per company (a unique index). A job whose
worker died (server restart) is marked failed after 5 minutes without a
heartbeat, by the hourly clean-up.

## Re-running: external IDs

Every record an import creates or updates is remembered in
`external_ids` (source system, source model, source id → Obvia table and
id). Running the same file again updates those records instead of
creating new ones; a row whose values did not change counts as
unchanged. The source system is `import` for a file, `odoo` for an Odoo
CSV export and for the Odoo connection. Odoo's own ids are its XML ids
(`__export__.res_partner_42_abc`, `base.main_company`): the same as in
an Odoo CSV export, so a fetch and an export of the same database match
each other.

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
  Unbalanced after the import is a warning (the balances come with the
  other file).
- **Stock.** Needs the valuation start date (stock valuation settings).
  Each row an incoming movement the day before the start date in its
  warehouse (by name, or the only one), at the row's unit cost; then the
  opening FIFO layers of the stock valuation, not booked (as its own
  opening). A product with an opening layer already is refused, unless it
  is the same import run again (unchanged).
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
version. The URL passes the same SSRF guard as webhooks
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
| open_items | `account.move` | posted invoices and credit notes not (fully) paid, the open amount |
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
reading); the report keeps at most 10 000 rows.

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
| `POST upload` (multipart: `target`, `source_system`, `template_id`, `options`, `file`), `PUT mapping`, `POST test`, `templates/save`, `odoo/fetch` | create |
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
| `external_ids` | source system, model, id → Obvia table, id; unique per source |

## Tests

| What | Where |
|---|---|
| Numbers, dates, booleans, headers; separators and encodings; XLSX; mapping suggestions (four languages, Odoo headers, the example files) | unit tests in `crates/migration/src/` |
| Odoo client against a fake JSON-RPC server: login, wrong key, SSRF guard, partners with XML ids, countries and banks, the opening balance with and without `read_group` | `crates/migration/src/odoo/tests.rs` |
| Per target on a real database: a test changes nothing, a second run updates; a bad row blocks the import; products with tax, unit and reference; accounts mapped and an unbalanced opening balance refused; open items on receivable and payable; opening FIFO layers; a UBL invoice imported once; interrupted jobs; the down migration; Odoo contacts fetched and imported; the example files in order | `crates/migration/src/db_tests.rs` (`backend/testing/db_tests.sh migration`) |
| The screen: targets, upload, mapping, missing fields, execute after confirmation, report, permissions, Odoo connection | `frontend/src/components/modules/data_import/` |
