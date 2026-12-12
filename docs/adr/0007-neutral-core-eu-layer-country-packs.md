# 0007. Neutral core, EU layer, country packs

| | |
|---|---|
| Status | accepted |
| Date | 4 Dec 2026 |
| Decided by | owner |

## Context

Hungarian and Belgian rules are spread over the modules. A third country
would mean editing the same modules again, and forks per country would
follow.

## Decision

Three levels: a core that knows no country; an EU layer for what is the same
in all member states (VAT directive, EN 16931, SEPA, VIES, OSS, ...); one
country pack per country, data first and code only where a format demands
it. Belgium is the reference pack; the Netherlands is the second country.
Peppol (section 7) is built through the new interfaces. The work is done in
phases A to F.

## Consequences

- Phase A gathers the existing Belgian and Hungarian code into packs before
  new countries are added.
- Each rule added for Belgium is first checked against "would another
  country need the same in another form?".

## Sources

`docs/european-standard.md` (decisions of 4 Dec 2026).
