# 0015. VAT periods locked after closing

| | |
|---|---|
| Status | accepted |
| Date | 10 Dec 2026 (exception added 11 Dec 2026) |
| Decided by | owner |

## Context

A filed VAT return must keep matching the books. Corrections of a filed
period go into a later return (grids 61/62). The right to deduct VAT on a
purchase arises on receipt of the invoice.

## Decision

- Closing a VAT period posts the settlement entry and locks the period:
  nothing can be posted, made final or imported with a date in it. The lock
  is enforced in the database.
- Exception: a purchase invoice or credit note received late, dated in a
  closed period, keeps its date but is booked on the first open day, so it
  counts in the next return. Sales documents dated in a closed period stay
  refused.

## Consequences

- Mistakes in a closed period are corrected through grids 61/62 of a later
  return, not by reopening.
- Country packs with other rules for corrections will need this behaviour to
  come from the pack.

## Sources

`docs/vat-return.md` (decision 3 of 10 Dec 2026, exception of
11 Dec 2026; KB nr. 3 art. 3).
