# Foreign currencies

Backlog 13 (`risks-and-roadmap.md`). Quotes, sales orders, invoices,
credit notes, purchase orders, purchase invoices and bank statements can be
in another currency than the company's. The books stay in the company
currency: every entry line has its company amount, and the lines of a
document in another currency also keep the amount in that currency. Odoo
18 is the functional reference (`res.currency`, `res.currency.rate`,
"Automatic Currency Rates", the exchange difference journal).

## Modules

| Part | Where | Why there |
|---|---|---|
| Currency, rate and rate date on documents; company amounts of entry lines; conversion, VAT in company currency, carrying values and exchange differences of bank allocations | core: migration `20270102090000_currency_core`, `backend/src/tenant/document_currency.rs` | the invariant every document and the bank need; existing rows get the company currency and rate 1 |
| Active currencies, the rate table and its history, ECB rates (job and button), exchange accounts, the settings, the routes and the screen | crate `obvia-currency` (feature `currency`, in `full`), module `currency`, migration `20270102100000_currency_rates` | optional: a company that only works in its own currency needs none of it |
| Default rate source and the gain and loss accounts per country | pack: `countries/be/currency.json`, `countries/hu/currency.json`, `CountryPack::currency_rules` | country values come from the packs |

The core asks the crate through the hook `CurrencyRates`
(`backend/src/modules/hooks.rs`, ADR 0019): is the module active, is a
currency active, the rate of a day, the exchange accounts. Without the
crate in the build, or with the module off, every document is in company
currency and a document or bank line in another currency is refused with
a clear message. No crate depends on `obvia-currency` (the purchase-order
tests use it as a dev-dependency). A reduced build leaves it out
(`backend/testing/builds/check_builds.py` builds without `full`).

The company currency is `company_currency` (one row): HUF for a Hungarian
company, EUR otherwise, set from the pack at onboarding
(`countries/<cc>/setup.json`). It cannot change once an entry is posted
(trigger `company_currency_guard`).

## Rates

A rate is the number of units of the currency for one unit of the company
currency, as the ECB and Odoo quote it: 1 EUR = 1.0850 USD. The company
amount is the document amount divided by the rate, rounded half away from
zero to the cent. Rates are stored with 18 decimals (`numeric(30, 18)`).

| Source | How |
|---|---|
| Typed | Currencies > Rates, one rate per currency and day; a typed rate replaces an ECB rate of that day, an ECB fetch never replaces a typed one |
| ECB | the euro reference rates (`eurofxref-daily.xml`, or the last 90 days with the button). Fixed https address, no redirects, no proxy, 30 s timeout, 2 MiB at most, three attempts. The job runs every three hours under `common::job_lock` and fetches once a day when the source is `ecb` and "fetch automatically" is on. For a company in HUF the rates are crossed through the euro (USD per HUF = USD per EUR / HUF per EUR, 12 decimals) |
| On the document | a rate agreed with the customer or supplier, typed on the draft ("manual"); kept when the document is finalized |

No rate for the day: the last known rate before it is used, and the
document shows its date (Odoo does the same). No rate at all: finalizing
is refused ("Nincs árfolyam erre a napra vagy korábbra").

The rate of a document is fixed when it is finalized (invoice and purchase
invoice: their date; purchase order: the confirmation, at the order date).
A credit note takes the rate of the invoice it credits (deviation below).
Every change of a rate is kept in `currency_rate_history` (who, when,
before and after); that table refuses updates and deletes, and the down
migration keeps it.

## Documents

