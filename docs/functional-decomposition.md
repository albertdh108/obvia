# Functional decomposition of accounting

What an accounting system for a Belgian SME should do (bookkeeping, plus the
finance functions around it), and how far Obvia does it today. Written on
19 December 2026 against `origin/main` 3335b73d. The status of every row was
read from the code: the tenant modules in `backend/src/tenant/*`, the route
table `backend/testing/permissions.txt`, the pages in `frontend/src/App.tsx`,
the menu in `frontend/src/components/navigation.tsx` and the page map in
`frontend/src/components/modules/access/lib/permissions.ts`. The section
"Screen map" at the end drives the new navigation.

## Sources

| Short | Source | Link |
|---|---|---|
| APQC | APQC Process Classification Framework, cross-industry, category "Manage Financial Resources". Version 8.0 (2026, category 9.0) exists, but apqc.org refused automated access (HTTP 403) and needs a login. The structure below follows category 9.0 of the 7.x releases (11 process groups 9.1-9.11, as publicly reproduced by the Cape Chamber of Commerce). Only the hierarchy is taken over, in our own words; to check against 8.0 with a login | https://www.apqc.org/pcf-pdf ; https://capechamber.co.za/enterprise/improve-your-business-processes/9-manage-financial-resources |
| WER | Code of Economic Law, book III, title 3, chapter 2, art. III.82-III.95 (read on ejustice, 19 Dec 2026) | https://www.ejustice.just.fgov.be/eli/wet/2013/02/28/2013A11134/justel |
| KB 2018 | Royal decree of 21 October 2018 executing art. III.82-III.95 WER (minimum chart of accounts, annex 1), as amended on 29 April 2019 | https://www.ejustice.just.fgov.be/eli/besluit/2018/10/21/2018014350/justel |
| WVV | Code of Companies and Associations (annual accounts, art. 3:1 ff.; financial year art. 1:24) | https://www.ejustice.just.fgov.be/cgi_loi/change_lg.pl?language=nl&la=N&cn=2019032309&table_name=wet |
| WBTW | VAT code: invoices and returns (art. 53), client listing (art. 53quinquies), intra-Community listing (art. 53sexies), retention (art. 60). Article numbers as in `countries/be/README.md` ("to verify": the consolidated text was not readable on ejustice) | https://finance.belgium.be/en/enterprises/vat/accounting-invoicing/accounting-invoicing |
| KB nr. 1 | Royal decree nr. 1 of 29 December 1992 (invoice content art. 5, periodic return) | https://financien.belgium.be/nl/ondernemingen/btw/aangifte/periodieke-aangifte |
| E-invoicing | Structured B2B e-invoicing over Peppol, compulsory from 1 January 2026 (law of 6 February 2024); e-reporting announced for 2028 | https://finance.belgium.be/en/enterprises/vat/e-invoicing ; https://einvoice.belgium.be/en |
| WIB 92 | Income tax code art. 57: fees, commissions and similar payments are deductible only with fiches 281.50 and the summary, filed in Belcotax-on-web | https://finance.belgium.be/en/E-services/Belcotax-on-web |
| NBB | Filing of the annual accounts at the Central Balance Sheet Office: within 30 days of approval and at the latest 7 months after the year end | https://www.nbb.be/en/central-balance-sheet-office ; https://www.nbb.be/en/when-file |

The rules of WER that matter for software, read on 19 Dec 2026:

| Art. | Rule |
|---|---|
| III.84 | double entry; every transaction without delay, faithfully, completely and chronologically in a journal or sub-journals, posted to the accounts; a summary (centralisation) entry at least monthly; a chart of accounts following the minimum chart set by royal decree |
| III.85 | simplified bookkeeping (three journals) for small natural persons and partnerships |
| III.86 | every entry rests on a dated supporting document and refers to it; supporting documents kept 7 years (3 years for documents that prove nothing towards third parties) |
| III.87 | books numbered, continuous series; material continuity, regularity and immutability of the entries |
| III.88 | chronological, no blanks or omissions, a correction leaves the original readable; books kept 7 years from 1 January after the closing |
| III.89 | at least once a year an inventory of all assets, rights, receivables, debts and commitments, recorded in a book, following the chart of accounts |
| III.90 | the accounts, reconciled with the inventory, are summarised in the annual accounts |

Retention for VAT: FPS Finance states 10 years for invoices, books and
documents (from 1 January after the closing of the book or the date of the
document). The WER period of 7 years is therefore overruled by 10 years for
everything the VAT and income tax rules need (`testplan.md`, accountant
question 14).

## How to read the tables

- **Levels**: domain (1), function (1.1), sub-function (1.1.1). Only
  sub-functions have a status; a function row is a heading.
- **Status**: **Built** = in the code with a route and a screen; **Partly** =
  some of it, or only on the server, or only by hand; **Missing** = not in
  the code (planned items are Missing).
- **Where in Obvia**: the screen route (the paths are Hungarian, from
  upstream) and the backend module in `backend/src/tenant/`.
- **APQC**: the process group of APQC category 9.0 each domain covers.
- Domains 16-21 are APQC functions outside bookkeeping: kept as domains,
  **out of scope for now**, not counted in the top 10.

## Summary

| Nr | Domain | APQC | Built | Partly | Missing |
|---|---|---|---|---|---|
| 1 | General ledger and chart of accounts | 9.3 | 6 | 1 | 2 |
| 2 | Journals and posting | 9.3 | 8 | 2 | 4 |
| 3 | Sales and receivables | 9.2 | 14 | 1 | 8 |
| 4 | Purchases and payables | 9.6 | 9 | 1 | 9 |
| 5 | Bank and cash | 9.7 | 8 | 0 | 5 |
| 6 | VAT and other taxes | 9.9 | 11 | 1 | 10 |
| 7 | Fixed assets and depreciation | 9.3, 9.4 | 0 | 1 | 6 |
| 8 | Inventory valuation (accounting side) | 9.3 | 0 | 2 | 4 |
| 9 | Period and year-end closing | 9.3 | 7 | 1 | 4 |
| 10 | Reporting | 9.3 | 4 | 3 | 5 |
| 11 | Multi-currency | 9.10 | 0 | 1 | 5 |
| 12 | Master data | 9.2, 9.6, 9.3 | 13 | 1 | 2 |
| 13 | Audit trail, retention and archiving | 9.8 | 5 | 2 | 4 |
| 14 | Security and segregation of duties | 9.8 | 7 | 1 | 2 |
| 15 | Import, export and migration | 9.3 | 3 | 0 | 5 |
| | **In scope, total** | | **95** | **18** | **75** |
| 16 | Planning, budgeting and management accounting (out of scope for now) | 9.1 | 0 | 0 | 5 |
| 17 | Treasury and financial risk (out of scope for now) | 9.7 | 0 | 0 | 4 |
| 18 | Payroll (out of scope for now) | 9.5 | 0 | 0 | 3 |
| 19 | Expense claims and company cards (out of scope for now) | 9.6 | 0 | 0 | 3 |
| 20 | Consolidation and group accounting (out of scope for now) | 9.10 | 0 | 0 | 3 |
| 21 | Customs and global trade (out of scope for now) | 9.11 | 0 | 0 | 3 |

