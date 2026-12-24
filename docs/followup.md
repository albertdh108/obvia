# Payment follow-up and partner reports

Functions 3.4 of the functional decomposition: the follow-up (dunning) of
overdue customer invoices, the aged receivable and payable, the partner
ledger. Built on 24 December 2026 (branch `followup`).

The flow and the names follow Odoo 18 (Accounting: Customers > Follow-up
Reports, Configuration > Follow-up Levels; Reporting > Aged Receivable,
Aged Payable, Partner Ledger), from its documentation only. The rule of the
levels comes from OCA `credit-control` 18.0, module `account_credit_control`
(AGPL-3.0): its test cases are ported to Rust tests
(`THIRD_PARTY_NOTICES.md`). No code of Odoo or OCA is copied.

## Screens

| Screen | Where | Path |
|---|---|---|
| Aanmaningen (follow-up list) | Verkoop | `/fizetesi-felszolitas/lista` |
| Follow-up of a customer | from the list | `/fizetesi-felszolitas/reszletek/:id` |
| Levels and settings | from the list | `/fizetesi-felszolitas/szintek` |
| Ouderdomsbalans klanten | Rapporten, link in Verkoop | `/vevo-korosites` |
| Ouderdomsbalans leveranciers | Rapporten, link in Aankoop | `/szallito-korosites` |
| Partnerrekening | Rapporten | `/partnerkarton` |
| "Aanmaningen te versturen: n" | Te doen (dashboard), with followup.view | |

## Follow-up

| Odoo | Obvia |
|---|---|
| Follow-up levels: days after the due date, e-mail, letter, automatic, text | `followup_levels`, per company; defaults 15, 30, 45 days with texts in nl, fr, en, hu; the third adds interest and indemnity |
| Follow-up status: In need of action, With overdue invoices, No action needed | `action`, `overdue`, `none`; `excluded` apart |
| Next reminder | the due date plus the days of the next level, and after a sent level the gap between the two levels; "Do it later" sets a later date |
| Send by email, Print | one action records the letter (`followup_communications`, `followup_lines`) and sends it, or gives the PDF; a failing e-mail keeps nothing |
| Exclude a customer, block a disputed invoice | `followup_partners.excluded`, `followup_blocked` |
| History | communications and events, append-only, with the user (or "automatic") |
| Automatic follow-up | a job every hour; off by default; only levels marked automatic and with e-mail; a customer without e-mail address is skipped and noted once a day |

Per invoice the levels follow each other (OCA): an invoice gets level n+1
only after level n, never twice the same level (unique index on invoice
and level, checked again under an advisory lock). The letter lists every
overdue item of the customer and has the highest level due; a manual send
when nothing new is due repeats the last level without advancing. Items
below the tolerance (0.10) and blocked items are left out.

The letter is in the customer's language (else the company's), with per
item the number, dates, days late, open amount and structured
communication, the IBAN, and the interest and indemnity only when the
level asks for them and the pack has rules.

## Interest and indemnity (Belgium)

| Rule | Source | In Obvia |
|---|---|---|
| Interest between enterprises: ECB rate + 8 points, per half year, from the day after the due date | law of 2 August 2002, art. 5; FPS Finance notices | `countries/be/late_payment.json`, simple interest per rate period (`interest.rs`) |
| Fixed indemnity 40 euro per unpaid invoice | same law, art. 6 | added per invoice with interest |
| Consumer: first reminder free, waiting period 14 days (+3 working days for a letter), damage caps 20 / 30 + 10 % above 150 / 65 + 5 % above 500, at most 2 000 euro | WER book XIX, art. XIX.2-XIX.4 (law of 4 May 2023, from 1 September 2023) | only with the setting "damages clause in our consumer contracts"; nothing before the waiting period ends; the letter states the amounts |

A consumer is a natural person without VAT number. Interest is shown,
never booked by itself: "Create interest invoice" makes a draft sales
invoice (needs sales_invoices.create too). Hungary has no rules yet.

## Aged balances and partner ledger

The buckets are Odoo's: Not due, 1-30, 31-60, 61-90, 91-120, Older, by days
past the due date on the report date. The open items are the invoices with
their credit notes, the purchase invoices (net with reverse charge) and the
opening items, less the bank allocations effective on that date, plus bank
lines booked straight to the accounts. What the ledger holds beyond that
(manual entries) is an item "other entries" per partner, so the total
always equals the receivable (payable) accounts in the trial balance; the
screen warns if not. The partner ledger gives per partner the balance
before the period, the lines with a running balance and the closing
balance. Both export to CSV (`;`, decimal comma) and PDF. Receivable and
payable accounts: the pack's prefixes (BE 400, 401 and 440, 441) and the
accounts of the invoicing settings.

## Rights

Module `followup` (view, update, export, administer); decision 28 in
[access-control.md](access-control.md), proposed and waiting for the owner.
The reports are under `accounting_reports`.

## Tests

| What | Where |
|---|---|
| Levels, next date, tolerance, statuses (OCA ports) | `tenant/followup/levels.rs` |
| Interest over rate periods, missing rate, consumer caps and waiting period | `tenant/followup/interest.rs` |
| Letter, mail, PDF in four languages | `tenant/followup/report.rs` |
| Buckets, reconciliation with the ledger, CSV, PDF | `tenant/partner_reports/aging.rs`, `export.rs` |
| Overdue -> level 1 -> partial payment -> level 2 -> paid; credit note; excluded customer; automatic job idempotent; aged = trial balance on several dates; partner ledger; blocked item and tolerance | `tenant/followup/db_tests.rs` |
| Rights of every route and role | `access/` (permissions.txt, enforce tests) |

## Open points

In [open-points.md](open-points.md), 24 Dec 2026.
