# 0008. Country packs as dated data in `countries/`

| | |
|---|---|
| Status | accepted |
| Date | 11 Dec 2026 |
| Decided by | owner |

## Context

Laws change on a date; documents must keep the rule of their own date. The
existing VAT grids and NBB models were already data plus an engine, inside
the modules.

## Decision

- The legal rules of each country live in a top-level `countries/` folder:
  `eu/` and one folder per country (ISO code), with code in
  `backend/src/countries/`.
- Every legal parameter is an entry with `key`, `valid_from`, optional
  `valid_to` and a required `source`. A law change adds an entry; nothing is
  edited or deleted. A test refuses overlaps and gaps.
- Files are JSON (decision 7), embedded at compile time; the screens get
  country data from the server only.
- The company's country, stored explicitly, chooses the pack, and is fixed
  once something is posted (decision 8).

## Consequences

- The Docker build context moves to the repository root (done in A1).
- Retention periods are recorded as data in phase A; enforcing them comes
  later (decision 11).
- Large versioned data from authorities (NBB taxonomy, Belcotax schemas)
  keeps its version name, with a dated index.

## Sources

`docs/country-pack.md` (decisions 7, 8, 11 of 11 Dec 2026);
`countries/README.md`.