### The 10 most important missing functions for a Belgian SME

By priority: what a company needs first to keep its books and meet its
deadlines without a second package.

| Prio | Nr | Function | Why |
|---|---|---|---|
| 1 | 4.4.1, 4.4.2 | Supplier payment run with a SEPA credit transfer file (pain.001), with payment authorisation | every SME pays suppliers weekly; today each payment is typed in the bank's own site (`open-points.md`, 4 Dec 2026) |
| 2 | 7.1.1-7.2.3 | Fixed asset register with depreciation plans and the yearly depreciation entry | needed for every annual account (WER III.89, valuation rules of KB 2018); today by hand in a miscellaneous entry |
| 3 | 3.4.1, 3.4.2 | Dunning: overdue list and payment reminders | cash collection; payment status exists but nothing acts on it |
| 4 | 10.2.1, 10.2.2 | Aged receivables and payables, and a ledger per customer and supplier | daily follow-up and the year-end check of 40/44 against the open items |
| 5 | 5.1.2, 5.1.3 | CAMT.053 statements and automatic retrieval of statements | not every bank delivers CODA the same way; manual upload every day costs time |
| 6 | 9.2.1 | Accruals and deferrals (overlopende rekeningen 490-493) at year end, with automatic reversal | every year-end closing needs them (matching principle) |
| 7 | 13.2.1, 13.3.1 | Retention enforced (10 years) and a complete archive export of a company | WER III.86-III.88 and WBTW art. 60; also needed when a company leaves Obvia |
| 8 | 4.3.1 | Approval of purchase invoices with segregation of duties (R6) | control before posting and paying; designed in `access-control.md` |
| 9 | 8.1.1, 8.2.1 | Stock valuation and the year-end stock variation entry (60x/609, 3x) | inventory is part of the yearly inventory (WER III.89); quantities exist, values do not reach the books |
| 10 | 6.4.1 | VAT special regimes: co-contractor in construction, import with ET 14000, margin schemes | `open-points.md` (10 Dec 2026); needed as soon as such a transaction occurs |

Close behind: CSV export of every list (15.2.1), journal centralisation
report (2.4.1), OSS for distance sales (6.4.2), cash journal (5.3.1), foreign
currency invoices (11.1.1).

## 1. General ledger and chart of accounts

APQC 9.3 (general accounting).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 1.1 | **Chart of accounts** | | | | |
| 1.1.1 | Install the minimum chart (MAR) | WER III.84; KB 2018 art. 10-11, annex 1 | Built | `/fokonyvi-szamla/lista` (button), onboarding `/elso-inditas`; `accounts` (`load_template`), `countries/be/chart_mar.json` | 479 accounts nl/fr |
| 1.1.2 | Create, change and deactivate own accounts | WER III.84 | Built | `/fokonyvi-szamla/letrehozas`, `/fokonyvi-szamla/modositas/:id`; `accounts` | active and posting-allowed flags |
| 1.1.3 | Account reference code (for exports such as XAF) | | Built | `accounts` (`reference_code`) | scheme from the country pack; none for BE |
| 1.1.4 | Account type (balance or result, nature) used by reports | KB 2018 annex 1 | Partly | `accounts`; `annual_accounts` mapping | the class follows the MAR code; only the annual account maps accounts to rubrics |
| 1.1.5 | Used accounts cannot be deleted | WER III.87 | Built | database guards; `accounts` | |
| 1.2 | **Fiscal years** | | | | |
| 1.2.1 | Fiscal years of up to 24 months | WVV art. 1:24 § 4 | Built | `/uzleti-ev/lista`, `/uzleti-ev/letrehozas`; `fiscal_years` | CHECK in the migration |
| 1.2.2 | Dates fixed once the year has entries; closed year frozen | WER III.87 | Built | `accounting_fiscal_years_guard` | |
| 1.3 | **Dimensions and variants** | | | | |
| 1.3.1 | Analytical dimensions (cost centre, project) on entry lines | | Missing | | APQC 9.1.2; see domain 16 |
| 1.3.2 | Simplified bookkeeping (three journals) as an option | WER III.85 | Missing | | `open-points.md`, 30 Nov 2026 |

## 2. Journals and posting

APQC 9.3 (general accounting).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 2.1 | **Journals** | | | | |
| 2.1.1 | Journals by type: sales, purchase, financial, miscellaneous, opening | WER III.84 (journal and sub-journals) | Built | `/naplo/lista`, `/naplo/letrehozas`; `journals` (`create_defaults`) | `journal_type` CHECK; a financial journal has an account and IBAN |
| 2.1.2 | Journal code fixed once used | WER III.87 | Built | `accounting_journals_guard` | part of the entry number |
| 2.2 | **Entries** | | | | |
| 2.2.1 | Manual (miscellaneous) entry as a draft | WER III.84 | Built | `/konyveles/letrehozas`, `/konyveles/modositas/:id`; `journal_entries` | |
| 2.2.2 | Post: balance check, open year, active accounts | WER III.84 | Built | `/konyveles/reszletek/:id`; `journal_entries` (`post`), `accounting_entries_guard` | |
| 2.2.3 | Gap-free number per journal and year, given at posting | WER III.87 § 1, III.88 | Built | `journal_entries/repository.rs` | `{journal}/{year}/{00001}` |
| 2.2.4 | Posted entry immutable; correction by reversal | WER III.87 § 2, III.88 | Built | `journal_entries` (`reverse`); database guards | |
| 2.2.5 | Entries generated from documents (invoices, bank, VAT, year end) | WER III.84, III.86 | Built | `invoices`, `purchase_invoices`, `bank_statements`, `vat_return`, `year_end` | |
| 2.2.6 | Supporting document attached to or referenced by every entry | WER III.86 | Partly | `purchase_invoices` (attachments); invoices link their entry | a manual entry has a description but no attachment |
| 2.2.7 | Recurring entries and entry templates | | Missing | | |
| 2.2.8 | Entry import (CSV) | | Missing | | only the opening balance has an import (15.1.1) |
| 2.3 | **Period control** | | | | |
| 2.3.1 | Posting refused in a closed year | WER III.87 | Built | fiscal-year guard | |
| 2.3.2 | Lock of accounting periods (month) other than VAT | | Partly | `vat_return` period lock (ADR 0015) | only the VAT period locks; no monthly close of the books |
| 2.4 | **Centralisation** | | | | |
| 2.4.1 | Monthly summary (centralisation) per journal | WER III.84 | Missing | | the ledger is updated at posting, but no centralisation report per journal and month exists |
| 2.4.2 | Journal report (printable journal per period) | WER III.84, III.88 | Missing | `/konyveles/lista` lists entries | no report per journal with totals |

