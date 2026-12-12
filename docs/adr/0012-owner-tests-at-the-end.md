# 0012. The owner tests once all code is finished

| | |
|---|---|
| Status | accepted |
| Date | 4 Dec 2026 |
| Decided by | owner |

## Context

The sections build on each other, and testing each one by hand as it is
built would take the owner's time on screens that still change.

## Decision

The owner tests once all code is finished, following `docs/testplan.md`.
Until then each section is checked by the builder with automated tests, a
review and a browser test.

## Consequences

- "Implemented" in the docs means tested by the builder, not accepted by the
  owner (`docs/architecture.md`, Features).
- Findings of the owner's test may reach code written weeks earlier; the
  golden files and tests limit the risk of fixes breaking other sections.
- Outputs that need real accounts (Peppol, Intervat, Belcotax, NBB, SMTP,
  bank files) are listed in `docs/status.md` as "not yet tested for real".

## Sources

`docs/status.md`, `docs/testplan.md` (agreed 4 Dec 2026).
