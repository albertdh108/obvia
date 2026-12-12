# 0006. Peppol through a provider's access point

| | |
|---|---|
| Status | accepted |
| Date | 4 Dec 2026 |
| Decided by | owner |

## Context

Sending and receiving Peppol documents needs an access point. Running one
requires OpenPeppol membership and certification.

## Decision

Obvia does not run its own access point. It talks to a provider through a
provider interface; the first implementation is Recommand (REST API, free
playground), with a local stand-in for development. Only the provider's
playground is used until the owner decides otherwise. Documents are Peppol
BIS Billing 3.0 (UBL 2.1).

## Consequences

- Other providers can be added behind the same interface.
- The provider credentials are one server-wide setting today, shared by all
  companies on a server (`docs/risks-and-roadmap.md`, backlog 16).
- Live sending depends on the provider's identity check of the company.

## Sources

`docs/peppol.md` (decisions of 4 Dec 2026).