## 3. Sales and receivables

APQC 9.2 (revenue accounting).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 3.1 | **Quotes and orders** | | | | |
| 3.1.1 | Quote: draft, issue with number, PDF, e-mail | | Built | `/arajanlat/lista`, `/arajanlat/letrehozas`, `/arajanlat/reszletek/:id`; `quotes`, `sales` | series `O2027/00001` |
| 3.1.2 | Quote accepted or refused; to invoice | | Built | `quotes` (`set_status`, `to_invoice`) | |
| 3.1.3 | Sales orders and delivery notes | | Missing | | upstream worksheets cover work orders, not sales orders |
| 3.2 | **Invoicing** | | | | |
| 3.2.1 | Invoice draft with lines, VAT categories, discounts, incl./excl. VAT | WBTW art. 53; KB nr. 1 art. 5 | Built | `/szamla/letrehozas`, `/szamla/modositas/:id`; `invoices`, `sales` | |
| 3.2.2 | Finalize: gap-free yearly series, posting in the sales journal | KB nr. 1 art. 5; WER III.84 | Built | `/szamla/reszletek/:id`; `invoices` (`finalize`) | dates follow the numbers (trigger) |
| 3.2.3 | Legal mentions per VAT category on the invoice | KB nr. 1 art. 5 | Built | `countries/be/legal_mentions.json`; `GET /api/countries/legal_mentions` | |
| 3.2.4 | Structured reference (OGM) on the invoice | Febelfin standard | Built | `countries/be/ogm.rs` (code in `backend/src/countries/be/`) | from the pack: none in HU |
| 3.2.5 | PDF in the customer's language | | Built | `invoices` (`print`), `backend/templates/invoice_view.typ` | |
| 3.2.6 | Send by e-mail | | Built | `invoices` (`send`) | not tried with a real SMTP account |
| 3.2.7 | Credit note on an invoice, not above it | WBTW art. 53; KB nr. 1 | Built | `invoices` (`credit`) | |
| 3.2.8 | Recurring invoices (subscriptions) | | Missing | | |
| 3.2.9 | Invoice from delivered stock or worksheet | | Missing | | services list feeds lines; no link to stock issue |
| 3.3 | **E-invoicing** | | | | |
| 3.3.1 | Peppol UBL (BIS Billing 3.0) out at finalize | law of 6 Feb 2024 | Built | finalize dialog; `peppol` (`send`), `common/peppol` | against the local stand-in; Recommand not tried live |
| 3.3.2 | Delivery status follow-up | | Built | `peppol` (`refresh`, `jobs.rs`) | polling |
| 3.3.3 | Check whether a customer is on Peppol | | Built | customer screen; `peppol` (`verify_customer`) | |
| 3.3.4 | Invoice Response and Message Level Response | | Missing | | `open-points.md`, 4 Dec 2026 |
| 3.3.5 | E-reporting of invoices to the tax authority | announced for 2028 | Missing | | |
| 3.4 | **Receivables and collection** | | | | |
| 3.4.1 | Overdue list of customers | | Missing | | |
| 3.4.2 | Payment reminders (dunning levels, letters, interest) | | Missing | | |
| 3.4.3 | Payment status and open amount per document | | Built | `/szamla/lista`; `bank_statements` (matching), `invoices` | |
| 3.4.4 | Payment terms and due date | | Built | `/felhasznalo/beallitasok` (Invoicing); `invoicing_settings` (`payment_days`) | company default |
| 3.4.5 | Customer credit limit and blocking | | Missing | | APQC 9.2.1 |
| 3.4.6 | Write off a bad debt | | Partly | `/konyveles/letrehozas` | by hand with a miscellaneous entry and bank allocation; no function |

## 4. Purchases and payables

APQC 9.6 (accounts payable).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 4.1 | **Registration** | | | | |
| 4.1.1 | Purchase invoice draft with PDF attachment | WER III.86 | Built | `/bejovo-szamla/letrehozas`, `/bejovo-szamla/reszletek/:id`; `purchase_invoices` (attachments) | |
| 4.1.2 | Lines on expense accounts, VAT rates, deductible percentage | WBTW (deduction) | Built | `purchase_invoices` (`calc.rs`) | |
| 4.1.3 | Reverse charge for EU suppliers | WBTW (reverse charge) | Built | `purchase_invoices` | default from the company's country |
| 4.1.4 | Supplier credit notes | | Built | `purchase_invoices` (`credit`) | |
| 4.1.5 | Finalize: number, posting in the purchase journal | WER III.84 | Built | `purchase_invoices` (`finalize`) | `{journal}/2027/00001` |
| 4.1.6 | Received Peppol invoices become drafts; inbox for failures | law of 6 Feb 2024 | Built | `/peppol-postafiok/lista`; `peppol` (`inbox`, `fetch`, `retry_import`) | unknown supplier is created |
| 4.1.7 | Late invoice in a closed VAT period booked in the first open period | WBTW (return) | Built | `vat_return`, `purchase_invoices` | |
| 4.1.8 | OCR of PDF or paper invoices | | Missing | | |
| 4.1.9 | Import VAT from outside the EU (customs) | WBTW | Missing | | `open-points.md`, 3 Dec 2026 |
| 4.2 | **Purchase orders and receipt** | | | | |
| 4.2.1 | Purchase orders | | Missing | | |
| 4.2.2 | Link a purchase invoice to a stock receipt (three-way match) | | Missing | | `open-points.md`, 3 Dec 2026 |
| 4.3 | **Approval** | | | | |
| 4.3.1 | Approval before posting, register and approve by different users | internal control | Missing | | R6 in `access-control.md` |
| 4.3.2 | Approval threshold per amount | | Missing | | R6 |
| 4.4 | **Payment** | | | | |
| 4.4.1 | Payment proposal of due invoices | | Missing | | |
| 4.4.2 | SEPA credit transfer file (pain.001) with authorisation | | Missing | | `open-points.md`, 4 Dec 2026; payment authorisation in `access-control.md` |
| 4.4.3 | Supplier IBAN change confirmed by a second user | internal control | Missing | | with 4.4.2 |
| 4.4.4 | Payment status and open amount per purchase invoice | | Built | `/bejovo-szamla/lista`; `bank_statements` | |
| 4.4.5 | Supplier fees flagged for fiche 281.50 | WIB 92 art. 57 | Built | customer screen; `fiches_28150` (`beneficiary`) | see 6.3 |
| 4.4.6 | Payables follow-up (due list) | | Partly | `/bejovo-szamla/lista` | open amount per document; no due list or aged view |

