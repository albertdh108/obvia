# Supplier payments and SEPA credit transfer

Paying purchase invoices (bills): payments, batch payments with a SEPA
credit transfer file (pain.001), approval by a second user, and
reconciliation with the bank statement. Functions 4.4.1 and 4.4.2 of the
functional decomposition. Built 23 Dec 2026, branch `sepa`.

The flow and the screen names follow Odoo 18 (Accounting, "Pay" and
"Batch payments"), as the owner asked. The logic and the test cases were
taken from the OCA modules `account_payment_order` and
`account_banking_sepa_credit_transfer` (github.com/OCA/bank-payment, 18.0,
AGPL-3.0) as a functional source: read, then rebuilt in Rust; no code was
copied or translated automatically (`THIRD_PARTY_NOTICES.md`).

## Flow

| Step | Odoo | Obvia (nl screen) | What happens |
|---|---|---|---|
| 1 | Bills list or bill, "Pay" (one or several bills, "Group Payments") | Aankoopfacturen: tick bills, **Betalen** (as Odoo); also Aankoop > Betalingen > Te betalen, or the bill itself | one payment per bill, or with "Betalingen groeperen" one per vendor (credit notes of that vendor deducted); journal, payment date, method (preselected from the vendor), amount = what is left (a partial amount only for one bill), communication |
| 2 | Payment "In process", bill "In payment" | Betaling **In betaling** | the amount is reserved: the bill shows "In betaling" and cannot be paid twice; nothing is booked yet |
| 3 | Batch payment (outbound, bank journal, SEPA Credit Transfer) | Betalingen: tick SEPA payments, **Batchbetaling aanmaken** | reference `BATCH/OUT/{year}/{n:04}`; payments of the same bank journal; add or remove payments while open |
| 4 | (not in Odoo) | **Ter goedkeuring voorleggen**, **Goedkeuren** | the approval step below |
| 5 | "Validate" | **Valideren** | the pain.001 file is made and stored; the batch, its payments and their bills cannot change any more (database triggers): only a payment's status and the "not executed" mark below. An execution date in the past becomes today at validation; a weekend or TARGET2 holiday is rolled to the next business day by the bank, not by Obvia |
| 6 | Download the file, upload it in the bank | **SEPA-bestand downloaden** | the same stored file every time; each download is logged |
| 7 | Bank reconciliation: the line against the batch or a payment | Batchbetaling: **Afstemmen**, or the bank statement (suggestion) | one bank line for the whole batch (bulk booking) or one per payment, always in the bank journal of the payments; a payment the bank did not execute is left out (below) |
| 8 | Payment "Paid", bill "Paid" | **Betaald** | only when the bank line is matched; the bank statement books the payment |

Statuses: payment `in_process`, `paid`, `cancelled`; batch `draft`,
`to_approve`, `approved`, `validated`, `reconciled`, `cancelled`.

### A payment the bank did not execute

Left out when the batch's bank line is reconciled, a payment stays in its
batch, in process, marked **Niet uitgevoerd** (`not_executed`, with the
bank line of that match). Its bills stay reserved, so they cannot be paid
twice, and it cannot join another batch. Then either:

- the bank executes it later: its own bank line is matched with it (also
  when the batch is already reconciled), or
- it is cancelled explicitly; paying the bills again makes a new payment
  with a new reference, so a new end-to-end identification.

Undoing the batch's match brings the payments it left out back as
ordinary members. A batch is reconciled when every payment in it is paid or
not executed. Undoing one allocation of a payment on a posted statement is
refused: its allocations go back together or not at all.

### Outstanding account

Odoo can book a payment on an "outstanding payments" account when it is
validated. Obvia books nothing until the bank statement: as Odoo without an
outstanding account on the journal. The bank statement line books bank
against the supplier when it is matched with the payment, as a manual match
does today (`docs/banking.md`). Until then the payment is only a reservation
of the open amount.

### Approval of batch payments (Obvia's addition)

Odoo has no approval of a batch. Obvia keeps one, as the segregation of
duties in `docs/access-control.md` asks:

- Company setting "Batchbetalingen moeten goedgekeurd worden door een
  andere gebruiker", on by default (company.administer).
- When on: a draft batch is submitted (payments.update) and approved
  (payments.approve) by a user without a part in it: not who created or
  submitted it, registered or changed one of its payments, changed the
  batch, or trusted or changed the IBAN of one of its vendors
  (`batch_payments_conflict`). Only an approved batch can be validated. The
  server refuses such a user (403) and writes the refusal to
  `payment_events` and `access_audit` (`sod_refused`); trigger
  `batch_payments_guard` refuses it as well.
- Any change to an approved batch (payments added or removed, date)
  clears the approval.
- When off: a draft batch is validated directly.

### Trusted vendor bank accounts

As Odoo's "Trusted" bank accounts:

- A vendor's IBAN is **Vertrouwd** only after a user with contacts.approve
  marks it (vendor screen); logged in `payment_events`. The screen sends the
  IBAN it shows; the server compares it (compact) with the vendor's IBAN
  under a row lock and stores the trusted IBAN (`trusted_iban`), so an IBAN
  changed in between is never trusted unseen.
- Who changed the IBAN last (`iban_changed_by_id`, set by the contact
  screens) cannot trust it: refused by the server (403, audited) and the
  trigger.
- A SEPA payment needs a valid, trusted IBAN; validation checks again that
  the IBAN of each payment is still the vendor's trusted IBAN.
- A changed IBAN is untrusted again (trigger `customers_iban_trust`,
  compared without spaces and case); logged.

## SEPA credit transfer file

