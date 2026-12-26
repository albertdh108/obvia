# Webhooks

Obvia tells another program that something happened (an invoice was
finalized, a delivery is done) by sending an HTTP `POST` to a URL of that
program: a webhook. The events come from a transactional outbox, so an
event exists exactly when its change is committed. Built 25 Dec 2026,
branch `api` (point 9 of the plan). See also
[integrations.md](integrations.md) for the API keys and the API itself.

Functional reference: the OCA module `webhook` (Odoo 12 to 16,
github.com/OCA/webhook, AGPL-3.0), read and rebuilt; no code was copied
(`THIRD_PARTY_NOTICES.md`). Deviations: OCA sends from inside the
transaction of the change and does not retry; Obvia writes an outbox row in
the transaction and delivers afterwards, signed, with retries, a log and
SSRF protection.

## Events

| Event | When | Integration needs | `data` |
|---|---|---|---|
| `invoice.finalized` | a sales invoice gets its number | `sales_invoices:view` | id, kind, number, year, invoice_date, due_date, customer_id, total_net, total_vat, total, credited_invoice_id, sales_order_id |
| `invoice.paid` | nothing is open any more (bank allocations and final credit notes), once per invoice | `sales_invoices:view` | id, number, year, customer_id, total |
| `credit_note.finalized` | a credit note gets its number | `sales_invoices:view` | as `invoice.finalized` |
| `sales_order.confirmed` | a sales order is confirmed | `sales_orders:view` | id, number, year, customer_id, quote_id, order_date, delivery_date |
| `delivery.done` | a delivery note is validated | `deliveries:view` | id, number, year, sales_order_id, warehouse_id, delivery_date |
| `purchase_order.confirmed` | a purchase order becomes "purchase" | `purchase_orders:view` | id, number, year, supplier_id, order_date, planned_date, currency_code |
| `receipt.done` | a receipt or return is validated | `receipts:view` | id, kind, number, year, purchase_order_id, warehouse_id, done_date |
| `purchase_invoice.finalized` | a purchase invoice is booked | `purchase_invoices:view` | id, kind, number, year, supplier_id, invoice_date, due_date, total, credited_invoice_id, purchase_order_id |
| `payment.sent` | a batch payment (SEPA file) is validated | `payments:view` | id, number, year, reference, payment_method, execution_date |
| `contact.created` | a contact is made | `contacts:view` | id, name, is_customer, is_supplier, vat_number, status, deleted |
| `contact.updated` | a contact changes (not the Peppol check alone) | `contacts:view` | as `contact.created` |
| `approval.decided` | a request of the integration that waited for approval is decided or closed: executed, failed, rejected, expired, cancelled or unknown ([approvals.md](approvals.md)); only with the app Goedkeuringen | none: it goes only to the webhooks of the integration that asked | id, integration_id, operation, status, result_status, decided_at, finished_at |
| `stock.below_minimum` | the stock on hand drops below a minimum that is set (greater than 0) | `stock:view` | id (inventory row), product_id, warehouse_id, quantity_on_hand, minimum_stock |

The payload carries ids and a minimal snapshot, never a secret. Fetch the
full record with the API (`GET /api/v1/invoices/get?uuid=...`) and the key
of the integration. A webhook belongs to an integration: it can subscribe
only to events whose module the integration's roles may view, and the job
checks that again for every event (a role taken away stops the events).

## Setting up

Settings > Integraties, tab Webhooks (the bedrijfsbeheerder,
`integrations:administer`): integration, name, URL, events. The answer
shows the signing secret (`whsec_` and 64 hex digits) once; "Nieuw geheim"
makes a new one. The URL must be `https://`; addresses of internal
networks are refused (below).

## What is sent

```http
POST /hooks/obvia HTTP/1.1
Content-Type: application/json
User-Agent: Obvia-Webhooks/1
Obvia-Event: invoice.finalized
Obvia-Delivery: 019a5c1e-...           (the id of this delivery; the same on a retry)
Obvia-Signature: t=1767000000,v1=5f2b...

{"id":"019a5c1d-...","type":"invoice.finalized","created_at":"2026-12-25T10:00:00Z",
 "company_id":"019a...","data":{"id":"...","number":12,"year":2026,...}}
```

`id` is the event id: the same event may arrive more than once (at least
once), so a receiver keeps the ids it has handled and ignores a repeat.
Answer with any 2xx within `webhook_timeout_secs` (10 by default); do the
work afterwards.

## Verifying the signature

`v1` is the hex HMAC-SHA256, with the secret as key, of the timestamp, a
dot and the raw body as received. Refuse a request whose timestamp is more
than five minutes away from now (replay), and compare in constant time.