## 5. Bank and cash

APQC 9.7.2 (manage cash).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 5.1 | **Statements** | | | | |
| 5.1.1 | Import CODA (Febelfin 2.x), check opening and closing balance | | Built | `/bankkivonat/lista`; `bank_statements` (`import`, `coda.rs`) | not tried with files of real banks |
| 5.1.2 | Import CAMT.053 | | Missing | | `open-points.md`, 4 Dec 2026 |
| 5.1.3 | Fetch statements automatically (bank, Codabox, PSD2) | | Missing | | `open-points.md`, 4 Dec 2026 |
| 5.1.4 | Same file twice refused | | Built | `bank_statements` | |
| 5.2 | **Reconciliation** | | | | |
| 5.2.1 | Automatic match on structured reference and amount | | Built | `/bankkivonat/reszletek/:id`; `bank_statements` (`accept_suggestion`) | |
| 5.2.2 | Manual allocation to documents, accounts, open items | | Built | `bank_statements` (`allocate`, `unallocate`, `open_documents`) | also open items of the opening balance |
| 5.2.3 | Post the statement in the financial journal | WER III.84 | Built | `bank_statements` (`post`) | |
| 5.2.4 | Matching rules (recurring counterparties, bank costs) | | Missing | | each unmatched line by hand |
| 5.3 | **Cash and payments** | | | | |
| 5.3.1 | Cash journal (cash book with daily balance) | WER III.85 (cash mutations) | Missing | | `open-points.md`, 4 Dec 2026 |
| 5.3.2 | SEPA direct debit (pain.008) for customers | | Missing | | |
| 5.3.3 | Several bank accounts, each its own financial journal | | Built | `journals` (`financial`, IBAN) | |
| 5.3.4 | Bank overdraft shown as a debt, not netted | WVV (annual accounts) | Built | `annual_accounts` | |
| 5.3.5 | Internal transfers between own accounts | | Built | `bank_statements` (allocation to account 58) | by hand per line |

## 6. VAT and other taxes

APQC 9.9 (manage taxes).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 6.1 | **Periodic VAT return** | | | | |
| 6.1.1 | Grids per posted entry, by category and rate | WBTW art. 53; form 625 | Built | `vat_return`, `countries/be/vat_return_grids.json` | |
| 6.1.2 | Return per month or quarter, drill-down per grid | WBTW art. 53 | Built | `/afa-bevallas/lista`, `/afa-bevallas/reszletek/:id`; `vat_returns` (`lines`) | |
| 6.1.3 | Manual grids (61, 62) | form 625 | Built | `vat_returns` (`update`) | grid 91 abolished |
| 6.1.4 | Intervat XML, valid against the XSD | WBTW art. 53 | Built | `vat_returns` (`xml`) | upload by hand |
| 6.1.5 | Direct filing in Intervat | | Missing | | `open-points.md`, 10 Dec 2026 |
| 6.1.6 | Close: settlement entry 4512/4112, period lock | | Built | `vat_returns` (`close`), ADR 0015 | |
| 6.1.7 | Entries without grids shown before closing | | Built | `vat_returns` (`without_grids`) | |
| 6.2 | **Listings** | | | | |
| 6.2.1 | Annual client listing with XML | WBTW art. 53quinquies | Built | `/afa-lista/ugyfel`; `vat_listings` (`clients`, `clients_xml`) | |
| 6.2.2 | Intra-Community listing with XML | WBTW art. 53sexies | Built | `/afa-lista/kozossegi`; `vat_listings` (`intra`, `intra_xml`) | |
| 6.2.3 | Corrections of earlier periods in the intra-Community listing | WBTW art. 53sexies | Missing | | `open-points.md`, 10 Dec 2026 |
| 6.3 | **Fiches 281.50** | | | | |
| 6.3.1 | Beneficiary data and box per expense account | WIB 92 art. 57 | Built | customer screen; `fiches_28150` (`beneficiary`) | |
| 6.3.2 | Paid amount per calendar year above 250 euro; Belcotax JSONL | WIB 92 art. 57 | Built | `/fiche-28150`; `fiches_28150` (`report`, `jsonl`) | pre-production schemas; final Feb 2027 |
| 6.3.3 | Direct upload to Belcotax-on-web | | Missing | | file uploaded by hand |
| 6.4 | **Special VAT cases** | | | | |
| 6.4.1 | Co-contractor (grids 45/87), import ET 14000 (grid 57), margin schemes | WBTW | Missing | | `open-points.md`, 10 Dec 2026 |
| 6.4.2 | OSS / IOSS for distance sales | Directive (EU) 2017/2455 | Missing | | `countries/eu/README.md` |
| 6.4.3 | VAT number check: format and check digits | WBTW | Built | `common/types/vat_number.rs`, `countries/be/kbo.rs` | |
| 6.4.4 | Online VIES check | | Missing | | |
| 6.4.5 | Annual VAT return of exempt or flat-rate taxpayers | WBTW | Missing | | |
| 6.5 | **Other taxes** | | | | |
| 6.5.1 | Corporate income tax return (Biztax) | WIB 92 | Missing | | prepared by the accountant outside Obvia |
| 6.5.2 | Prepayments of corporate tax (follow-up) | WIB 92 | Missing | | |
| 6.5.3 | Withholding tax on dividends and interest (form 273) | WIB 92 | Missing | | |
| 6.5.4 | Tax provision at year end (account 670/450) | | Partly | `/konyveles/letrehozas` | by hand with a miscellaneous entry |

