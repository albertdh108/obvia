# 0004. Accounting rules enforced by the database

| | |
|---|---|
| Status | accepted |
| Date | 29 Nov 2026 |
| Decided by | owner (section 3, accounting core) |

## Context

Belgian law requires books without blanks or omissions, in continuous
series, whose entries stay unchanged once recorded (art. III.87-III.88 WER,
art. 4 KB 21 Oct 2018). Checks in the application alone can be bypassed by
another code path, a script or a direct SQL session.

## Decision

- Entries start as drafts; posting makes them final. Posted entries and
  their lines are never changed or deleted; a correction is a reversal plus a
  new entry. Database triggers enforce this, together with balance, at least
  two lines, open fiscal year and active accounts.
- Numbers are given at posting, per journal and fiscal year, from 1, without
  gaps, inside the posting transaction with the journal row locked. Drafts
  have no number.
- Final sales and purchase documents, bank statements and closed VAT periods
  follow the same pattern; document series are gap-free per calendar year.
- Each set of triggers has a SQL test script in `backend/testing/sql/`.

## Consequences

- The rules hold for every writer of the database, including future modules.
- Mistakes cannot be deleted; users correct with reversals and credit notes.
- The triggers are tested only by hand today; running them in CI is backlog
  item 1 in `docs/risks-and-roadmap.md`.

## Sources

`docs/accounting.md`, `docs/accounting-legal.md`;
`backend/migrations/tenant/20261201090000_accounting_core.up.sql`,
`20261202090000_accounting_safeguards.up.sql`.
