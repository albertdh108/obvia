# 0016. Role-based access control, deny by default in the server

| | |
|---|---|
| Status | accepted |
| Date | 17 Dec 2026 |
| Decided by | owner |

## Context

Inside a company there is no authorisation: whoever holds a token for the
company may post, close a VAT period or a year, and change accounts and
settings. Three checks compare `user_tenants.role` as a string. A company
will get a second user (backlog 5); before that, rights must exist and be
enforced. Options seen: a fixed role column with checks in the handlers,
checks only in the screens, or permissions declared per route with roles as
data.

## Decision

- Every route declares one permission: a module and an action from a
  catalogue in code (or member, self-service, instance, derived). Public
  routes are an explicit list. A test fails on a route without one, and the
  table of route and permission is a committed file reviewed in every diff.
- The server decides, before the handler runs: without the permission, 403
  (deny by default). The screens only hide what the server refuses.
- Roles are data per company, in the company database: standard roles
  shipped and kept up to date by Obvia, custom roles copied from them. A
  user may have several roles; scopes per journal and per warehouse narrow
  his rows. Membership stays in the main database and is checked per
  request.
- The systeembeheerder (instance) is separate from company roles and has no
  access to a company's data without membership.
- Built in steps R0 to R7; R0 declares the permissions in report mode
  (would-be refusals are logged, nothing is refused), R2 enforces.

The 20 decisions behind this, approved on 17 Dec 2026, are in
`docs/access-control.md`, "Decisions for the owner".

## Consequences

- Every new route needs a permission and a line in
  `backend/testing/permissions.txt`; a new module needs its pairs in the
  catalogue.
- Two small queries per request from R2; a cache only if measured.
- Whoever administers a self-hosted company's database can change its
  roles, as with all its data.
- Existing members keep exactly today's rights through the transitional
  role "lid (overgang)"; nobody is locked out by the migration.

## Sources

`docs/access-control.md` (design and decisions of 17 Dec 2026);
`docs/risks-and-roadmap.md` backlog 5; `docs/architecture.md` risk 3.
