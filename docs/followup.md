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
| After the last level | the last level again, 14 days after the previous reminder (see below) |
| Send by email, Print | records the letter (`followup_communications`, `followup_lines`) and sends it (outbox, below), or gives the PDF |
| Exclude a customer, block a disputed invoice | `followup_partners.excluded`, `followup_blocked` |
| History | communications and events, append-only, with the user (or "automatic"); an e-mail shows `failed` or "outcome unknown" (`sending`) |
| Automatic follow-up | a job every hour; off by default; only levels marked automatic and with e-mail; a customer without e-mail address or with credits on his account is skipped and noted once a day |
| Credits (payments on account, credit notes, credit balances) | on the letter and deducted from the total due; flagged in the list |

Per invoice the levels follow each other (OCA): an invoice gets the level
after its last one only, never twice the same level (unique index on
invoice and level, checked again under an advisory lock). A level is kept
in the history by its id and its days, not by its place in the list:
adding, removing or reordering levels does not move what was sent (the
next level is the first with more days than the last one sent). The
letter lists every overdue item of the customer and has the highest level
due; a manual send when nothing new is due repeats the last level without
advancing. Items below the tolerance (0.10) and blocked items are left out.
Only items on the receivable accounts count (an opening item on another
account is no receivable, as in the aged balance), and deleted customers
are left out.

The letter is in the customer's language (else the company's), with per
item the number, dates, days late, open amount and structured
communication, the IBAN, and the interest and indemnity only when the
level asks for them and the pack has rules. As in Odoo, the customer's
credits that are not matched to an invoice (the negative items of the aged
receivable: a payment booked on the receivable account, a credit note
larger than its invoice, a credit opening item, a credit balance) are
listed and lower the total due.

### After the last level

Odoo's documentation does not say what happens after the last follow-up
action. Odoo 18 (module `account_followup`) keeps the last action and,
when there is no next one, sets the next reminder 14 days later, so the
last level is sent again. Obvia does the same without a setting
(`levels::REPEAT_DAYS`): 14 days after the previous reminder of the item
the last level is due again (status "In need of action", and the automatic
follow-up sends it when that level is automatic). A repeat does not
advance the level.

### Manual send

"Send by email" and "Print" by a user send the letter whatever the level
says: they ignore the level's `send_email` and `print_letter` flags, and
they also work for an excluded customer and before a postponed date
("Do it later"). Those flags and states only steer the automatic follow-up
and the status in the list, as in Odoo, where the user picks the channels
in the send dialog.

### Sending: an outbox

Recording and mailing are separate steps, so the advisory lock is never
held while the mail server is called (the preview takes no lock at all):

1. Under the lock the communication and its lines are recorded with
   status `sending` (a letter: `sent`) and committed; the e-mail with its
   PDF is made before the commit, so a letter that cannot be made keeps
   nothing.
2. The e-mail goes to the mail server, without lock.
3. The communication is marked `sent` or `failed`. A failed e-mail does
   not count: its lines are voided (`followup_lines.void`), the level is
   due again and can be sent again by hand; the automatic follow-up tries
   again the next day, not in the same day.
4. When the server stops between 1 and 3 the communication stays
   `sending`: its outcome is unknown. It counts as sent (the level does
   not come back), the automatic follow-up never sends to that customer
   by itself while it is so, and the customer page shows a warning, so
   someone checks whether it arrived and sends again by hand if needed.

Chosen over a rollback because the mail may have left even when the
answer is lost: a rollback would then send the same level twice. The
append-only triggers allow exactly these two updates (status from
`sending` to `sent` or `failed`; `void` from false to true), nothing else.

The automatic job checks everything again under the lock before it sends
(automatic on, customer not excluded nor postponed, the level automatic
with e-mail, no credits, an e-mail address); one customer's error does not
stop the run for the others; the skip note uses the date of the run.

## Interest and indemnity (Belgium)

| Rule | Source | In Obvia |
|---|---|---|
| Interest between enterprises: ECB rate + 8 points, per half year, from the day after the due date | law of 2 August 2002, art. 5; FPS Finance notices | `countries/be/late_payment.json`, simple interest per rate period (`interest.rs`) |
| Fixed indemnity 40 euro per unpaid invoice | same law, art. 6 | added per invoice with interest |
| Consumer: first reminder free, waiting period of 14 calendar days that starts on the working day after an e-mail, on the third working day after a letter; damage caps 20 / 30 + 10 % above 150 / 65 + 5 % above 500, at most 2 000 euro | WER book XIX, art. XIX.2-XIX.4 (law of 4 May 2023, from 1 September 2023) | only with the setting "damages clause in our consumer contracts"; nothing before the waiting period ends; the letter states the amounts |
| Working days: not Saturday, Sunday or a public holiday (1 January, Easter Monday, 1 May, Ascension, Whit Monday, 21 July, 15 August, 1 November, 11 November, 25 December) | law of 4 January 1974 on public holidays | `countries/be/holidays.rs`, Easter by the Gregorian computus |