| Document | In another currency |
|---|---|
| Quote, sales order | currency and rate stored; the rate is indicative until the invoice; the invoice made from it takes its currency and gets the rate of its own date |
| Invoice, credit note | totals in the document currency; net, VAT and total in company currency stored (`total_*_company`); the entry in company currency with `amount_currency` on the lines |
| Purchase order | prices in the order currency (vendor prices per currency); the rate is fixed at the confirmation; receipts value the stock in company currency at that rate |
| Purchase invoice | as an invoice; a bill of an order takes the order's currency; the three-way match compares unit prices in company currency |
| Bank statement | in the currency of its bank journal (`accounting_journals.currency_code`, empty: the company's); a CODA file in another currency is read when the journal is in it, at the rate of the statement day |
| Opening items | an open item of the opening balance can carry its currency and the amount open in it; its debit or credit is the company value |

Documents are kept in currencies with two decimals: a currency with 0, 3
or 4 (JPY, KWD) is refused for now (open point). HUF has two decimals in
ISO 4217; its cash rounding to 5 forint is stored on the currency for the
cash screens.

The margin scheme can only be invoiced in company currency (its VAT is
computed on the margin in the company's own books).

### VAT in company currency

The VAT on a document in another currency is declared in the company
currency. Obvia converts each tax's base once and computes the VAT on the
converted base, so the VAT return grids (which read the company amounts)
equal what the document shows in euro.

| Country | Rule | Source | Certainty |
|---|---|---|---|
| BE | An invoice may be in any currency; the VAT amount must be stated in euro. Conversion at the rate agreed in the contract or on the invoice, otherwise the last rate published by the ECB (the reference rate) on the day the VAT becomes due | WBTW art. 27 §2; KB nr. 1 of 29 December 1992, art. 5 §1 (the VAT in EUR on the invoice); VAT Directive 2006/112/EC art. 91 and 230 | WBTW art. 27 §2 and the directive certain; the paragraph of KB nr. 1 to confirm by the accountant |
| HU | The tax base is converted at the selling rate of the bank on the day of the supply, or, after a notification binding for a year, at the rate of the MNB; or at the ECB rate | Áfa tv. (2007. évi CXXVII. törvény) 80. § and 80/A. § | proposal, to confirm by a Hungarian accountant; the MNB rates are not fetched (open point): type them, or use the ECB cross rate |

The invoice PDF shows the currency, the rate with its date, and the net,
VAT and total in company currency. Quotes and orders show the currency and
the indicative rate.

### Peppol

An invoice in another currency is sent with `DocumentCurrencyCode` (BT-5)
its currency and `TaxCurrencyCode` (BT-6) the company currency; the second
`TaxTotal` carries only the VAT in the company currency (BR-53). A
received invoice in another currency becomes a draft purchase invoice in
that currency when the currency is active; otherwise it is refused with
"A számla pénzneme nincs bekapcsolva (Pénznemek): USD".

## Payments and exchange differences

A bank allocation keeps three amounts: `amount` in the currency of the bank
line (as before), `amount_company` its value in company currency and
`amount_currency` what it settles in the document currency, with
`exchange_difference` in company currency (positive: a gain).

- A payment in company currency of a document in another currency settles
  `bank × rate of the payment day` of it (Odoo: the payment's amount in
  currency). A rest of one cent or less is settled too. A payment that
  converts to up to 5 % more than the open amount settles it fully (bank
  and table rates differ); more is refused ("exceeds the open amount").
- The receivable or payable goes off at its carrying value: the share of
  the booked company value (`open company × settled / open`), the last
  payment takes what is left, so the account ends at exactly zero.
- The difference between the bank amount and that carrying value goes to
  the gain or loss account (BE: 754 and 654 of the MAR). They are set in
  Currencies > Settings, proposed from the pack; without them a payment
  with a difference is refused.
- A bank account in another currency: its lines are converted at the
  statement's rate; a document in the same currency settles exactly the
  line's amount.
- SEPA payments and the payment follow-up stay in the company currency:
  documents in another currency are left out of payment proposals and
  reminders (paid and followed up by hand).

Unallocating reverses the entry with its currency amounts.

Unrealised differences (the revaluation of open items at year end, MAR
655/755) are not booked: Odoo has it in Enterprise only; OCA
`account_multicurrency_revaluation` is the reference for a later step
(open point).

## Stock

A receipt of a purchase order in another currency values the stock layer
at the order's rate: unit cost in company currency = unit price / rate
(FIFO and average as before). The bill at another rate leaves a price
difference like any other price change. Landed costs are entered in
company currency (as in Odoo).

## Reports

The VAT return, the general ledger, the trial balance, aged balances and
the partner ledger stay in company currency (they read entry lines).
Documents and open items show their currency next to the amounts in the
lists of the bank matching (`currency_code`, `open_amount_company`).

## Access (decision 36, proposed)

Module `currencies`, actions view and administer.

| Role | Currencies |
|---|---|
| Bedrijfsbeheerder | all |
| Boekhouder | view, administer |
| Financieel directeur, verkoper, aankoper, auditor, externe accountant, lid (overgang) | view |
| Magazijnmedewerker | none |

Choosing a currency or typing a rate on a document is part of that
document's create and update rights.

## API

Every change of version 1 is additive: new optional input fields
(`currency_code`, `currency_rate` on quotes, orders, invoices, purchase
invoices) and new output fields. The routes of the module are under
`/api/currencies/` (not in version 1).

## Screens

| Where | What |
|---|---|
| Accounting > Currencies (`/penznem/lista`) | the currencies in use (add, switch off), the rate table (type a rate, delete one, fetch the ECB rates now), the settings (rate source, automatic fetch, gain and loss accounts with the proposal of the country pack); buttons only with Administer |
| Quote, order, invoice, purchase invoice form | Currency (the company one and the active ones) and, for another currency, an agreed rate; empty uses the rate of the table, shown under the field with its date, or a warning when the table has none on or before the document date |
| Quote, order, invoice view | currency, rate with its date (or "agreed") and, once final, the totals in company currency |

Amounts show with the currency code and its decimals (`formatMoney` in
`src/lib/amount.ts`), names in the user's language (`Intl.DisplayNames`).
The screens are in `components/modules/currency` and their texts in
`src/i18n/locales/currency/` (hu, en, nl, fr); a build without the
feature leaves both out (docs/build-profiles.md).

## Deviations from Odoo

| Odoo | Obvia | Why |
|---|---|---|
| A credit note gets the rate of its own date | the rate of the invoice it credits | the credit note nets against its invoice in the open amounts without an exchange difference, and corrects the VAT of that invoice exactly |
| Currencies with any decimals | documents only in currencies with two decimals | the amount columns have two decimals; 0 and 3 decimals need their own rounding (open point) |
| Exchange differences in a separate journal entry | in the bank entry itself | one entry per statement, as the bank posting already is |
| Unrealised revaluation (Enterprise) | not built | open point |

## Tests

| Test | What |
|---|---|
| `document_currency` unit and property tests | conversion and rounding, converted bases per tax, partial payments that add up to the booked value |
| `obvia-currency` `ecb` tests | the daily and 90-day files (fixtures with made-up rates), refusals, the HUF cross rate |
| `db_tests::a_dollar_invoice_paid_at_another_rate_books_the_difference` | USD invoice at 1.10 paid at 1.20: receivable off at 1100.00, loss 91.67 on 654 |
| `db_tests::partial_payments_settle_their_share_of_the_booked_value` | two payments at 1.20 and 1.00: loss 45.45, gain 55.45, receivable off at exactly 1100.00 |
| `db_tests::a_foreign_invoice_needs_the_module` | module off: refused |
| purchase orders `a_pound_order_is_received_into_stock_in_euro` | GBP order at 0.80: stock layer 100.00 EUR, bill in GBP leaves no difference |
| Peppol `a_dollar_invoice_gives_the_vat_in_euro` | BT-5, BT-6, the second TaxTotal |
| print `test_a_dollar_invoice_prints_the_vat_in_euro` | the PDF shows currency, rate, VAT in euro |
| frontend `currency.test.tsx`, `Currencies.test.tsx` | the currencies a document offers, the rate hint, hidden without module or permission, the company totals of a view, adding a currency and saving a rate |
