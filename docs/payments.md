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
| 1 | Bill, "Pay" (one or several bills, "Group Payments") | Aankoop > Betalingen > Te betalen, or the bill: **Betalen** | one payment per bill, or with "Betalingen groeperen" one per vendor (credit notes of that vendor deducted); journal, payment date, method (preselected from the vendor), amount = what is left (a partial amount only for one bill), communication |
| 2 | Payment "In process", bill "In payment" | Betaling **In betaling** | the amount is reserved: the bill shows "In betaling" and cannot be paid twice; nothing is booked yet |
| 3 | Batch payment (outbound, bank journal, SEPA Credit Transfer) | Betalingen: tick SEPA payments, **Batchbetaling aanmaken** | reference `BATCH/OUT/{year}/{n:04}`; payments of the same bank journal; add or remove payments while open |
| 4 | (not in Odoo) | **Ter goedkeuring voorleggen**, **Goedkeuren** | the approval step below |
| 5 | "Validate" | **Valideren** | the pain.001 file is made and stored; the batch cannot change any more (database trigger) |
| 6 | Download the file, upload it in the bank | **SEPA-bestand downloaden** | the same stored file every time; each download is logged |
| 7 | Bank reconciliation: the line against the batch or a payment | Batchbetaling: **Afstemmen**, or the bank statement (suggestion) | one bank line for the whole batch (bulk booking) or one per payment; a payment the bank did not execute is left out and leaves the batch |
| 8 | Payment "Paid", bill "Paid" | **Betaald** | only when the bank line is matched; the bank statement books the payment |

Statuses: payment `in_process`, `paid`, `cancelled`; batch `draft`,
`to_approve`, `approved`, `validated`, `reconciled`, `cancelled`.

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
  (payments.approve) by a user who neither created nor submitted it. Only an
  approved batch can be validated. The handler refuses the same user (403)
  and writes the refusal to `payment_events` and `access_audit`
  (`sod_refused`); trigger `batch_payments_guard` refuses it as well.
- Any change to an approved batch (payments added or removed, date)
  clears the approval.
- When off: a draft batch is validated directly.

### Trusted vendor bank accounts

As Odoo's "Trusted" bank accounts:

- A vendor's IBAN is **Vertrouwd** only after a user with contacts.approve
  marks it (vendor screen); logged in `payment_events`.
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
| Address | structured `PstlAdr` (town and country at least): unstructured address lines are no longer allowed from 22 Nov 2026 |
| Remittance | structured when the communication is a creditor reference of the company's country pack, else unstructured (max 140) |

Remittance by country pack (`CountryPack::creditor_reference`):

| Pack | Communication | `RmtInf` |
|---|---|---|
| all | ISO 11649 reference (RF..) | `Strd/CdtrRefInf/Tp/CdOrPrtry/Cd` SCOR, `Issr` ISO |
| BE | Belgian structured communication (+++123/4567/89012+++) | `Cd` SCOR, `Issr` BBA, `Ref` the 12 digits |
| other | anything else | `Ustrd` |

The BBA convention is the Febelfin practice; the Febelfin guide could not be
downloaded to check it (open point).

The communication of a payment, as in OCA: the vendor's invoice number (or
the structured communication of the bill), the credit notes deducted added
after a space; a grouped payment joins its bills with " - ", cut at 140.

## Matching with the bank statement

The CODA reader now also keeps the end-to-end identification of a line
(record 2.2, positions 64-98), so the bank's own copy of the payment
reference is found.

| Suggestion | When | Automatic |
|---|---|---|
| `batch_reference` | a validated batch with the line's amount whose reference is in the line | yes, if it is the only payment suggestion and every structured-reference or IBAN suggestion of the line is one of the batch's bills |
| `batch_amount` | a validated batch with the line's amount | no |
| `payment_reference` | a payment with the line's amount whose reference is the end-to-end id or in the communication | as `batch_reference` |
| `payment_iban` | a payment with the line's amount to the line's IBAN | no |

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

Code: `backend/src/tenant/payments/` (`sepa.rs` and `pain001.rs` are pure
and tested without a database; `repository.rs`, `matching.rs`, handlers and
routes), screens in `frontend/src/components/modules/payments/`.

## Rights

Module `payments` (decision 27, proposed): see `docs/access-control.md`.

## Tests

| Test | What |
|---|---|
| `payments::sepa` | Latin set, transliteration, identifiers, remittance (RF, BBA, unstructured), communication of bills, credit notes and groups (OCA cases) |
| `payments::pain001` | the file of the OCA `test_sct` sample (49, 52, 10.50; control sum 111.50), structured and unstructured remittance, no creditor agent without BIC; both checked against the ISO XSD when `OBVIA_PAIN001_XSD` is set (CI) |
| `payments::db_tests` (`db_tests.sh payments`) | pay, approve by another user, validate, reconcile; grouped payments with credit notes and a batch reconciled with one payment left out (OCA numbers); allocation signs and a credit note deducted in a manual payment |
| `bank_statements::coda` | the end-to-end identification |
| frontend | `payments/lib/helpers.test.ts`, `service.test.ts`, the to-do line |