Example: a letter on Friday 18 December 2026; the working days after it
are Monday 21, Tuesday 22 and Wednesday 23, so the period runs from 23
December to 5 January and charges may follow from 6 January 2027. A letter
on Thursday 24 December starts on Wednesday 30 December (Christmas and the
weekend are skipped).

A consumer is a natural person without VAT number. Interest is shown,
never booked by itself: "Create interest invoice" makes a draft sales
invoice (needs sales_invoices.create too). Hungary has no rules yet.

Per item the interest invoice records up to which day it charged the
interest and whether it charged the indemnity (`followup_interest_lines`,
under the follow-up lock). The next interest invoice starts the day after
and does not charge the 40 euro (or the consumer lump sum) again; the
customer page shows "invoiced up to" and "already invoiced". An interest
invoice is itself no item of the follow-up (no interest on interest).
Deleting the draft interest invoice removes the record, so the interest
can be invoiced again.

## Aged balances and partner ledger

The buckets are Odoo's: Not due, 1-30, 31-60, 61-90, 91-120, Older, by days
past the due date on the report date. The open items are the invoices with
their credit notes, the purchase invoices (net with reverse charge) and the
opening items, less the bank allocations effective on that date, plus bank
lines booked straight to the accounts. What the ledger holds beyond that
(manual entries) is an item "other entries" per partner, so the total
always equals the receivable (payable) accounts in the trial balance; the
screen warns if not. The sum of the "other" items is shown apart; an
"other" item without any manual entry of that partner behind it is marked
"difference without a manual entry" and the screen warns, because then the
documents and the ledger disagree for a reason to look into. The partner ledger gives per partner the balance
before the period, the lines with a running balance and the closing
balance. Both export to CSV (`;`, decimal comma) and PDF. In every CSV of
Obvia a field that a spreadsheet would read as a formula (starting with
`=`, `+`, `-`, `@`, a tab or a carriage return) gets a leading `'`; plain
numbers such as `-12,50` stay numbers (`common/csv.rs`). Receivable and
payable accounts: the pack's prefixes (BE 400, 401 and 440, 441) and the
accounts of the invoicing settings.

## Rights

Module `followup` (view, update, export, administer); decision 28 in
[access-control.md](access-control.md), approved by the owner on 24 Dec 2026.
The reports are under `accounting_reports`.

## Tests

| What | Where |
|---|---|
| Levels, next date, tolerance, statuses (OCA ports); the last level repeated after 14 days; a new first level after a level-1 send | `tenant/followup/levels.rs` |
| Interest over rate periods, missing rate, consumer caps; waiting period on working days (18 Dec 2026 -> 23 Dec; Christmas, Easter Monday, 11 November); nothing invoiced twice | `tenant/followup/interest.rs` |
| Belgian public holidays and Easter | `countries/be/holidays.rs` |
| Letter, mail, PDF in four languages; credits lower the total | `tenant/followup/report.rs` |
| CSV formula neutralizing | `common/csv.rs`, `tenant/partner_reports/export.rs`, `tenant/followup/handler.rs` |
| Buckets, reconciliation with the ledger, "other" sum and unexplained items, CSV, PDF | `tenant/partner_reports/aging.rs`, `export.rs` |
| Overdue -> level 1 -> partial payment -> level 2 -> paid; credit note; excluded customer; automatic job idempotent; aged = trial balance on several dates, "other" only for the manual entry; partner ledger; blocked item and tolerance | `tenant/followup/db_tests.rs` |
| Interest invoices I1 then I2 (only the new period, no 40 euro, nothing on I1); failed e-mail voided and sent again; `sending` never sent again by itself; failure in the job marked failed; credits on the letter and skipping the job; postponed checked under the lock; new first level; opening item on 499 and deleted customer left out | `tenant/followup/db_tests.rs` |
| Rights of every route and role | `access/` (permissions.txt, enforce tests) |

## Open points

In [open-points.md](open-points.md), 24 Dec 2026.