## 7. Fixed assets and depreciation

APQC 9.3.3 (fixed-asset accounting) and 9.4 (capital projects).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 7.1 | **Asset register** | | | | |
| 7.1.1 | Register of assets (acquisition, account, date, value) | WER III.89 (inventory); KB 2018 (valuation rules) | Missing | | planned (`architecture.md`, "Year end") |
| 7.1.2 | Asset created from a purchase invoice line | | Missing | | |
| 7.2 | **Depreciation** | | | | |
| 7.2.1 | Depreciation plan per asset (straight-line, declining) | KB 2018 (valuation rules); WIB 92 | Missing | | |
| 7.2.2 | Periodic or yearly depreciation entry | | Partly | `/konyveles/letrehozas` | by hand with a miscellaneous entry |
| 7.2.3 | Disposal and sale of an asset, gain or loss | | Missing | | |
| 7.3 | **Annual account data** | | | | |
| 7.3.1 | Movements of fixed assets for the annual account (abbreviated model) | WVV; NBB models | Missing | `annual_accounts` | the full model needs acquisitions, disposals, depreciation per category; typed today where the model asks |
| 7.3.2 | Capital projects (assets under construction) | | Missing | | APQC 9.4 |

## 8. Inventory valuation (accounting side)

APQC 9.3.2 (general accounting). Quantities and warehouses are upstream
modules (domain 12); here only what reaches the books.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 8.1 | **Valuation** | | | | |
| 8.1.1 | Valuation method (FIFO, weighted average, standard cost) | KB 2018 (valuation rules) | Missing | | |
| 8.1.2 | Stock quantities per warehouse and movements with a unit price | | Partly | `/raktarkeszlet/lista`, `/raktarkeszlet-mozgas/...`; `inventory`, `inventory_movements` | upstream; prices as f64, no value per product |
| 8.2 | **Postings** | | | | |
| 8.2.1 | Year-end stock variation entry (3x against 609/71) | WER III.89-III.90 | Missing | | by hand today |
| 8.2.2 | Perpetual stock postings at receipt and issue | | Missing | | |
| 8.3 | **Inventory count** | | | | |
| 8.3.1 | Yearly count and inventory book | WER III.89 | Partly | `inventory` (quantities) | no count session, no inventory book |
| 8.3.2 | Write-down of slow or obsolete stock | KB 2018 (valuation rules) | Missing | | |

## 9. Period and year-end closing

APQC 9.3.2 (general accounting).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 9.1 | **Year-end closing** | | | | |
| 9.1.1 | Preview and simulation of the closing | | Built | `/uzleti-ev/zaras/:id`; `year_end` (`preview`, `simulate`) | |
| 9.1.2 | Allocation of the result (69/79, 14, 47x) | WVV | Built | `year_end` (`close`) | accounts in the invoicing settings |
| 9.1.3 | Opening entry per contact in journal OPE of the next year | | Built | `year_end`, `journals` (`opening`) | |
| 9.1.4 | Provisional opening balances until the previous year is closed | | Built | `accounting_reports` (`opening_provisional`) | |
| 9.1.5 | Closed year frozen | WER III.87 | Built | fiscal-year guard | |
| 9.1.6 | Warnings before closing (open VAT returns, drafts) | | Partly | `year_end` | warns on open VAT returns; drafts not checked (accountant question 6) |
| 9.2 | **Closing entries** | | | | |
| 9.2.1 | Accruals and deferrals (490-493) with automatic reversal | KB 2018 (matching) | Missing | | |
| 9.2.2 | Provisions and write-downs on receivables | KB 2018 (valuation rules) | Missing | | by hand |
| 9.3 | **Opening balance** | | | | |
| 9.3.1 | Opening balance of the first year from CSV with open items | | Built | `/uzleti-ev/nyitomerleg/:id`; `opening_balances` (`import`, `save`, `post`) | |
| 9.3.2 | Open items of the opening balance matched in the bank | | Built | `opening_balances` (`open_items`), `bank_statements` | |
| 9.4 | **Period close** | | | | |
| 9.4.1 | Closing checklist (statements posted, VAT closed, depreciation, stock) | | Missing | | |
| 9.4.2 | Reopen a closed period or year with an audit record | | Missing | | deliberately not offered today |

## 10. Reporting

APQC 9.3.4 (financial reporting).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 10.1 | **Ledgers and balances** | | | | |
| 10.1.1 | Trial balance (proef- en saldibalans) up to a date | WER III.84 | Built | `/fokonyvi-kivonat`; `accounting_reports` (`trial_balance`) | |
| 10.1.2 | General ledger card per account and year | WER III.84 | Built | `/fokonyvi-karton`; `accounting_reports` (`general_ledger`) | per account only |
| 10.1.3 | Reports as PDF or spreadsheet | | Partly | on screen | annual account PDF only; trial balance and ledger have no download |
| 10.2 | **Sub-ledgers** | | | | |
| 10.2.1 | Ledger per customer and supplier (open items, history) | | Missing | | the general ledger has no contact filter |
| 10.2.2 | Aged receivables and payables | | Missing | | |
| 10.3 | **Financial statements** | | | | |
| 10.3.1 | Balance sheet and profit and loss on screen, during the year | | Partly | `/eves-beszamolo`; `annual_accounts` | only inside the annual account of a closed year model |
| 10.3.2 | NBB annual account (micro and abbreviated, with and without capital), PDF and XBRL | WVV art. 3:1 ff.; WER III.90 | Built | `/eves-beszamolo`; `annual_accounts` (`pdf`, `xbrl`) | Arelle clean; filing not tried |
| 10.3.3 | Full model and consolidated accounts | WVV; WER III.91 | Missing | | only micro and abbreviated |
| 10.3.4 | Filing at the NBB from Obvia | NBB filing | Missing | | XBRL uploaded by hand |
| 10.3.5 | Comparison with the previous year | WVV (models) | Built | `annual_accounts` (`previous_filing`) | in the annual account |
| 10.4 | **Management reporting** | | | | |
| 10.4.1 | Dashboard with key figures (cash, receivables, result) | | Missing | `/vezerlopult` | the dashboard shows shortcuts only |
| 10.4.2 | Revenue and cost per month, per customer, per product | | Partly | `/szamla/lista`, `/bejovo-szamla/lista` | lists with filters; no report |

## 11. Multi-currency

