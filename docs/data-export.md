# Full data export

Every record of a company in one ZIP file, so that it can leave Obvia (to
another program, an accountant, an archive) without asking anybody. Built
25 Dec 2026, branch `api` (point 9 of the plan). Code:
`backend/src/data_export/`.

## Who

| | |
|---|---|
| Permission | `data_export:export` (start, download); `data_export:view` (the list) |
| Standard roles | bedrijfsbeheerder, externe accountant (decision 32, approved by the owner on 25 Dec 2026) |
| Not | boekhouder, auditor, the other roles, lid (overgang), any API key (`integrations::forbidden_for_keys`) |
| Download | only the user who started the export, until it expires |
| What | the bedrijfsbeheerder (every permission) gets every business table; anyone else (the externe accountant) gets the export without the people of the company and the access log ("Scope" below). Decided by the owner on 25 Dec 2026 |
| Audit log | `access_audit` event `data_export`, detail `{"export": id, "action": "started"}` and `"downloaded"` |

## How

Settings > Integraties, tab Data export (or `POST /api/data_export/start`
with `{}` or `{"with_pdfs": false}`). The export runs in the background,
one at a time per company; `GET /api/data_export/list` shows it running,
done (size, SHA-256 of the ZIP) or failed. `GET
/api/data_export/download?uuid=...` sends the ZIP. After
`[integrations] export_link_hours` (24) the file is deleted and the export
shows as expired. The files are in `[integrations] export_dir`
(`data/exports/<company id>/<export id>.zip`, folder 0700, file 0600): they
hold every business record of the company, so keep that folder out of
shared storage and in the server's back-up exclusions if the back-up is
kept longer than a day.

The tables, the attachments, the XML files and the list of invoices to
print are read in one `REPEATABLE READ` read-only transaction: one
consistent moment, while the company keeps working. The PDFs are printed
from the invoices final at that moment (a final invoice no longer
changes).

## Scope

Decided by the owner on 25 Dec 2026, as part of decision 32.

| Requester | `scope` in the manifest | Left out besides the secrets |
|---|---|---|
| bedrijfsbeheerder | `full` | nothing |
| anyone else with `data_export:export` (the externe accountant) | `without_people` | `users` (names, e-mail addresses, phone numbers of the people of the company) and `access_audit` (the access log) |

Records keep the ids of who made them (`created_by_id` and the like), so
references stay readable; the names behind them are not in the
accountant's export. In every export, the URL of a webhook loses its user
name, password, query string and fragment (they can hold a token of the
receiving program): `https://shop.example.com/hook`. The manifest lists
every table left out with its reason (`excluded_tables`) and the
rewritten columns (`rewritten_columns`).

## The ZIP

| Path | What |
|---|---|
| `manifest.json` | format, version, company, Obvia version, start and end, the scope, the tables left out with their reason, the rewritten columns, the CSV dialect, every table (rows, columns, excluded columns, its CSV and JSON file), every file with its size and SHA-256, invoices whose PDF failed |
| `checksums.sha256` | `<sha256>  <path>` for every other file, as `sha256sum -c` reads it |
| `csv/<table>.csv` | one per table: UTF-8, comma, CRLF, a header line with the column names, RFC 4180 quoting; text starting with `=`, `+`, `-`, `@` is prefixed with `'` (spreadsheet formula injection, `common/csv.rs`); `null` is empty; arrays and JSON values as JSON |
| `json/<table>.json` | the same rows as a JSON array of objects (`row_to_json`, PostgreSQL types as JSON: numbers, text, ISO 8601 dates), without the CSV neutralization |
| `pdf/invoices/<invoice id>_<name>.pdf` | the final sales invoices and credit notes, as printed (the stored copies of seller and customer); left out with `with_pdfs: false` |
| `attachments/purchase_invoices/<invoice id>/<id>_<file name>` | the documents attached to purchase invoices |
| `xml/peppol/<id>.xml` | the UBL of every Peppol document sent or received |
| `xml/vat_returns/<id>.xml` | the VAT return files |
| `xml/batch_payments/<id>.xml` | the SEPA credit transfer files (pain.001) |

Verify after unpacking: `sha256sum -c checksums.sha256`.

`format_version` is 1. A new table or column is not a new version (a
reader takes the columns from the header or the manifest); a change of the
layout above is.

## Never in it

| Left out | Why |
|---|---|
| password hashes, second factors (TOTP secrets, recovery codes), sessions | in the main database, which the export does not read |
| `api_keys.secret_hash` | the hash of an API key |
| `webhook_subscriptions.secret` | the signing secret of a webhook |
| any column whose name holds password, secret, token, totp, mfa, recovery_code or private_key | also in tables added later |
| `idempotency_keys`, `outbox_events`, `outbox_once`, `webhook_deliveries` | operational data of the integration API (stored responses, queued events) |
| query string, user name and password of `webhook_subscriptions.url` | they can hold a token of the receiving program |
| `data_exports`, `_sqlx_migrations` | the exports themselves, migration bookkeeping |
| `purchase_invoice_attachments.data`, the `xml` columns | in the ZIP as files of their own |

The rules are in `data_export::EXCLUDED_TABLES`, `EXCLUDED_COLUMNS` and
`secret_like`; the database test
`data_export::db_tests::the_export_holds_every_table_and_no_secret` checks
that every table of the company database is exported or deliberately left
out, and that no secret appears in any file.

## Limits

- The PDFs are made one by one: a company with many thousands of invoices
  waits minutes; `with_pdfs: false` skips them.
- A running export writes a heartbeat every minute. One whose heartbeat
  is older than 15 minutes (a restart) shows as failed, and a new one can
  be started; a long export that is alive is never taken for a dead one.
- The hourly clean-up deletes the files of failed and expired exports and
  any file in the company's folder that belongs to no export; a removal
  that failed is tried again the next hour.
- Members, their roles and login data of the main database are not in the
  export. The company's `users` (names, e-mail addresses) is only in the
  bedrijfsbeheerder's export; `user_roles` (ids and roles) is in both.
