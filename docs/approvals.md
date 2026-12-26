# Approvals: a person approves sensitive requests of integrations

An integration (an API key on `/api/v1`, or an AI assistant through
[MCP](mcp.md)) can be made to wait for a person before a sensitive write
runs: finalizing an invoice, confirming a purchase order, or every write of
one integration. The request is stored, not run; a person with the right
sees exactly what will run and approves or rejects it on the screen
**Goedkeuringen**. On approval it runs once, with the integration's rights
of that moment. Built 26 Dec 2026, branch `approvals` (point 16 of the
plan, P4 "human approval of sensitive actions").

| Part | Where |
|---|---|
| Rights | decision 37 (**proposed**, not yet approved) in [access-control.md](access-control.md) |
| Keys, version 1 | [integrations.md](integrations.md); MCP: [mcp.md](mcp.md); event `approval.decided`: [webhooks.md](webhooks.md) |
| Screens | Goedkeuringen (`/jovahagyas/lista`, detail `/jovahagyas/reszletek/:id`), menu Settings; the policy in Settings > Integraties, card "Approval"; a line in "To do" on the start page |
| Code | crate `obvia-approvals` (`backend/crates/approvals`), feature `approvals`, app `approvals`; screens in `frontend/src/components/modules/approvals` behind the build flag `__OBVIA_APPROVALS__` |
| Migration | `backend/migrations/tenant/20270103090000_approvals.up.sql` |

## How it is built (module choices)

As modular as the owner asked (26 Dec 2026):

| Choice | Why |
|---|---|
| Its own crate and Cargo feature (`approvals`, needs `integrations`), its own app in the catalogue (`approvals`, needs `integrations`, active by default) | ADR 0017: a server built without it has no approval routes, no gate and no screens; a company can switch it off |
| The core knows nothing of approvals, only a narrow hook: after the permission layer allowed a request, it runs an `AfterAllowed` step if one is in the request (`access::layer::AfterPermission`) | ADR 0019: core does not depend on module crates; the gate needs the permission decision (an approval is only stored for a request the key may make) |
| The gate is a layer the app puts on the routes of version 1 (`gate::layer`), between the idempotency layer and the permission layer | the idempotency replay and the key's rights come before it; the route and the handler stay untouched |
| Execution goes through the same router of version 1, in-process, with the key's current grant (`execute::Executor`) | no second code path: the route, its permission, its scopes and its validation decide again |
| The event `approval.decided` is an "own event" of the outbox: it goes only to the webhooks of the integration that asked (`outbox::OWN_EVENTS`, `outbox::audience`) | an integration sees only its own requests |
| The operations a policy can name are one table (`operations::OPERATIONS`): the 14 writes of version 1, with their permission and the document whose amount and number the summary reads | a new write of version 1 is one line |
| The frontend has its own folder, texts (`locales/approvals/`) and build flag | a build without the feature leaves the screens and texts out (checked in CI by `scripts/build-size.mjs`) |

## The flow

1. A key calls a write of version 1, e.g. `POST /api/v1/invoices/finalize`.
2. The key layer, the idempotency layer and the permission layer run as
   always: a key without the scope gets the route's 403, not an approval.
3. The gate looks up the rule: the integration's mode (`always`: every
   write waits) or else the company policy of the operation (required or
   not, optionally only above an amount).
4. If it must wait, the request is stored in `approval_requests` with the
   integration, key, channel (`api` or `mcp`), method, path, the body
   exactly as received with its SHA-256, a summary for the person, the
   Idempotency-Key and the expiry, and audited (`approval_requested`).
   Nothing else runs.
5. The answer is `202 Accepted`:

```json
{
  "data": {
    "code": "approval_required",
    "message": "A person must approve this operation before it runs",
    "approval": {
      "id": "0194...",
      "operation": "POST /invoices/finalize",
      "summary": {"operation": "POST /invoices/finalize", "document": "invoice",
                  "document_id": "0193...", "number": null, "contact": "Klant BV",
                  "amount_net": "100.00"},
      "idempotency_key": "finalize-1",
      "status": "pending",
      "requested_at": "2026-12-26T10:00:00Z",
      "expires_at": "2027-01-02T10:00:00Z",
      "decided_at": null, "decision_note": "",
      "result_status": null, "result_body": null, "finished_at": null
    }
  }
}
```

   with `Location: /api/v1/approvals/get?uuid=<id>`. The OpenAPI document
   of version 1 lists this 202 on the 14 writes.