```python
import hashlib, hmac, time

def verify(secret: str, header: str, body: bytes, tolerance: int = 300) -> bool:
    parts = dict(p.split("=", 1) for p in header.split(","))
    t, sent = int(parts["t"]), parts["v1"]
    if abs(time.time() - t) > tolerance:
        return False
    expected = hmac.new(secret.encode(), f"{t}.".encode() + body, hashlib.sha256).hexdigest()
    return hmac.compare_digest(expected, sent)
```

```js
// Node.js, with the raw body (express.raw({ type: "application/json" }))
import crypto from "node:crypto";

export function verify(secret, header, rawBody, tolerance = 300) {
  const parts = Object.fromEntries(header.split(",").map((p) => p.split("=", 2)));
  const t = Number(parts.t);
  if (!Number.isFinite(t) || Math.abs(Date.now() / 1000 - t) > tolerance) return false;
  const expected = crypto.createHmac("sha256", secret).update(`${t}.`).update(rawBody).digest("hex");
  const a = Buffer.from(expected), b = Buffer.from(parts.v1 ?? "");
  return a.length === b.length && crypto.timingSafeEqual(a, b);
}
```

## Delivery, retries and the log

| | |
|---|---|
| Job | every `[integrations] webhook_interval_secs` (15), in each company where the module `integrations` is active |
| Order | best effort, per webhook: in the order the events were written (the outbox id), and a later delivery waits while an earlier one waits for a retry. Two transactions that commit in the other order than they wrote can arrive in the order they wrote; a receiver that needs the latest state fetches the record |
| Permission | checked again before every attempt, also of a delivery sent again by hand: a delivery the integration may no longer see is marked dead ("not sent: the integration may no longer see this event") |
| Companies | up to 4 at the same time, so one slow endpoint does not hold up the other companies |
| Retry | any answer other than 2xx, a timeout or a refused address: again after 30 s, 1, 2, 4, 8 ... minutes (at most 6 hours) |
| Dead | after `webhook_max_attempts` (8) attempts; the next delivery then goes on |
| Log | Settings > Integraties > Webhooks, a webhook's deliveries: status, attempts, HTTP status, error, the body as sent; **Opnieuw versturen** sends a delivered or dead delivery again |
| Clean-up | events 7 days after they were handed out, delivered and dead deliveries after 30 days |
| Answer | at most 64 KiB is read; 500 characters of a failing answer are kept in the log |

An event is written only while the module `integrations` is on for the
company and an active webhook of an active integration wants it; a
webhook made later does not receive earlier events, and nothing that
happens while the module is off is sent later. Events already written
when the module goes off wait and are delivered when it is switched on
again; the clean-up of the log runs either way. `invoice.paid` is sent
once per invoice, kept in `outbox_once` (not by looking for an earlier
event, which the clean-up deletes).

## SSRF protection

The server sends requests on behalf of whoever may create a webhook, so it
must not reach its own network. Before every attempt the host is resolved,
and the request is refused when any address is private (10/8, 172.16/12,
192.168/16, fc00::/7), loopback, link-local (169.254/16 with the cloud
metadata address, fe80::/10), shared (100.64/10), multicast, reserved or a
documentation range, also inside IPv4-mapped and NAT64 IPv6 addresses;
6to4 (2002::/16), Teredo (2001::/32) and local NAT64 (64:ff9b:1::/48)
addresses are refused whole. The
connection goes to the checked address (no second lookup, so no DNS
rebinding), without redirects and without a proxy. A URL with a user name
or password is refused.

`[integrations] allow_local_webhooks = true` allows `http://` and internal
addresses: for development and the E2E suite only, never on a server
reachable from outside.

## Secrets

The signing secret is stored sealed with `[secrets] key` (AES-256-GCM, the
row id as associated data, `common::secrets`), in plain text when no key is
configured (as the company database passwords, `security.md`). `obvia_cli
secrets rotate` does not reseal webhook secrets yet (open point); after a
key change, keep the earlier key in `[secrets] previous` or renew the
secrets of the webhooks.

## Tables

| Table | What |
|---|---|
| `outbox_events` | the events, written by triggers (`outbox_emit`) in the transaction of the change; `dispatched_at` once handed out |
| `webhook_subscriptions` | integration, name, URL, events, sealed secret, active, deleted |
| `webhook_deliveries` | one per webhook and event: the body as sent, status `pending`/`delivered`/`dead`, attempts, next attempt, HTTP status, error |

Migration `20261228110000_outbox_webhooks` (company databases). It changes
no existing row; the triggers write only while a webhook exists.
