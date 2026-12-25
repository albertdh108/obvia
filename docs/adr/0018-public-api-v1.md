# 0018. Public API version 1: an explicit frozen subset of the routes

| | |
|---|---|
| Status | proposed, waiting for the owner |
| Date | 25 Dec 2026 |
| Decided by | (owner, point 9 of the plan) |

## Context

Other programs (a webshop, a planning tool, a bank or accountant's
program) call Obvia with an API key (decision 32, `access-control.md`).
They need routes that do not change under them. The screens call about
400 routes under `/api/...`; these change with every screen and must keep
working as they are.

Two options were seen:

1. **Alias every route** under `/api/v1/...`. Cheap, but every change made
   for a screen (a renamed field, a removed route) becomes a breaking
   change for every integration, or the screens are frozen too.
2. **Freeze an explicit subset**: a list of operations that make up
   version 1, served by the same handlers, with their own OpenAPI document
   and a check against breaking changes. The rest stays internal.

Odoo (ADR 0013) has no versioned REST API in Community: integrations use
XML-RPC/JSON-RPC on the models, which changes with every major release.
The OCA `base_rest` and `endpoint` modules let a developer declare
explicit services; that is the model followed here.

## Decision

Option 2. Version 1 is the list `PUBLIC_V1` in
`backend/src/integrations/v1.rs` (40 operations: contacts, products,
taxes, warehouses, stock, quotes, sales orders, delivery notes, invoices
and credit notes, purchase orders, receipts and purchase invoices,
payments). Under `/api/v1` these run through the same handlers,
permissions, module gates, key layer and idempotency layer as under
`/api`; any other route answers 404 (`not_in_v1`). The document of
version 1 is served at `/api/v1/openapi.json`.

Allowed in version 1 (additive): a new operation, a new optional request
field or parameter, a new response field, a new response enum value
(clients must ignore unknown values and fields), a wider request type.

Breaking (needs version 2): removing an operation, a parameter or a
response field; making a request field or parameter required; narrowing
a request type or removing a request enum value; widening a response
type.

Deprecation policy: a breaking change ships as `/api/v2` next to v1. An
operation of v1 that is to go away is marked `deprecated` in the document
and answers with a `Deprecation` and `Sunset` header for at least 12
months, and at least one release, before it is removed; the release notes
name it.

## Consequences

- The screens keep `/api/...` and change freely; only the 40 operations
  are frozen.
- `backend/testing/openapi-v1.json` is the committed snapshot. A test
  compares the generated document with it (rewrite with
  `OBVIA_UPDATE_OPENAPI_V1=1`), and `breaking_changes` compares it with
  the snapshot of the baseline commit in CI (`OBVIA_V1_BASE`: the base
  of a pull request, the commit before a push to main;
  `backend/testing/builds/v1_baseline.sh`), so rewriting the snapshot
  does not hide a breaking change.
- A handler of version 1 that changes its body for a screen fails the
  check; then the screen needs a new route or the change must be
  additive.
- Adding an operation is a one-line change plus a new snapshot.

## Sources

- `docs/integrations.md`, "Versioning".
- OCA `base_rest` and `endpoint` (functional reference only, LGPL/AGPL).
- RFC 8594 (`Sunset` header), RFC 9745 (`Deprecation` header).
