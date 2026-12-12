# 0013. Odoo Community and OCA as functional reference only

| | |
|---|---|
| Status | accepted |
| Date | 10 Dec 2026 |
| Decided by | owner |

## Context

Odoo Community (LGPL-3) and the OCA modules cover much of what the fork
builds (Belgian VAT grids, year-end closing, German charts of accounts).
Odoo Enterprise is proprietary. Obvia is AGPL-3.0, and copied files would
bring their own licence obligations and their own design.

## Decision

- Odoo Community and OCA may be read as a functional reference: to check a
  rule, a grid or a workflow ("if something falls short it can be improved
  later").
- No file is copied from them. Data such as the German SKR03/SKR04 is written
  from public sources with the source noted (decision 9 of
  `country-pack.md`).
- Odoo Enterprise is never used, not even as a reference.

## Consequences

- Where Odoo was consulted, the docs say so (e.g. `docs/vat-return.md`,
  `docs/year-end.md`), and the code remains own work.
- Reused code from any project needs an entry in `THIRD_PARTY_NOTICES.md`.

## Sources

`docs/year-end.md` (decision 5 of 10 Dec 2026); `docs/country-pack.md`
(decision 9 of 11 Dec 2026); `docs/vat-return.md`, Official sources.