APQC 9.10 (international funds) and 9.11.4 (currency conversion).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 11.1 | **Documents** | | | | |
| 11.1.1 | Sales invoices in a foreign currency | KB nr. 1 art. 5 (VAT in euro) | Missing | | `"EUR"` written in `peppol/build.rs`; no currency column on invoices |
| 11.1.2 | Purchase invoices in a foreign currency | | Missing | | |
| 11.2 | **Rates and revaluation** | | | | |
| 11.2.1 | Exchange rates (ECB), dated | | Missing | | `european-standard.md` (EU layer) |
| 11.2.2 | Exchange differences at payment (654/754) | | Missing | | |
| 11.2.3 | Year-end revaluation of open items in foreign currency | KB 2018 (valuation rules) | Missing | | |
| 11.3 | **Currency list** | | | | |
| 11.3.1 | Currency list (ISO 4217) | | Partly | `currencies` (upstream table, select list via other modules) | not used by the fork's documents |

## 12. Master data

APQC 9.2.1, 9.6.1 and 9.3.1.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 12.1 | **Contacts** | | | | |
| 12.1.1 | Customers and suppliers in one contact list | | Built | `/vevo/lista`, `/beszallito/lista`, `/vevo/letrehozas`; `customers` | |
| 12.1.2 | VAT number, enterprise number, address in the country's format | WBTW | Built | `customers`, `countries/*/address.json` | |
| 12.1.3 | Language, Peppol identifier, default expense account, IBAN | | Built | `customers` | |
| 12.1.4 | Payment terms per contact | | Missing | | company default only (3.4.4) |
| 12.2 | **Products and services** | | | | |
| 12.2.1 | Products with sale price and VAT | | Built | `/termek/lista`; `products` | |
| 12.2.2 | Services with default price | | Built | `/szolgaltatas/lista`; `services` | f64 price (upstream) |
| 12.2.3 | Revenue and expense account per product | | Missing | | the account comes from the settings or the supplier |
| 12.3 | **Taxes** | | | | |
| 12.3.1 | VAT rates with EU category, VATEX code, legal mention | WBTW; KB nr. 20 | Built | `/ado/lista`; `taxes`, `countries/be/vat_rates.json` | |
| 12.3.2 | Dated rates from the country pack | | Built | `countries/*/vat_rates.json` | |
| 12.4 | **Company** | | | | |
| 12.4.1 | Onboarding: country, chart, journals, rates, identifiers | | Built | `/elso-inditas`; `countries/onboarding.rs` | |
| 12.4.2 | Company profile (name, address, VAT number, IBAN) | KB nr. 1 art. 5 | Built | `/felhasznalo/beallitasok` (My details); `owner_profile` | |
| 12.4.3 | Accounting settings: default journals and accounts, VAT period, closing accounts | | Built | `/felhasznalo/beallitasok` (Invoicing); `invoicing_settings` | |
| 12.4.4 | Peppol registration of the company | | Built | `/felhasznalo/beallitasok` (Invoicing); `peppol` (`register_company`) | |
| 12.4.5 | Several companies per user, switch company | | Built | `/adatbazis/lista`; `manager/tenants` | |
| 12.5 | **Stock master data** | | | | |
| 12.5.1 | Warehouses | | Built | `/raktar/lista`; `warehouses` | upstream |
| 12.5.2 | Reservations of stock | | Partly | `/raktarkeszlet-foglalas/...`; `inventory_reservations` | upstream; no link to quotes or invoices |

## 13. Audit trail, retention and archiving

APQC 9.8 (internal controls).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 13.1 | **Audit trail** | | | | |
| 13.1.1 | Posted entries, final documents, closed periods immutable in the database | WER III.87 § 2, III.88 | Built | triggers (ADR 0004), `backend/testing/sql/*.sql` | trigger tests not in CI |
| 13.1.2 | Who posted, finalized, closed (user and time) | WER III.87 | Built | `posted_by_id`, `finalized_by_id`, `closed_by_id` columns | |
| 13.1.3 | Access log: permission changes and refusals | | Built | `/hozzaferesi-naplo`; `access` (`audit_log`) | append-only |
| 13.1.4 | Change history of drafts and master data | | Partly | `activity_feed`, `comments` (upstream records) | not on the fork's accounting documents |
| 13.2 | **Retention** | | | | |
| 13.2.1 | Retention periods enforced (10 years VAT, 7 years WER) | WER III.86, III.88; WBTW art. 60 | Missing | | recorded only (country-pack decision 11) |
| 13.2.2 | Deletion of a company refused within the retention period | WER III.88; WBTW art. 60 | Missing | `tenants/delete` | a company can be deleted today |
| 13.3 | **Archive** | | | | |
| 13.3.1 | Complete archive export of a company (entries, documents, PDFs, attachments) | WER III.88; WBTW art. 60 | Missing | | |
| 13.3.2 | Documents stored with the books (invoice PDFs, attachments) | WER III.86 | Partly | `purchase_invoices` (attachments) | sales PDFs are rendered on demand, not stored as issued |
| 13.3.3 | GDPR export and erasure of a person's data, respecting retention | GDPR | Missing | | `european-standard.md` |
| 13.4 | **Backups** | | | | |
| 13.4.1 | One database per company (back-up and restore per company) | | Built | `manager/tenants`, `common/database.rs` | back-ups are run on the server, not by Obvia |
| 13.4.2 | Golden files and official validators for generated output | | Built | `golden_tests.rs`, `backend/testing/*` | validators skipped without environment variables |

## 14. Security and segregation of duties

APQC 9.8. Design and status in [access-control.md](access-control.md).

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 14.1 | **Access** | | | | |
| 14.1.1 | Permission per route, deny by default | | Built | `backend/src/access`, `backend/testing/permissions.txt` | R0-R2 |
| 14.1.2 | Standard roles (bedrijfsbeheerder ... externe accountant) | | Built | `/szerepkorok`; `access/roles.rs` | |
| 14.1.3 | Custom roles, members, invitations | | Built | `/tagok`, `/meghivok`, `/szerepkorok`; `access/admin.rs` | R4a, R4b |
| 14.1.4 | Screens follow the permissions | | Built | `access/lib/permissions.ts`, `AccessGate` | R3 |
| 14.1.5 | Two-factor login, required for administrators | | Built | `/felhasznalo/beallitasok`; `manager/two_factor` | R4c |
| 14.1.6 | Scopes per journal and per warehouse | | Missing | | R5 |
| 14.2 | **Segregation of duties** | | | | |
| 14.2.1 | Prepare versus authorise payments | internal control | Missing | | with pain.001 (4.4.2); register versus approve is 4.3.1 |
| 14.2.2 | Separate close rights (VAT period, year) per role | | Built | roles: boekhouder prepares, financieel directeur closes | |
| 14.3 | **Instance** | | | | |
| 14.3.1 | System administrator (companies, users, recovery) | | Partly | `obvia_cli access ...` | command line only; screens in R7 |
| 14.3.2 | Self-service company creation switch | | Built | `[instance]` config | decision 16 |

