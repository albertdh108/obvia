# 0009. No pack, no country; `legacy` for existing companies

| | |
|---|---|
| Status | accepted |
| Date | 11 Dec 2026 |
| Decided by | owner |

## Context

A neutral pack would let a company in any country invoice before its rules
exist, with wrong VAT and missing declarations as a likely result. Existing
companies already work with the rules the code applies today.

## Decision

- A country without a complete pack (`complete: true` in its `pack.json`)
  cannot be chosen for a company. The screen asks for the data or points to
  `countries/README.md`.
- An existing company whose stored country has no pack keeps today's
  behaviour through a `legacy` pack, never offered in the country list and
  removed once no such company exists.
- Belgian reports are hidden in the menu for companies outside Belgium
  (decision 4); the default country of new records is the company's
  (decision 5).

## Consequences

- After phase A only BE and HU can be chosen; NL, DE and FR hold
  documentation and basic data only.
- Contributions of country data have a clear path (`countries/README.md`).

## Sources

`docs/country-pack.md` (decisions 1, 4, 5 of 11 Dec 2026).