6. The key follows the request with `GET /api/v1/approvals/get?uuid=<id>`
   (any key of the integration, only its own requests: another
   integration's id is 404), or with the webhook event `approval.decided`.
7. A person opens it under Goedkeuringen: the summary (document, number,
   contact, amount excl. VAT, Peppol), the integration, the reason, and the
   body exactly as stored with its hash. He approves or rejects it, with an
   optional note the integration also sees.
8. On approval the request becomes `executing` (audited
   `approval_approved`), then runs through the route of version 1 as the
   integration: the key must still be valid, its grant is read again, the
   route checks its permission and the body. The outcome (HTTP status and
   answer, at most 256 KiB) is stored: `executed` for 2xx, else `failed`
   (e.g. 403 when the integration lost the right, 409 when the invoice was
   changed meanwhile), audited `approval_executed` as the integration.

### Statuses

| Status | Meaning |
|---|---|
| `pending` | waits for a person |
| `executing` | approved, running |
| `executed` | approved and done; `result_status` 2xx and `result_body` are the operation's answer |
| `failed` | approved, but the operation refused it (its status and answer are stored) |
| `rejected` | a person rejected it; nothing ran |
| `expired` | nobody decided before `expires_at`; nothing ran |
| `cancelled` | the key was revoked or the integration switched off while it waited |
| `unknown` | it was running when the server stopped (after 15 minutes in `executing`): check the document |

Only forward steps are possible (`pending` to `executing`, `rejected`,
`expired` or `cancelled`; `executing` to `executed`, `failed` or
`unknown`), enforced by a trigger.

### Idempotency

The same Idempotency-Key with the same body returns the same approval
(also after the 24 hours of the idempotency store: the request itself is
looked up by integration and key). The same key with another body or path
is 422 `idempotency_key_reused`. Without an Idempotency-Key every call is a
new request. When approved, the request runs once.

### MCP

A write tool whose request waits returns a successful tool result (not an
error) that says so plainly, so the assistant does not retry:

> invoices_finalize was NOT carried out yet: the company requires a
> person's approval first (approval <id>, expires <time>). Do not call it
> again and do not try another way; tell the user it waits for approval in
> Obvia (Goedkeuringen) and check its status later with approvals_get
> (uuid <id>). When approved it runs once.

`_meta` carries `obvia/approvalRequired: true` and `obvia/approvalId`. The
tool `approvals_get` is listed for every key (its own requests only).

## The policy

Settings > Integraties, card "Approval" (only the bedrijfsbeheerder
changes it, decision 37 (b) proposed):

| Setting | Default |
|---|---|
| Operations that need approval | `POST /invoices/finalize` (also credit notes: they are finalized the same way) and `POST /purchase_orders/confirm`; the other 12 writes off |
| Threshold per operation | none (always); only for operations on a document with an amount (the sum of the lines excl. VAT as stored); a document whose amount cannot be read waits anyway |
| Per integration | `company` (the policy above) or `always` (every write of version 1 waits) |
| Expiry | 7 days (1 to 30) |

Every change is audited (`approval_policy_changed`, before and after).
Version 1 has no payments, bank allocations or sending of documents, so
there is nothing to set for them; a later operation is one line in
`operations::OPERATIONS`.

## Safety

| Rule | Where |
|---|---|
| Four eyes: the approver is a person (`users.kind = 'person'`), never an integration and never the principal that asked | `repository::lock_pending`; trigger `approval_requests_guard` (person only, `decided_by_id <> integration_id`) |
| The approver needs `approvals:approve` and the permission of the operation itself (e.g. `sales_invoices:post`) | `handler::approve` with the `Gate` (refusals audited) |
| Keys never reach the decisions: `approvals` is in `forbidden_for_keys`; version 1 has only `approvals/get` | `integrations::forbidden_for_keys`, `PUBLIC_V1` |
| The body, its hash, path, method, summary and expiry cannot change; a row cannot be deleted; decisions and outcomes cannot change once set | trigger `approval_requests_guard`; the hash is checked again before the run |
| Executed with the integration's current rights, not the person's; a revoked key or an inactive integration cannot run | `execute::run` |
| Two approvers at the same moment: one runs it, the other gets 409 | `SELECT ... FOR UPDATE` in `lock_pending` |
| Revoking a key or switching an integration off cancels its waiting requests (audited `approval_cancelled`) | triggers on `api_keys` and `integrations` |
| Expiry: a job every 10 minutes marks waiting requests past their expiry `expired` and stale `executing` ones `unknown` (audited); a decision on an expired request is refused even before the job | `jobs.rs`, `lock_pending` |
| Bodies up to 1 MiB (else 413) | `gate.rs` |

### When the app is off

The bedrijfsbeheerder can switch the app Goedkeuringen off (Settings >
Apps). Then the gate is off (the writes run directly, as without the app),
the stored requests stay, nothing can be approved or rejected, and the
routes `/api/approvals/*` and `/api/v1/approvals/get` answer 404
`module_inactive`. Switched on again, the waiting requests are there; the
expired ones are closed by the job.

## Routes

| Route | Permission |
|---|---|
| `GET /api/approvals/list?status=pending\|approved\|rejected\|expired\|cancelled\|all` | approvals:view |
| `GET /api/approvals/pending_count` | approvals:view |
| `GET /api/approvals/get?uuid=` | a person: approvals:view (with the body); a key: its own request (without the body) |
| `POST /api/approvals/approve`, `POST /api/approvals/reject` `{id, note}` | approvals:approve (and the operation's permission to approve) |
| `GET /api/approvals/policy` | integrations:view |
| `PUT /api/approvals/policy/update` | integrations:administer |
| `GET /api/v1/approvals/get?uuid=` | any key, its own integration's requests |

Errors: 409 `approval_decided` (already decided, expired or cancelled),
403 `four_eyes` (the integration itself, or not a person), 404 (unknown or
another integration's).

## Tables (company database)

| Table | Content |
|---|---|
| `approval_settings` | one row: `expiry_days` |
| `approval_policies` | per operation (`POST /invoices/finalize`): `required`, `min_amount`, who changed it and when |
| `approval_integration_modes` | per integration: `company` or `always` |
| `approval_requests` | the requests (see above), never deleted |

The down migration removes the tables, triggers and the app row but keeps
the audit rows (`access_audit` events `approval_*`; their check stays
while such rows exist).

## Tests

| What | Where |
|---|---|
| Operations, rules, summary, repository, MCP text | unit tests in `crates/approvals`, `crates/mcp/src/transport.rs` |
| Every operation has its route's permission; who may approve and set the policy; version 1 holds only `approvals/get` and documents the 202 | `crates/app/src/tests/approvals.rs` |
| The whole flow on a company database: 202, replay (also after the idempotency store forgot it), 422 on another body, the key reads its status and another integration's key does not, the integration cannot approve, a person approves and the invoice is final once, reject changes nothing, expired cannot be approved, lost rights give `failed` 403, revoked key cancels, two approvers give one execution, threshold, mode `always`, the event only to the own webhook, the app off | `approvals_on_a_company_database` (DB test) |
| Guard trigger, revoke cancels with audit, down after use keeps the audit rows | `crates/approvals/src/db_tests.rs` |
| Screens | `frontend/src/components/modules/approvals/*.test.ts(x)`, `dashboard/lib/todo.test.ts` |
| E2E | `e2e/tests/flow.spec.ts`, step "another program": mode `always`, a 202, approve on the screen, the contact is created |

## Not built

- Approval by more than one person, or by a person chosen per operation.
- A threshold in the currency of the document: the amount is the sum of the
  lines as stored (with foreign currency, point 13, to be revisited).
- Approvals for a person's own requests (only integrations' keys wait).
- An approval screen for the integration's own staff (they follow the
  status through `approvals/get` or the webhook).
