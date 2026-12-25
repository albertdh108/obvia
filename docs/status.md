# Status of the fork

State on 12 December 2026, after section 9 and phase A. The owner
tests once all code is finished (decision of 4 Dec 2026); until then each section
is checked with automated tests, a review and a browser test by the builder.

## Branches

`main` holds only finished work (owner, 12 Dec 2026).

| Branch | Content | State |
|---|---|---|
| `main` | sections 1 to 9: translation, Belgian basis, accounting, sales, purchases, bank, Peppol, VAT return, year-end | finished; the old section branches `vertaling`, `belgie`, `boekhouding`, `verkoop`, `aankoop`, `bank`, `peppol`, `btw` and `afsluiting` are fully contained in it |
| `landpakket` | phase A: the country packs (`docs/country-pack.md`), with BE and HU as packs and onboarding | finished; to be merged into `main` |
| `land-nl` | `landpakket` plus the unfinished Dutch pack | in progress |
| `land-de` | `landpakket` plus the unfinished German pack | in progress |
| `land-fr` | `landpakket` plus the unfinished French pack | in progress |

An unfinished country pack lives on its own branch `land-<cc>` and is merged
into `main` when it is complete; what each one misses is in
`countries/README.md`, "Country packs in progress". Upstream
(`kovacsdavid/obvia` main) is fully merged (last on 4 Dec 2026). Plan for
the rest: `european-standard.md`. Postponed features: `open-points.md`.

## Numbers

| | Upstream main | This fork (`afsluiting`) |
|---|---|---|
| Commits ahead | – | 170 |
| Server modules (`backend/src/tenant`) | 18 | 38 |
| Lines added | – | about 159,800 in 617 files (of which a large part is generated NBB taxonomy data) |
| Server tests | 944 | 1242 |
| Screen tests | – | 986 |

## What works (checked in the browser by the builder)

- Translation of all screens and server messages; language per user and per customer.
- Customers and suppliers in one contact list; Belgian addresses and VAT numbers.
- Accounting: chart of accounts (Belgian MAR, 479 accounts), fiscal years,
  journals, entries with gap-free numbering and immutable posted entries,
  trial balance and ledgers.
- Sales: quotes, invoices and credit notes in one yearly series, PDF in the
  customer's language, structured reference, posting in the sales journal.
- Sales orders and deliveries (branch `orders`, 19 Dec 2026, `sales-orders.md`):
  quote confirmation into an order, delivery notes with partial delivery,
  backorders and stock movements, invoicing on delivered quantity, the
  warehouse agenda.
- Purchase orders and receipts (branch `purchase`, 25 Dec 2026,
  `purchase-orders.md`): requests for quotation and purchase orders with
  approval, vendor prices, receipts with backorders and returns, bills on
  received or ordered quantities, three-way matching and the automatic
  price difference against the stock valuation.
- Purchases: purchase invoices and credit notes with attachment, deductible
  percentage, reverse charge, posting in the purchase journal.
- Bank: CODA import (Febelfin 2.x), automatic and manual matching, posting in
  the bank journal, open amount and payment status on all documents.
- Peppol: UBL (BIS Billing 3.0) for invoices and credit notes, valid against
  the official EN 16931 and Peppol rules; sending at finalize; status follow-up;
  received invoices become draft purchase invoices; inbox for documents that
  cannot be imported.
- VAT return: grids per posted entry (Belgian rules in `countries/be/vat_return_grids.json`), drill-down
  per grid, manual grids 61/62/91, Intervat XML valid against the official XSD,
  closing with settlement entry to 4512/4112 and a lock on the period; late
  purchase invoices are booked in the first open period; client listing and
  intra-Community listing with XML.
- Year-end: closing with the allocation entry (69/79) and the opening entry per
  contact in journal OPE; provisional opening balances until then; opening
  balance of the first year from CSV, with open items that can be matched in the bank.
- Fiches 281.50: supplier flag and box per expense account, paid part per
  calendar year above 250 euro, Belcotax-on-web JSONL valid against the
  (pre-production) schemas.
- NBB annual account: micro and abbreviated models with and without capital
  (m87-f, m81-f, m07-f, m01-f, taxonomy 26.0), figures from the books, PDF and
  XBRL; Arelle finds no errors with the CBSO rules.

## Not yet tested for real

| What | Needed |
|---|---|
| Peppol over Recommand (playground) | account on recommand.eu, playground with API key in `backend/config/default.toml` under `[peppol]` (never in git) |
| Peppol live | identity check of the company at Recommand by a representative, then `playground = false` |
| E-mail of invoices | an SMTP account in the server configuration |
| CODA files of a real bank | a statement file of each bank used |
| Intervat upload of the XML | a test upload by the owner or the accountant |
| Belcotax-on-web upload | the final schemas (Feb 2027) and a test upload |
| NBB filing of the XBRL | a test in the filing application of the National Bank |
| Everything by the owner | the test plan in `testplan.md`, once all code is finished |

## Remaining work

| Step | Content |
|---|---|
| Phase A | done (12 Dec 2026, branch `landpakket`): Belgian and Hungarian rules in country packs, onboarding, address format, payment reference, identifiers as interfaces; basic data for NL, DE and FR on their own branches |
| Phase D | Dutch country pack as the second country (branch `land-nl`) |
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
