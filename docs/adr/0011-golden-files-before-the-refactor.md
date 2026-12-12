# 0011. Golden files before the country-pack refactor

| | |
|---|---|
| Status | accepted |
| Date | 11 Dec 2026 |
| Decided by | owner |

## Context

Phase A moves Belgian and Hungarian code and data into packs. The outputs
(PDFs, Intervat XML, listings, Belcotax JSONL, NBB XBRL, Peppol UBL,
addresses) are legal documents; a refactor must not change them by
accident.

## Decision

Step A0 comes first: fixed copies of today's output for a fixed test company
in BE and HU, under `backend/testing/golden/`, compared byte for byte by
`backend/src/tenant/golden_tests.rs`. During phase A every golden file stays
the same; it is rewritten only on purpose (`OBVIA_UPDATE_GOLDEN=1`), with the
reason in the commit message.

## Consequences

- Every step A1-A8 must pass the golden test unchanged, except A6 for HU
  (ADR 0010).
- The golden files also serve upstream merges: a changed file after a merge
  is a finding.

## Sources

`docs/country-pack.md` (decision 6 and step A0, 11 Dec 2026);
`backend/testing/golden/README.md`.
