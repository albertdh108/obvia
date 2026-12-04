# Status of the fork

State on 4 December 2026, after section 7. Work pauses here for a week. The owner
tests once all code is finished (decision of 4 Dec 2026); until then each section
is checked with automated tests, a review and a browser test by the builder.

## Branches

Each section is a branch that builds on the previous one, so the last branch
holds everything:

| Branch | Section | Design |
|---|---|---|
| `vertaling` | 1 translation (nl, fr, en next to hu) | – |
| `belgie` | 2 Belgian basis: addresses, VAT number, European VAT categories | – |
| `boekhouding` | 3 accounting core: MAR chart, fiscal years, journals, entries, reports | `accounting.md`, `accounting-legal.md` |
| `verkoop` | 4 quotes, invoices, credit notes, PDF, structured reference | `invoicing.md` |
| `aankoop` | 5 suppliers and purchase invoices | `purchases.md` |
| `bank` | 6 bank statements (CODA), reconciliation, payment status | `banking.md` |
| `peppol` | 7 Peppol e-invoicing, send and receive | `peppol.md` |

`peppol` is the current state. Upstream (`kovacsdavid/obvia` main) is fully
merged into it (last on 4 Dec 2026). Plan for the rest: `european-standard.md`.
Postponed features: `open-points.md`.

## Numbers

| | Upstream main | This fork (`peppol`) |
|---|---|---|
| Commits ahead | – | 117 |
| Server modules (`backend/src/tenant`) | 18 | 31 |
| Lines added | – | about 72,600 in 471 files (37,600 Rust, 28,500 TypeScript) |
| Server tests | 944 | 1152 |
| Screen tests | – | 887 |

## What works (checked in the browser by the builder)

- Translation of all screens and server messages; language per user and per customer.
- Customers and suppliers in one contact list; Belgian addresses and VAT numbers.
- Accounting: chart of accounts (Belgian MAR, 479 accounts), fiscal years,
  journals, entries with gap-free numbering and immutable posted entries,
  trial balance and ledgers.
- Sales: quotes, invoices and credit notes in one yearly series, PDF in the
  customer's language, structured reference, posting in the sales journal.
- Purchases: purchase invoices and credit notes with attachment, deductible
  percentage, reverse charge, posting in the purchase journal.
- Bank: CODA import (Febelfin 2.x), automatic and manual matching, posting in
  the bank journal, open amount and payment status on all documents.
- Peppol: UBL (BIS Billing 3.0) for invoices and credit notes, valid against
  the official EN 16931 and Peppol rules; sending at finalize; status follow-up;
  received invoices become draft purchase invoices; inbox for documents that
  cannot be imported.

## Not yet tested for real

| What | Needed |
|---|---|
| Peppol over Recommand (playground) | account on recommand.eu, playground with API key in `backend/config/default.toml` under `[peppol]` (never in git) |
| Peppol live | identity check of the company at Recommand by a representative, then `playground = false` |
| E-mail of invoices | an SMTP account in the server configuration |
| CODA files of a real bank | a statement file of each bank used |
| Everything by the owner | the test plan in `testplan.md`, once all code is finished |

## Remaining work

| Step | Content |
|---|---|
| Section 8 | VAT return (Intervat), client listing, EC sales list; built as report definitions per country (`european-standard.md`, phase C) |
| Section 9 | year-end closing, opening balances, NBB annual account, 281.50 |
| Phase A | Belgian rules gathered in a Belgian country pack; tax engine, address format, payment reference, identifiers as interfaces |
| Phase D | Dutch country pack as the second country |
| Upstream | propose the country-pack design to the upstream developer once phase A works |

## Running it locally

See the main `README.md`; local specifics on the owner's pc:

- database container `obvia-db` on 127.0.0.1:5433 (settings in `backend/local_scripts/db.env`);
- server: `cd backend && cargo build && ./target/debug/obvia_server` (port 3000; needs
  `~/.cargo/bin` on the path for the PDF tool typst);
- screens: `cd frontend && npm run dev` (port 5173);
- test account in `backend/local_scripts/proefaccount.txt`;
- Peppol without an access point: start the server with
  `PEPPOL_LOCAL_INBOX=<folder>`; every `*.xml` file in that folder is then a
  received document;
- official UBL check: Saxon-HE and SchXslt (Maven Central) with the rules of
  OpenPeppol `peppol-bis-invoice-3` and ConnectingEurope `eInvoicing-EN16931`.
