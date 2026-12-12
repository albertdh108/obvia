# 0010. Each country follows its own rules

| | |
|---|---|
| Status | accepted |
| Date | 11 Dec 2026 |
| Decided by | owner |

## Context

The golden files of step A0 showed that every final invoice gets a Belgian
structured reference (OGM), also in a Hungarian company. Phase A is meant
to change nothing the user sees, but keeping this would carry a Belgian rule
into the Hungarian pack.

## Decision

Each pack applies only its own country's rules. In step A6 Hungarian
invoices stop getting a Belgian structured reference; the payment reference
comes from the pack. The HU golden file is regenerated on purpose, in a
commit that says why. The RF reference is not offered for Belgian invoices
in phase A (decision 2).

## Consequences

- A6 is the one step of phase A that changes output, for HU only.
- The same check applies to every rule moved into a pack: a rule found to
  apply outside its country is a defect to correct, not behaviour to keep.

## Sources

`docs/country-pack.md` (decisions 2 and 12 of 11 Dec 2026);
`backend/testing/golden/README.md`.
