# Architecture decision records

Decisions that bind more than one module or country pack, or are hard to
undo, with their reasons. One file per decision, numbered in order, never
renumbered. A decision that changes is not edited: a new ADR supersedes it,
and the old one gets the status "Superseded by NNNN". The process is in
`GOVERNANCE.md`.

The ADRs 0002 to 0015 record decisions taken before this folder existed;
their dates are the dates in the design documents and commits they come from.

## Index

| Nr | Decision | Date | Status |
|---|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | 12 Dec 2026 | accepted |
| [0002](0002-long-lived-fork-with-regular-upstream-merges.md) | Long-lived fork with regular upstream merges | 4 Dec 2026 | accepted |
| [0003](0003-translation-keyed-by-hungarian-text.md) | Translation: Hungarian text as key, language per request | 29 Nov 2026 | accepted |
| [0004](0004-accounting-rules-enforced-by-the-database.md) | Accounting rules enforced by the database | 29 Nov 2026 | accepted |
| [0005](0005-money-as-decimal.md) | Money as decimal, never float | 29 Nov 2026 | accepted |
| [0006](0006-peppol-through-a-provider.md) | Peppol through a provider's access point | 4 Dec 2026 | accepted |
| [0007](0007-neutral-core-eu-layer-country-packs.md) | Neutral core, EU layer, country packs | 4 Dec 2026 | accepted |
| [0008](0008-country-packs-as-dated-data-in-countries.md) | Country packs as dated data in `countries/` | 11 Dec 2026 | accepted |
| [0009](0009-no-pack-no-country.md) | No pack, no country; `legacy` for existing companies | 11 Dec 2026 | accepted |
| [0010](0010-each-country-follows-its-own-rules.md) | Each country follows its own rules | 11 Dec 2026 | accepted |
| [0011](0011-golden-files-before-the-refactor.md) | Golden files before the country-pack refactor | 11 Dec 2026 | accepted |
| [0012](0012-owner-tests-at-the-end.md) | The owner tests once all code is finished | 4 Dec 2026 | accepted |
| [0013](0013-odoo-as-functional-reference-only.md) | Odoo Community and OCA as functional reference only | 10 Dec 2026 | accepted |
| [0014](0014-official-schemas-and-derived-data.md) | Official schemas out of git, derived data in with a source note | 11 Dec 2026 | accepted |
| [0015](0015-vat-period-lock.md) | VAT periods locked after closing | 10 Dec 2026 | accepted |
| [0016](0016-role-based-access-control.md) | Role-based access control, deny by default in the server | 17 Dec 2026 | accepted |
| [0017](0017-modular-build.md) | Modular build: Cargo workspace, apps per company, country pack SDK | 24 Dec 2026 | accepted |
| [0018](0018-public-api-v1.md) | Public API version 1: an explicit frozen subset of the routes | 25 Dec 2026 | proposed |
| [0019](0019-documents-and-bank-through-settlement.md) | Documents and bank reconciliation meet in a settlement interface | 25 Dec 2026 | accepted |
| [0020](0020-mcp-server.md) | An MCP server on the keys and routes of API version 1 | 26 Dec 2026 | accepted |

## Template

Copy this into `NNNN-short-title.md` with the next free number:

```markdown
# NNNN. Title in a few words

| | |
|---|---|
| Status | proposed / accepted / superseded by NNNN |
| Date | D Mon YYYY |
| Decided by | who |

## Context

What forces the decision: the problem, the constraints, the options seen.

## Decision

What was decided, in one or a few sentences.

## Consequences

What follows, good and bad: what becomes easier, what becomes harder, what
must now be done.

## Sources

Design documents, commits, laws or standards the decision rests on.
```