| | |
|---|---|
| Message | ISO 20022 `pain.001.001.09` |
| Rulebook | EPC SEPA Credit Transfer, Customer-to-PSP Implementation Guidelines, EPC132-08 2025 version 1.0 (in force 5 Oct 2025) |
| Checked against | the ISO schema `pain.001.001.09.xsd` (iso20022.org), downloaded by CI with a SHA-256 check (`backend/testing/xsd/README.md`) |
| Character set | the EPC Latin set (a-z A-Z 0-9 / - ? : ( ) . , ' + space); other letters transliterated (é > e) |
| Identifiers | max 35, not starting or ending with "/", no "//" |
| Structure | one `PmtInf` per batch (`PmtInfId` = batch reference, `BtchBookg` true, `SvcLvl` SEPA, `ChrgBr` SLEV); per payment `InstrId` = `EndToEndId` = payment reference (`PAY/{year}/{n:05}`) |
| Debtor agent | BIC of the company's bank account when known, else `Othr/Id` NOTPROVIDED |
| Creditor agent | only when the vendor has a BIC (not required within SEPA) |
| Address | structured `PstlAdr` (town and country at least): unstructured address lines are no longer allowed from 22 Nov 2026. Required for an account outside the EEA (CH, GB, MC, ...); a creditor name or town without Latin letters is refused before validation |
| Remittance | structured when the communication is a creditor reference of the company's country pack, else unstructured (max 140) |

Remittance by country pack (`CountryPack::creditor_reference`):

| Pack | Communication | `RmtInf` |
|---|---|---|
| all | ISO 11649 reference (RF..) | `Strd/CdtrRefInf/Tp/CdOrPrtry/Cd` SCOR, `Issr` ISO |
| BE | Belgian structured communication (+++123/4567/89012+++) | `Cd` SCOR, `Issr` BBA, `Ref` the 12 digits |
| other | anything else | `Ustrd` |

The BBA convention is the Febelfin practice; the Febelfin guide could not be
downloaded to check it (open point).

The communication of a payment, as in OCA: the structured communication the
supplier asks on the bill (`purchase_invoices.payment_reference`: the
Peppol PaymentID of a received invoice, or typed in on the bill) when the
country pack knows it as a creditor reference (BBA, RF); else the
supplier's invoice number as free text. Credit notes deducted are added
after a space; a grouped payment joins its bills with " - ", cut at 140.

## Matching with the bank statement

The CODA reader now also keeps the end-to-end identification of a line
(record 2.2, positions 64-98), so the bank's own copy of the payment
reference is found.

| Suggestion | When | Automatic |
|---|---|---|
| `batch_reference` | a validated batch of the line's bank journal with the line's amount (its payments still to execute, summed per batch) whose reference is in the line whole (see below) | yes, if it is the only payment suggestion and every structured-reference or IBAN suggestion of the line is one of the batch's bills |
| `batch_amount` | a validated batch with the line's amount | no |
| `payment_reference` | a payment with the line's amount whose reference is in the end-to-end id or the communication whole (see below) | as `batch_reference` |
| `payment_iban` | a payment with the line's amount to the line's IBAN | no |

A reference is found whole (issue #9): in the end-to-end id or the
communication, with no letter or digit right before or after it (case
ignored). PAY/2026/10000 is not found in PAY/2026/100000, but is in
`/EREF/PAY/2026/10000/`, `PAY/2026/10000/F1341` or `REF-PAY/2026/10000-2`,
and a batch is found by its message id `BATCH/OUT/2026/0001-20261225120000`.
A line without IBAN, or a payment without one, is never an IBAN match.

A match books the line against the bills of the payment (credit notes
first, with `supplier_payment_id` on the allocation) and sets the payment
to paid when its allocations reach its amount; a batch is reconciled when
all its payments are paid. Undoing the match (draft statement) puts them
back. The allocation guard allows the opposite sign only for a credit note
deducted in a payment.

## Model

Tenant migration `20261223150000_supplier_payments`:

| Table | What |
|---|---|
| `supplier_payments` | one payment: vendor, journal, method, date, amount, communication, a copy of the creditor's name, IBAN and BIC, status, batch |
| `supplier_payment_items` | the bills, credit notes (negative) and opening items it pays |
| `batch_payments` | the batch: reference, journal, execution date, status, who created, submitted, approved, validated; `message_id` and the XML once validated |
| `payment_events` | append-only history of payments, batches, trusted IBANs and the setting |
| `payment_settings` | one row: `batch_approval` |
| `customers` | `payment_method` (manual, sepa_ct), `iban_trusted_at`, `iban_trusted_by_id` |
| `bank_statement_lines` | `end_to_end_id` |
| `bank_allocations` | `supplier_payment_id` |

Code: `backend/crates/payments/src/` (`sepa.rs` and `pain001.rs` are pure
and tested without a database; `repository.rs`, `matching.rs`, handlers and
routes), screens in `frontend/src/components/modules/payments/`.

## Rights

Module `payments` (decision 27, approved by the owner on 24 Dec 2026): see `docs/access-control.md`.

## Tests

| Test | What |
|---|---|
| `payments::sepa` | Latin set, transliteration, identifiers, remittance (RF, BBA, unstructured), communication of bills, credit notes and groups (OCA cases) |
| `payments::pain001` | the file of the OCA `test_sct` sample (49, 52, 10.50; control sum 111.50), structured and unstructured remittance, no creditor agent without BIC; both checked against the ISO XSD when `OBVIA_PAIN001_XSD` is set (CI) |
| `payments::db_tests` (`db_tests.sh payments`) | pay, approve by another user, validate, reconcile; grouped payments with credit notes, the batch proposed with its total per batch, another bank journal refused, a payment not executed kept in its batch (no double payment), restored by undoing the match and matched later on its own; segregation of duties (IBAN changed by the directeur, payment registered by him, batch by the boekhouder: his approval refused, also of who trusted the IBAN; stale IBAN never trusted); the bill's structured communication as BBA; a not-executed payment cancelled and paid anew; a validated batch frozen in the database; creditor name and non-EEA address; allocation signs, a credit note deducted, no partial undo on a posted statement |
| `bank_statements::coda` | the end-to-end identification |
| frontend | `payments/lib/helpers.test.ts`, `service.test.ts`, `PayBillsButton.test.tsx` (Betalen from the bills list), the to-do line |