## 15. Import, export and migration

APQC 9.3.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 15.1 | **Import** | | | | |
| 15.1.1 | Opening balance from CSV (accounts and open items) | | Built | `/uzleti-ev/nyitomerleg/:id`; `opening_balances` (`csv.rs`) | Windows-1252 |
| 15.1.2 | Contacts and products from CSV | | Missing | | |
| 15.1.3 | History of entries from another package | | Missing | | |
| 15.2 | **Export** | | | | |
| 15.2.1 | CSV export of every list | | Missing | | only the access log exports CSV |
| 15.2.2 | Declaration files (Intervat XML, listings, Belcotax JSONL, NBB XBRL) | | Built | `vat_returns`, `vat_listings`, `fiches_28150`, `annual_accounts` | |
| 15.2.3 | Standard audit file (SAF-T; XAF in NL) | | Missing | | XAF only on `land-nl` |
| 15.2.4 | Export for the accountant's package (Adsolut, Exact, ...) | | Missing | | |
| 15.3 | **Interfaces** | | | | |
| 15.3.1 | REST API with OpenAPI document | | Built | `/api/swagger-ui`; `common/api_docs.rs` | |

## 16. Planning, budgeting and management accounting (out of scope for now)

APQC 9.1.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 16.1 | **Planning** | | | | |
| 16.1.1 | Budget per account and period | | Missing | | |
| 16.1.2 | Forecast and cash-flow plan | | Missing | | |
| 16.2 | **Cost accounting** | | | | |
| 16.2.1 | Cost centres and allocation keys | | Missing | | see 1.3.1 |
| 16.2.2 | Cost price per product or job | | Missing | | |
| 16.3 | **Performance** | | | | |
| 16.3.1 | Budget against actual, ratios | | Missing | | |

## 17. Treasury and financial risk (out of scope for now)

APQC 9.7.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 17.1 | **Treasury** | | | | |
| 17.1.1 | Cash position over all banks | | Missing | | |
| 17.1.2 | Loans and investments with repayment schedules | | Missing | | |
| 17.2 | **Risk** | | | | |
| 17.2.1 | Hedging of currency and interest | | Missing | | |
| 17.2.2 | Fraud and dispute cases | | Missing | | |

## 18. Payroll (out of scope for now)

APQC 9.5. In Belgium done by a social secretariat; Obvia would only book its
summary.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 18.1 | **Payroll** | | | | |
| 18.1.1 | Time registration | | Missing | | |
| 18.1.2 | Pay calculation and payroll taxes | | Missing | | social secretariat |
| 18.1.3 | Import of the payroll journal of the social secretariat | | Missing | | the useful first step |

## 19. Expense claims and company cards (out of scope for now)

APQC 9.6.2-9.6.3.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 19.1 | **Expenses** | | | | |
| 19.1.1 | Expense claims of employees with receipts | WER III.86 | Missing | | |
| 19.1.2 | Reimbursement | | Missing | | |
| 19.1.3 | Company credit card statements | | Missing | | |

## 20. Consolidation and group accounting (out of scope for now)

APQC 9.10.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 20.1 | **Group** | | | | |
| 20.1.1 | Intercompany transactions and eliminations | | Missing | | |
| 20.1.2 | Consolidated accounts | WER III.91; WVV | Missing | | |
| 20.1.3 | Group reporting in several currencies | | Missing | | |

## 21. Customs and global trade (out of scope for now)

APQC 9.11.

| Nr | Function | Legal basis (BE) | Obvia status | Where in Obvia | Notes |
|---|---|---|---|---|---|
| 21.1 | **Trade** | | | | |
| 21.1.1 | Customs declarations and duties | | Missing | | |
| 21.1.2 | Intrastat statistics | NBB (Intrastat) | Missing | | above the thresholds only |
| 21.1.3 | Product classification (CN codes), origin | | Missing | | |

## Screen map

The menu as it is today (`frontend/src/components/navigation.tsx`), with the
page routes of `App.tsx` and the module of the page map
(`access/lib/permissions.ts`). Labels in English and Dutch (`nav.*` in
`frontend/src/i18n/locales/en.ts` and `nl.ts`). CRUD pages follow one
pattern: `/<x>/lista` (list), `/<x>/letrehozas` (new), `/<x>/modositas/:id`
(edit), `/<x>/reszletek/:id` (view).

### Menu today

