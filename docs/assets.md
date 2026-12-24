# Fixed assets

Point 5 of the plan, second half: fixed assets, their depreciation board,
the entries, the asset register. Built on 24 December 2026 (branch
`assets`). The stock valuation is in [stock-valuation.md](stock-valuation.md).

Odoo's asset module (`account_asset`) is Enterprise: none of its code was
read or used. The flow, the statuses and the screen names follow its
public documentation only (Accounting > Assets, asset models, the
depreciation board, Confirm, Pause, Modify, Sell or Dispose). The
computation follows OCA `account-financial-tools`, module
`account_asset_management` 18.0 (AGPL-3.0): its test cases are ported to
Rust tests. No code is copied or translated (`THIRD_PARTY_NOTICES.md`).
The Belgian rules and account codes are in the country pack
(`countries/be/assets.json`).

## Screens

| Screen | Where | Path |
|---|---|---|
| Activa (list, "Boeken tot", from purchase lines) | Boekhouding | `/targyi-eszkoz/lista` |
| Activa, one asset (board, entries, Confirm, Pause, Resume, Modify, Sell or Dispose) | from the list | `/targyi-eszkoz/reszletek/:id` |
| Activamodellen and settings (threshold, automatic posting, journal, gain and loss accounts; models from the pack) | Boekhouding | `/eszkozmodell/lista` |
| Activaregister (a period, CSV, PDF) | Rapporten > Waardering | `/targyi-eszkoz-nyilvantartas` |
| "Te bevestigen activa: n", "Te boeken afschrijvingen: n" | Te doen (dashboard), with assets.view | |

## Odoo and Obvia

| Odoo (documentation) | Obvia |
|---|---|
| Asset model: method, duration, accounts (Fixed Asset, Depreciation, Expense), journal, create from bills | `asset_models`; method `linear`, `degressive`, `degressive_then_linear`; a number of months or years; `auto_create` makes draft assets from purchase lines on its asset account |
| Draft, Running, Paused, Closed | `draft`, `open`, `paused`, `close`; a draft can be deleted |
| Prorata temporis, prorata date | `prorata` `daily` or `none`, `prorata_date` (first day of depreciation) |
| Not depreciable value, already depreciated amount | `salvage_value`, `already_depreciated` (assets taken over from an older bookkeeping) |
| Depreciation board, Compute depreciation | `asset_depreciation_lines`; posted lines stay, the others are computed again after each change |
| Confirm | computes and stores the board; nothing is posted until a line is due |
| Posting of due depreciation (scheduled) | a job every hour posts the lines due when "automatic posting" is on; the button "Boeken tot" does the same up to a date |
| Pause, Resume | depreciation posted up to the day; on resume the end date moves by the days of the pause |
| Modify (re-evaluate) | a lower value is posted as depreciation on the day; a higher value raises the gross value against a counter account; then a new board on the residual value and the new duration |
| Sell or Dispose | depreciation up to the day, then one entry: accumulated depreciation and the sale against the gross value; the rest is a gain (7630) or loss (6630) |
| Asset from a vendor bill line | from the lines of final purchase invoices on a model's asset account: value = net plus non-deductible VAT |
| Depreciation schedule report | the asset register: gross value at the start, additions, disposals, at the end; depreciation at the start, of the period, taken out, at the end; book value |

### The board

The board follows Odoo's "constant periods": a whole period (a month or a
fiscal year) weighs 1; the first and last periods weigh their days over the
days of the whole period. So 1 000 a year stays 1 000 in every whole year,
also in a leap year, and only the first and last years are cut per day.
Years are the company's fiscal years (a year that ends in June works). The
last line takes the rest, so the board always adds up to the depreciable
value.

Degressive (OCA): the rate on the residual value; `degressive_then_linear`
switches to linear as soon as the linear amount (the base over the number
of years) is higher.

## Belgian rules (country pack)

| Rule | Pack | Effect |
|---|---|---|
| Assets acquired from 1 January 2020: prorata temporis in the first year, no degressive depreciation, for every company | `asset_rules`, key `company`, from 2020-01-01 | Confirm refuses degressive and `prorata = none` for a company (owner profile) |
| Before 2020: degressive allowed, at most twice the linear rate and at most 40 % | from 2010-01-01 to 2019-12-31 | Confirm refuses a factor above 0.40 |
| Gain and loss on realisation: 7630 and 6630 | `accounts` | default of the settings |
| Suggested models with MAR accounts and durations | `models` | the models page lists them as "Voorstellen van het landenpakket"; a click makes a model, nothing is created by itself |

A sole trader (natural person) gets no rule check: the rules above are for
companies (`owner_profile_type`).

## Entries

| Event | Entry |
|---|---|
| Purchase | the purchase invoice, as today (Dr asset account, e.g. 2400) |
| Depreciation line | Dr expense (6302), Cr accumulated depreciation (2409) |
| Modify, increase | Dr asset, Cr the counter account given |
| Sell or Dispose | Dr accumulated depreciation, Dr the sale account (credited by the sales invoice), Cr asset; the difference on 7630 or 6630 |

An entry whose date is in a closed VAT period or without open fiscal year
is not moved: the line waits and the asset is listed as blocked, until the
period is open (an asset entry belongs to its period). Module entries cannot
be reversed in the journal (`REVERSE_MODULE_ENTRY`): a posted depreciation
is corrected with Modify.

## Deviations from Odoo

| Odoo | Obvia | Why |
|---|---|---|
| Asset entries in a locked period: posted on the first open day | the line waits | depreciation belongs to its period; the accountant opens it or posts later |
| Durations of any number of months | 1 or 12 months per period | enough for Belgian practice |
| Deferred revenue and deferred expense (same module) | not built | not asked |
| Grouping assets, parent assets | not built | the register lists every asset |
| Reversal of a posted depreciation entry | refused in the journal; use Modify | keeps the board and the books equal |
| Edit a running asset's values | only through Modify | Odoo also locks them once running |

## Tests

| What | Where |
|---|---|
| Ported OCA cases `test_01_nonprorata_basic`, `test_05_degressive_linear`; constant periods (monthly, middle of the year), degressive with the rest in the last year, a partial line per day, fiscal years ending in June | `backend/src/tenant/assets/board.rs` |
| On a database: purchase in the middle of the year, the job, a sale with a gain; a closed VAT period that waits, a modification | `backend/src/tenant/assets/db_tests.rs` |
| Rights | `access/roles.rs` (`valuation_and_asset_rights`), `enforce_tests`, `testing/permissions.txt` |

## Open questions for the accountant

1. Gain and loss accounts 7630 and 6630, and the account codes and
   durations of the suggested models (software 3 years, buildings 33,
   machines 5, furniture 10, computers 3, vehicles 5).
2. Prorata per day with constant periods: is it the computation the
   accountant uses (the law speaks of the part of the taxable period)?
3. The threshold below which a purchase line becomes no asset (0 = off):
   what value, and do small items go straight to expense?
4. Ancillary costs: deducted at once or depreciated with the asset (choice
   of the company since 2020); Obvia depreciates what is on the asset line.
5. The WIB article numbers in the pack (art. 64bis, art. 196 § 2) are from
   secondary sources (Baker Tilly, jubel.be): to verify against the
   coordinated text.
6. Vehicles: the non-deductible part of car costs (`verworpen uitgaven`)
   is not split in the depreciation entry.
