# 0019. Documents and bank reconciliation meet in a settlement interface

| | |
|---|---|
| Status | accepted |
| Date | 25 Dec 2026 |
| Decided by | owner, 26 Dec 2026 (issue #10 part 3) |

## Context

The core has cycles between its older document modules (ADR 0017,
`architecture.md`, "Dependencies between modules"). A crate cannot be part
of a cycle, so a module in one cannot be split off or tested alone. Issue
#10 part 3 asks to remove one reciprocal dependency at a time, through a
narrow interface or a hook, starting with bank reconciliation against sales
and purchase invoices.

Traced at commit `f2c12987`:

| What | Where | Owner |
|---|---|---|
| The amount to settle: the receivable or payable line of the posting, with the contact | the entry of the final document (`invoices`, `purchase_invoices`); the bank reads it in SQL (`document_account`) | the document |
| The outstanding balance: the amount, minus the final credit notes of the group, plus or minus the allocations | the views `invoice_open_amounts` and `purchase_invoice_open_amounts` (migrations `20261205090000`, `20261206090000`) | the database; read by the documents (open amount, payment status) and by the bank (open documents, refusal above the balance) |
| The settlement: a bank allocation, posted with the statement or, on a posted statement, in its own entry from the suspense account | `bank_statements::repository` (`allocate`, `post`, `auto_match`); payments and batches through `modules::hooks::BankMatching` (`obvia-payments`) | the bank |
| The reversal of a settlement on a posted statement | `bank_statements::repository::unallocate`: a reversal entry (`reversal_of_id`), then the allocation is removed; an allocation made at posting is part of the statement's entry and stays | the bank |
| The payments shown on a document | `bank_statements::repository::payments_on` and `bank_statements::model::PaymentView`, called by `invoices` and `purchase_invoices` | the bank, read by the documents |

So `invoices` and `purchase_invoices` imported `bank_statements` for their
list of payments, and `bank_statements` imported `purchase_invoices` for
three upload helpers (the message of a broken upload, of an empty file,
and the cleaning of a file name). `bank_statements` and
`purchase_invoices` used each other; `bank_statements` was inside the
largest cycle of the core (with `invoices`, `purchase_invoices`, `peppol`,
`journal_entries` and `vat_return`).

Options seen:

1. A hook (`modules::hooks`) for the payments of a document. Hooks are for
   a module crate the core does not depend on; here both sides are in the
   core and always built, so a hook would only add a registration step.
2. A narrow interface in the core that both sides use, taking the caller's
   connection, and the upload helpers in `common`.

## Decision

Option 2.

- `tenant::settlement` holds what the documents need from the settlement:
  `Settled` (sales or purchase), `PaymentView` and `payments_on`. It
  imports no tenant module. The documents read their payments there.
- The upload helpers move to `common::upload` (`UPLOAD_INVALID`,
  `FILE_EMPTY`, `clean_file_name`), unchanged.
- The direction is: the bank imports no document module directly and
  depends on them only through the database (their tables, the posting lines and the open-amount views);
  a document module never imports `bank_statements`. A new kind of
  document the bank settles gets its column in `bank_allocations` and its
  variant of `Settled`, not an import of the bank.
- Posting and settlement stay in one transaction: every function of the
  interface takes the caller's connection; `post`, `allocate` and
  `unallocate` keep their single transaction, so a failure rolls back the
  entry, its number and the allocation together.

## Consequences

- `bank_statements` is no longer in a cycle: it imports no document
  module directly, only the core's document kernel (`sales`,
  `invoicing_settings`, `journal_entries`, `journals`, `vat_return`), and
  nothing of these uses it. A transitive path to the documents remains:
  `bank_statements` -> `vat_return` -> `purchase_invoices` -> `invoices`
  (the VAT grids read the documents); breaking the pair
  `purchase_invoices`/`vat_return` is the next step. `invoices` and
  `purchase_invoices` no longer use the bank. The pair
  `bank_statements`/`purchase_invoices` is gone; the remaining reciprocal
  pairs are listed in `architecture.md`.
- No route, response or OpenAPI schema changes (`PaymentView` keeps its
  name and fields), no migration.
- Database tests (`tenant::settlement::db_tests`): a partial settlement of
  a sales and a purchase invoice, the reversal of a settlement, and a
  failure in posting, settlement and reversal that leaves no entry, number
  or allocation behind.
- `bank_statements` could now become a crate of its own, but that would
  not remove a dependency, enable a build profile (every accounting server
  needs the bank) or make it testable alone (its tests need the documents
  in the database); it stays in the core (issue #10: a new crate only for
  one of these reasons).
