# Integrations: the API for other programs

Another program (a webshop, a planning tool, the accountant's program)
reads and writes a company's data with an **API key**, on a frozen
version of the API (`/api/v1`), and hears about changes through
**webhooks**. Built 25 Dec 2026, branch `api` (point 9 of the plan).

| Part | Where |
|---|---|
| Integrations and API keys | this page, "Keys"; rights: decision 32 and "Integrations and API keys" in [access-control.md](access-control.md) |
| Version 1 of the API | this page, "Versioning"; [ADR 0018](adr/0018-public-api-v1.md) |
| Idempotency keys | this page, "Idempotency" |
| Webhooks | [webhooks.md](webhooks.md) |
| Full data export | [data-export.md](data-export.md) |
| Screen | Settings > Integraties (`/integraciok`), Settings > Data export (`/adat-export`) |

Functional reference: Odoo Community "API Keys" (`res.users.apikeys`,
LGPL-3.0) and the OCA modules `base_rest`, `endpoint` and `webhook`, read
for what they do; no code was copied (`THIRD_PARTY_NOTICES.md`, ADR 0013).
Deviations from Odoo: a key belongs to an integration, not to a person
(Odoo: a key acts as the user who made it, with all his rights); a key has
scopes, an expiry, an IP allowlist and a rate limit; the API is versioned
REST instead of XML-RPC/JSON-RPC on the models.

## Quick start

The bedrijfsbeheerder (only he, decision 32) opens Settings > Integraties:

1. **New integration**: a name ("Webshop") and one or more roles of the
   company (for example Verkoper). The integration can never do more than
   these roles; the bedrijfsbeheerder role cannot be given.
2. **New key**: a name, the scopes (for example `contacts:view`,
   `contacts:create`, `sales_invoices:view`), optionally an expiry date and
   the addresses it may come from. The key is shown **once**; copy it into
   the other program. Obvia keeps only a hash.

Then, from the other program:

```sh
KEY=obv_...   # the key, from the other program's secret store

# The documents of version 1
curl -s https://obvia.example.com/api/v1/openapi.json

# Contacts
curl -s -H "Authorization: Bearer $KEY" \
  https://obvia.example.com/api/v1/customers/list

# A new contact, safe to retry
curl -s -X POST -H "Authorization: Bearer $KEY" \
  -H "Content-Type: application/json" \
  -H "Idempotency-Key: 6f1c2e8a-webshop-customer-1042" \
  -d @customer.json \
  https://obvia.example.com/api/v1/customers/create
```

The key names its company, so no company needs to be chosen. The answer
has the same envelope as for the screens: `{"data": ...}` on success,
`{"error": {"message": ..., "code": ...}}` on a refusal.

## Keys

| | |
|---|---|
| Format | `obv_<company id, 32 hex>_<prefix, 12 hex>_<secret, 64 hex>`; the prefix is shown in the list (`obv_…_<prefix>`), the secret never again |
| Stored | SHA-256 of the secret (256 random bits, so no slow hash is needed), compared in constant time |
| Sent as | `Authorization: Bearer obv_...`, next to the login tokens of people (a token without the `obv_` form is read as a login token) |
| Scopes | `module:action` pairs within the integration's roles. What the handler sees is narrowed to them: a key with `contacts:view` cannot create a contact even if the role could |
| Never | users and roles, integrations, company administration (`company:administer`), the data export, two-factor, self-service, instance or named-company routes; whatever the scopes (`integrations::forbidden_for_keys`) |
| Expiry | optional date; an expired key answers 401 |
| IP allowlist | optional list of addresses or networks (`203.0.113.7`, `198.51.100.0/24`); the client address is read as for logins (`security.md`, "Client address and the reverse proxy") |
| Revoked | at once and for good; a key never changes what it grants (trigger `api_keys_guard`) |
| Last use | `last_used_at`, written at most once a minute per key |
| Rate limit | `key_requests_per_minute` per key (default 600), then 429 with `Retry-After` |
| Audit | every change by a key is in the audit log as "Integratie Webshop"; every refusal too (`record_denied`) |

An inactive integration stops all its keys and webhooks; so does switching off the module Integraties (Settings > Apps). Every request of
a key goes through the same permission check, module gate (a module the
company has not activated answers 403) and audit as a person's.

## Versioning

`/api/v1` is an explicit frozen list of 40 operations (`PUBLIC_V1` in
`backend/src/integrations/v1.rs`): contacts, products, taxes,
warehouses, stock, quotes, sales orders, delivery notes, invoices and
credit notes, purchase orders, receipts, purchase invoices, payments.
They run through the same handlers as `/api/...`; any other path under
`/api/v1` answers 404 `not_in_v1`. The screens keep using `/api/...`,
which is internal and changes without notice (do not integrate on it).

| | |
|---|---|
| Document | `GET /api/v1/openapi.json` (no key needed) |
| Allowed within v1 | a new operation, a new optional field or parameter, a new response field or enum value. A client ignores fields and values it does not know |
| Breaking | removing an operation, parameter or response field; a new required field; a narrower request type; a removed request enum value |
| Check | the snapshot `backend/testing/openapi-v1.json` (test `the_v1_document_matches_its_snapshot`, rewrite with `OBVIA_UPDATE_OPENAPI_V1=1`) and the CI step "API v1 against main" (`ci.md`), which compares with the snapshot on `main` |
| Deprecation | a breaking change ships as `/api/v2` next to v1. An operation that will go away is marked `deprecated` in the document and answers with `Deprecation` and `Sunset` headers for at least 12 months and one release before removal; the release notes name it. None is deprecated today |

## Idempotency

A `POST` or `PUT` with an `Idempotency-Key` header (1 to 255 visible ASCII
characters; a UUID is a good choice) is done once. The key is stored per
company and per principal (the integration or the person), with a hash of
the method, path and body, for `idempotency_ttl_hours` (default 24).

| Situation | Answer |
|---|---|
| First request | done as usual; a success or a 4xx refusal of the content (400, 422) is stored |
| Same key, same request | the stored answer again, with `Idempotent-Replayed: true`; nothing is done twice |
| Same key, other body, path or method | 422 `idempotency_key_reused` |
| Same key while the first is still running | 409 `idempotency_in_progress`; retry later |
| An invalid key header | 400 `invalid_idempotency_key` |
| The first answered 5xx, 401, 403, 404, 408, 409 or 429 | not stored: the same key may be sent again |

An answer larger than 1 MiB is not stored (the key is released); a key
left running for 10 minutes (a crash) may be taken over. Without the
header nothing changes. The same layer works for the screens.

## Webhooks

See [webhooks.md](webhooks.md): the events, the payload, the signature
`Obvia-Signature: t=...,v1=...` and how to verify it, retries and the
delivery log. A webhook belongs to an integration and only receives
events of modules that integration may view.

## Errors

| Status | `code` | Meaning |
|---|---|---|
| 400 | `invalid_idempotency_key`, or a validation code | the request is malformed |
| 401 | `invalid_api_key` | unknown, revoked or expired key, inactive integration, module Integraties not active in the company, or an address outside the allowlist (one message for all, the log has the reason) |
| 403 | (permission message) | the key's scopes or roles do not allow it, the route is never open to keys, or the route's module is not active in the company |
| 404 | `not_in_v1` | the operation is not in version 1 |
| 409 | `idempotency_in_progress` | the same idempotency key is still running |
| 422 | `idempotency_key_reused`, or a validation code | another request with the same idempotency key, or content refused |
| 413 | `payload_too_large` | a request with an idempotency key over 16 MiB |
| 429 | `rate_limited` | over `key_requests_per_minute`; wait `Retry-After` seconds |
| 503 | | the company database is not reachable |

Error messages follow `Accept-Language` (en, nl, fr, hu) as for the
screens.

## Configuration

```toml
[integrations]
key_requests_per_minute = 600   # per key
idempotency_ttl_hours = 24
webhook_timeout_secs = 10
webhook_max_attempts = 8
webhook_interval_secs = 15      # how often the delivery job runs
allow_local_webhooks = false    # true only for development and tests
export_dir = "data/exports"     # data-export.md
export_link_hours = 24
```

Every value is optional; the defaults are shown.

## Tables (company database)

| Table | Migration | Content |
|---|---|---|
| `integrations`, `api_keys`; `users.kind` | `20261228090000_integrations` | the integration principal, its keys (hash, prefix, scopes, expiry, allowlist, revoked, last use) |
| `idempotency_keys` | `20261228100000_idempotency` | stored answers, swept after the TTL |
| `outbox_events`, `webhook_subscriptions`, `webhook_deliveries` | `20261228110000_outbox_webhooks` | the outbox, the webhooks (secret sealed with `[secrets] key`), the delivery log |
| `data_exports` | `20261228120000_data_exports` | export jobs |

All four migrations only add tables, columns with defaults and triggers;
existing rows are untouched. The triggers write an outbox row only when an
active webhook of an active integration wants the event, so a company
without webhooks writes nothing extra.
