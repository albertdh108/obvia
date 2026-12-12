# 0001. Record architecture decisions

| | |
|---|---|
| Status | accepted |
| Date | 12 Dec 2026 |
| Decided by | project maintainer |

## Context

Decisions so far were recorded in "Decisions" tables at the top of each
design document in `docs/`. That works for one section, but decisions that
bind several modules (money, numbering, country packs) are hard to find
again, and the governance (`GOVERNANCE.md`) needs a place where a decision
is proposed and accepted.

## Decision

Binding decisions are recorded as ADRs in `docs/adr/`, with the template in
`docs/adr/README.md`. Design documents keep their own decision tables for
decisions within one section, and refer to the ADR when one exists.

## Consequences

- Existing decisions that bind more than one section are copied into ADRs
  0002 to 0015, with the dates of their sources.
- An ADR is not edited after acceptance; a change is a new ADR.

## Sources

`GOVERNANCE.md`; the decision tables in `docs/*.md`.