| Menu section (en / nl) | Item (en / nl) | Route | Page module |
|---|---|---|---|
| Dashboard / Overzicht | Dashboard / Overzicht | `/vezerlopult` | none |
| Companies / Bedrijven | Companies / Bedrijven | `/adatbazis/lista` | none |
| Master data / Basisgegevens | Customers / Klanten | `/vevo/lista` | contacts |
| | Warehouses / Magazijnen | `/raktar/lista` | warehouses |
| | Tax rates / Btw-tarieven | `/ado/lista` | taxes |
| Inventory / Voorraadbeheer | Products / Producten | `/termek/lista` | products |
| | Stock / Voorraad | `/raktarkeszlet/lista` | stock |
| Workflow / Werkopvolging | Services / Diensten | `/szolgaltatas/lista` | products |
| | Tasks / Taken | `/feladat/lista` | work |
| | Worksheets / Werkbonnen | `/munkalap/lista` | work |
| | Handovers / Opleveringen | `/atadas-atvetel/lista` | work |
| Sales / Verkoop | Quotes / Offertes | `/arajanlat/lista` | quotes |
| | Invoices / Facturen | `/szamla/lista` | sales_invoices |
| Purchases / Aankoop | Suppliers / Leveranciers | `/beszallito/lista` | contacts |
| | Purchase invoices / Aankoopfacturen | `/bejovo-szamla/lista` | purchase_invoices |
| | Peppol inbox / Peppol-inbox | `/peppol-postafiok/lista` | purchase_invoices |
| Accounting / Boekhouding | Journal entries / Boekingen | `/konyveles/lista` | journal_entries |
| | Bank statements / Bankuittreksels | `/bankkivonat/lista` | bank |
| | VAT returns / Btw-aangiftes (pack report `vat_returns`) | `/afa-bevallas/lista` | vat_returns |
| | Client listing / Klantenlisting (pack report `vat_listings`) | `/afa-lista/ugyfel` | vat_listings |
| | Intra-Community listing / Intracommunautaire opgave (pack report `vat_listings`) | `/afa-lista/kozossegi` | vat_listings |
| | Forms 281.50 (fees) / Fiches 281.50 (erelonen) (pack report `fiches_28150`) | `/fiche-28150` | fiches_28150 |
| | Annual accounts / Jaarrekening (pack report `annual_accounts`) | `/eves-beszamolo` | annual_accounts |
| | Chart of accounts / Rekeningschema | `/fokonyvi-szamla/lista` | accounts |
| | Journals / Dagboeken | `/naplo/lista` | journals |
| | Fiscal years / Boekjaren | `/uzleti-ev/lista` | fiscal_years |
| | Trial balance / Proef- en saldibalans (also active on the ledger card) | `/fokonyvi-kivonat` | accounting_reports |
| Users and roles / Gebruikers en rollen | Members / Leden | `/tagok` | users |
| | Invitations / Uitnodigingen | `/meghivok` | users |
| | Roles / Rollen | `/szerepkorok` | users |
| | Access log / Toegangslogboek | `/hozzaferesi-naplo` | audit_log |
| Home / Startpagina | Home / Startpagina (logged out only) | `/` | none |
| My account / Mijn account | Log in, Register (logged out only); Settings / Instellingen; Log out / Afmelden | `/bejelentkezes`, `/regisztracio`, `/felhasznalo/beallitasok` | none |

Pages without a menu item: `/fokonyvi-karton` (General ledger card /
Grootboekkaart, from the trial balance or an account), `/uzleti-ev/zaras/:id`
(year close, module year_end), `/uzleti-ev/nyitomerleg/:id` (opening balance,
module opening_balances), `/afa-bevallas/reszletek/:id`,
`/bankkivonat/reszletek/:id`, `/raktarkeszlet-mozgas/...` and
`/raktarkeszlet-foglalas/...` (from a stock item), `/munkalap/:referenceId/feladat/letrehozas`,
`/elso-inditas` (onboarding), `/meghivas` (invitation, public),
`/email_megerosites/:id`, `/elfelejtett_jelszo`. The settings page
`/felhasznalo/beallitasok` holds three panels: My details (owner profile),
Two-factor authentication, Invoicing (invoicing settings with the default
journals and accounts, VAT period, closing accounts, and the Peppol
registration). The dashboard `/vezerlopult` shows 12 shortcut tiles
(companies, customers, warehouses, taxes, products, stock, services, tasks,
worksheets, quotes, invoices, journal entries) and the transition notice.

### Per domain

| Domain | Menu items and routes today | Remarks for the new layout |
|---|---|---|
| 1 General ledger and chart of accounts | Accounting > Chart of accounts `/fokonyvi-szamla/*`; Accounting > Fiscal years `/uzleti-ev/lista`, `/uzleti-ev/letrehozas`, `/uzleti-ev/modositas/:id` | configuration, not daily work |
| 2 Journals and posting | Accounting > Journal entries `/konyveles/*`; Accounting > Journals `/naplo/lista`, `/naplo/letrehozas`, `/naplo/modositas/:id` | journals are configuration; entries daily |
| 3 Sales and receivables | Sales > Quotes `/arajanlat/*`; Sales > Invoices `/szamla/*` (credit notes in the same list); Master data > Customers `/vevo/*` | customers sit under master data, suppliers under purchases: one contact list split in two menus |
| 4 Purchases and payables | Purchases > Suppliers `/beszallito/lista`; Purchases > Purchase invoices `/bejovo-szamla/*`; Purchases > Peppol inbox `/peppol-postafiok/lista` | |
| 5 Bank and cash | Accounting > Bank statements `/bankkivonat/lista`, `/bankkivonat/reszletek/:id` | daily work, today hidden in the long accounting section |
| 6 VAT and other taxes | Accounting > VAT returns `/afa-bevallas/*`; Client listing `/afa-lista/ugyfel`; Intra-Community listing `/afa-lista/kozossegi`; Forms 281.50 `/fiche-28150` | Belgian pack reports, shown by `report` key |
| 7 Fixed assets | none | |
| 8 Inventory valuation | Inventory > Stock `/raktarkeszlet/*` (quantities, upstream) | |
| 9 Closing | `/uzleti-ev/zaras/:id`, `/uzleti-ev/nyitomerleg/:id` (no menu item, from Fiscal years); VAT close in `/afa-bevallas/reszletek/:id` | no entry point "closing" in the menu |
| 10 Reporting | Accounting > Trial balance `/fokonyvi-kivonat`; `/fokonyvi-karton` (no menu item); Accounting > Annual accounts `/eves-beszamolo` | annual account is a declaration (6) and a report (10) |
| 11 Multi-currency | none | |
| 12 Master data | Master data > Customers, Warehouses, Tax rates; Inventory > Products; Workflow > Services; Companies `/adatbazis/lista`; Settings `/felhasznalo/beallitasok` (company profile, invoicing settings, Peppol); `/elso-inditas` | company settings live under "My account", next to the user's own two-factor settings |
| 13 Audit trail | Users and roles > Access log `/hozzaferesi-naplo` | |
| 14 Security | Users and roles > Members `/tagok`, Invitations `/meghivok`, Roles `/szerepkorok`; Settings (two-factor) | |
| 15 Import and export | no menu item: imports are buttons on Bank statements (CODA) and the opening balance page; exports are buttons on each declaration | |
| Outside accounting (upstream work modules) | Workflow > Tasks `/feladat/*`, Worksheets `/munkalap/*`, Handovers `/atadas-atvetel/*`; Inventory > Stock movements and reservations | belong to an operations app, not to accounting |

Observations for the new layout: the Accounting section holds 11 items from
five domains (2, 5, 6, 9/10, 1); the dashboard repeats the menu as tiles
instead of showing figures; contacts are split over two sections; company
settings are under "My account". An app layout (one app per group of domains:
Sales, Purchases, Bank, Accounting, Declarations, Inventory, Settings) with the
menus inside each app following this decomposition removes these overlaps.
