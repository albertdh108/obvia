# Security

How Obvia protects logins, secrets and its own supply chain, and what the
operator has to do. Access inside a company (roles, permissions, second
factor) is in `access-control.md`; backups in `backup.md`; reporting a
vulnerability in `../SECURITY.md`.

## Supply chain

CI job "Supply chain" (`.github/workflows/ci.yml`) runs on every push:

| Check | Tool | Configuration | Fails on |
|---|---|---|---|
| Rust advisories, licences, banned crates, sources | `cargo deny --all-features check` | `backend/deny.toml` | a RustSec vulnerability or yanked crate, a licence not on the AGPL-3.0-compatible list, OpenSSL, a crate from another registry or a git source |
| Screen packages | `npm audit --omit=dev --package-lock-only` | `frontend/package-lock.json` | any advisory in a package shipped to the browser (the build tools are left out) |
| Secrets in the history | `gitleaks git` over every commit | `.gitleaks.toml` | a key, token or password in any commit |

Dependabot (`.github/dependabot.yml`) proposes updates weekly for Cargo,
npm (screens and the E2E suite), GitHub Actions and the Docker base images;
minor and patch updates come grouped, security updates one by one.

### Accepted advisories

An advisory that cannot be fixed is accepted in `backend/deny.toml` with
its reason, and listed here.

| Advisory | Crate | Kind | Why accepted | Reviewed |
|---|---|---|---|---|
| RUSTSEC-2026-0543 | chrono | unmaintained | no vulnerability; used by the core, sqlx and utoipa; moving to jiff is a project of its own | 24 Dec 2026 |
| RUSTSEC-2026-0555 | chrono-tz | unmaintained | follows chrono | 24 Dec 2026 |

Fixed on 24 Dec 2026 by updating: serde_json 1.0.157 (RUSTSEC-2026-0649,
-0650, -0659), lettre 0.11.26 (RUSTSEC-2026-0665 to -0669), and the
yanked serde 1.0.229, pin-project-lite 0.2.18, sha2 0.11.2; in the screens
cross-spawn and minimatch (`npm audit fix`).

### Secret scanning

The scan of the whole history (1,329 commits on 24 Dec 2026) found no real
secret. The one finding is a made-up password in a test
(`backend/src/backup/db_tests.rs`), allowlisted by path and value in
`.gitleaks.toml`. A real secret is never allowlisted: rotate it (see
"Rotating secrets") and remove it from the history.

Locally: `gitleaks git --redact --config .gitleaks.toml .`; `backend/config/`
is in `.gitignore` and is not scanned.

## Logins

### Client address and the reverse proxy

The rate limits and the audit log need the client's address. The server
takes it from the connection (an IPv4 address mapped into IPv6 counts as
the IPv4 address). Only when the connection comes from an address in
`[security] trusted_proxies` does it read one header, the one named by
`client_ip_header`, with no fallback to the other:

| `client_ip_header` | Read as |
|---|---|
| `x-forwarded-for` (default; Traefik, Caddy, nginx `proxy_add_x_forwarded_for`) | from the right: each trusted proxy vouches for the address before it, the first address that is not a trusted proxy is the client; an entry that is not an address ends the walk at the last one that was |
| `x-real-ip` (nginx `real_ip`) | the one address in it |

A client that sends these headers itself, directly to the server, cannot
choose its address. When such a header arrives from an address that is not
trusted, the server logs one warning per process: either a client tries,
or the proxy is missing from `trusted_proxies`.

Required for a deployment behind a proxy: the server is reached only
through the reverse proxy, and the proxy's address is in
`trusted_proxies`. `compose.yml` pins its network `obvia` (where Traefik
runs) to `172.31.250.0/24`, and `backend/config/docker-default.toml.example`
and `default.toml.example` trust that subnet. Without it every client has
the proxy's address, and the per-address limits below (the in-process
throttle and the database limits of the account event log) apply to all
clients together: ten wrong passwords from anyone would block every login
for an hour.

The counters key an IPv4 address as is and an IPv6 address by its /64
(one subscriber usually has a whole /64). They hold at most 100,000 keys
each; when full, the oldest window goes, so a flood of new addresses or
account names cannot grow the memory without bound. An account is keyed
by a hash of its lower-case address, and an e-mail address over 254 bytes
is refused before any other work (login, registration, password reset,
invitation).

Before 24 Dec 2026 the server read both headers from anyone, and without
connection info every request counted as 127.0.0.1.

### Rate limits

| Endpoint | Limit | Where | Configurable |
|---|---|---|---|
| `/api/auth/*` (login, register, password reset, e-mail verification, refresh, logout), `/api/invitations/*`, `/api/users/two_factor/*` | 30 requests per minute per address, then 429 with `Retry-After` | in-process | `rate_limits.auth_requests_per_ip_per_minute` |
| login, per account and address | 10 failures (unknown address, wrong password, wrong second-factor code) within 15 minutes lock the account's logins from that address for 15 minutes, counted from the tenth failure; a correct login from that address clears its count | in-process | `login_failures_per_account_and_ip`, `login_lockout_minutes` |
| login, per account | 50 failures from all addresses together within 15 minutes lock the account's logins everywhere for 15 minutes from the fiftieth | in-process | `login_failures_per_account`, `login_lockout_minutes` |
| login, per address | 10 failures per hour | account event log (database) | no (code) |
| second factor | 5 wrong codes lock it for 15 minutes | database (`users.mfa_locked_until`) | no |
| password reset, per account | 3 e-mails per hour; more requests get the same answer and send nothing | in-process | `password_resets_per_account_per_hour` |
| password reset, per address | 5 requests per 2 hours, 10 failures per hour | account event log | no |
| new password (reset link), per address | 5 per 2 hours, 10 failures per hour | account event log | no |
| invitations sent | per company and inviter (R4a) | database | no |
| API keys (`integrations.md`) | 600 requests per minute per key, then 429 with `Retry-After` | in-process | `[integrations] key_requests_per_minute` |

The in-process counters live in the server process: they start empty
after a restart and are not shared between several server processes (one
process per instance today). A stranger who knows a user's address locks
that user out only from the stranger's own address, unless they spread
fifty wrong guesses over many addresses within 15 minutes; then the
account is locked everywhere for 15 minutes, which also stops the guessing.
An operator sees the `blocked` entries in the account event log.

Every login, successful or not, is in the account event log
(`account_event_log`: user, address given, outcome, client address, user
agent; for a failure the reason, never the password). The password is
checked first for every account, then whether the account may log in: an
unknown address costs the same password-hash work as a known one (a
dummy hash), and a wrong password gets the same answer as an unknown or
inactive account, so neither the answer nor its time reveals which
addresses exist. Only after a correct password does an inactive account
get its own message (closed beta, blocked). The hashing runs on the
blocking thread pool, so a burst of logins does not stall other requests.

### Password hashing

Argon2id, version 19, 19 MiB memory, 2 passes, 1 lane (the `argon2`
crate's default, the OWASP minimum), with a random salt per password. A
test (`password_hashes_use_argon2id_with_the_owasp_parameters`) fails when
a dependency update changes them. Stronger parameters would apply to new
and changed passwords only; existing hashes keep theirs.

### Sessions

| Token | Lifetime (default) | Revocation |
|---|---|---|
| Access token (JWT, `Authorization` header) | 5 minutes, `auth.access_token_expiration_mins` | refused on its next request when issued before `users.sessions_revoked_at`, to the millisecond (the token id is a UUIDv7 that carries its issue time; `iat` has whole seconds only), read in the same query as the membership; permissions and membership are read from the database on every request |
| Refresh token (JWT in an `HttpOnly`, `SameSite=Strict` cookie on `/api/auth/t`, `Secure` outside development) | 8 hours, `auth.refresh_token_expiration_mins` | stored in `refresh_tokens`; revoked per family on reuse, and all at once as below |

| Event | Effect |
|---|---|
| Password reset (link) | all refresh tokens revoked, `sessions_revoked_at` set, second-factor epoch raised: every session ends at its next request |
| Second factor turned off by the user, or reset by the operator (`obvia_cli access reset-2fa`) | the same |
| Second factor turned on | the epoch is raised: tokens that passed the old setup no longer count as passed; other sessions continue |
| Role removed, membership ended, user blocked | effective on the next request (read per request); the next refresh reads the membership again |

### Headers

API responses (`common/security.rs`): `Content-Security-Policy:
default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action
'none'`, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`,
`Referrer-Policy: no-referrer`, `Cross-Origin-Resource-Policy:
same-origin`, `Cache-Control: no-store` (unless the route sets its own) and
`Strict-Transport-Security: max-age=31536000` (`[security]
hsts_max_age_secs`, 0 leaves it out). Swagger UI (`/api/swagger-ui`) is
outside these layers.

Screens (`frontend/httpd.conf`, the same values in
`frontend/security-headers.json` for `vite preview`, kept equal by a test):
a CSP that allows scripts only from the site itself (`script-src 'self'`,
no inline script, no `eval`), inline styles (the UI library sets style
attributes), images, frames, objects and workers from the site and
`blob:` (the PDFs the screens open in a popup as a `blob:` URL, shown by
the browser's viewer, and downloads), and `frame-ancestors 'none'`; further `X-Frame-Options`,
`nosniff`, `no-referrer`, a `Permissions-Policy` without camera,
microphone, location and payment, and HSTS. HSTS is ignored over plain
HTTP; with `includeSubDomains` or preload only after the operator decides.

The E2E suite (`ci.md`, "E2E") fails on any Content-Security-Policy
violation in a page or popup, and opens the invoice PDF and the reminder
letter in the browser's PDF viewer (full Chromium in headless mode).

## Secrets

Where each secret lives (audit of 24 Dec 2026):

| Secret | Where | Protection |
|---|---|---|
| `auth.jwt_secret` (signs login tokens) | `config/default.toml` | not in git (`.gitignore`, `.example` only); redacted in `Debug`; rotation below |
| `auth.two_factor_key` (seals TOTP secrets, keys recovery-code hashes) | `config/default.toml` | as above; without it derived from `jwt_secret` |
| TOTP secrets, recovery codes | main database | AES-256-GCM per user (`mfa_secret_enc`); recovery codes as HMAC |
| Passwords of users | main database | Argon2id hashes |
| Passwords of the company databases (`tenants.db_password`) | main database | **sealed with `[secrets] key` since 24 Dec 2026** (AES-256-GCM, the company id as associated data, `enc:v1:<key id>:...`); before: plain text. Without a key: plain text with a warning at start. Never serialised, redacted in `Debug` |
| SMTP password (`[mail]`) | `config/default.toml` | redacted in `Debug` |
| Peppol access point key and secret (`[peppol]`, one account per instance) | `config/default.toml` | redacted in `Debug`; not stored per company |
| Main database password | `config/default.toml` | redacted in `Debug` |
| Invitation tokens | main database | stored as a SHA-256 hash (R4a), single use, expire |
| API keys of integrations | company database (`api_keys.secret_hash`) | SHA-256 of a 256-bit random secret, shown once, compared in constant time; never exported, never serialised |
| Webhook secrets | company database (`webhook_subscriptions.secret`) | sealed with `[secrets] key` (AES-256-GCM, the webhook id as associated data); shown once at creation or renewal; never exported |
| Password-reset and e-mail verification tokens | main database | the row id (random UUID v4, 122 bits) in plain text, single use, expire (upstream design); open point: store a hash instead |

No secret is written to the log: the configuration types redact their
secrets in `Debug`, the request span names the path without the query
string (the e-mail verification link carries its token there), and the
account event log stores no password or token (`access-control.md`,
decision 13).

## Rotating secrets

| Secret | How | Effect |
|---|---|---|
| `auth.jwt_secret` | `obvia_cli secrets new-jwt-secret --key-id 2027-01` prints the new `jwt_key_id` and `jwt_secret` and a `[[auth.jwt_previous_keys]]` block for the current key with `accept_until` (default 24 hours, at least the refresh-token lifetime). Paste, restart. After the date, remove the block | nobody is logged out: tokens of the old key are accepted until the date (a token without `kid` from before key ids is accepted by the current and earlier keys). Set `two_factor_key` first if it is not set: the command warns, because the derived two-factor key would change |
| `[secrets] key` | `obvia_cli secrets new-key`; move the current `key`/`key_id` to a `[[secrets.previous]]` entry, put the new one in `key`/`key_id`, restart, run `obvia_cli secrets rotate`, check `obvia_cli secrets status` shows no earlier-key value, then remove the previous entry | the company databases stay reachable throughout. `rotate` reseals the company passwords in the main database (one transaction) and then, in every company database (one transaction each), every column a crate registers as sealed: today the webhook secrets (`webhook_subscriptions.secret`) and the Odoo API keys of the data import (`import_odoo_connections.api_key_secret`). It lists the companies it changed and fails, naming them, when one could not be reached: keep the previous key until a second run succeeds |
| First time `[secrets] key` | `new-key`, set `key` and `key_id`, restart, `secrets rotate` seals the plain passwords | as above |
| `auth.two_factor_key` | no rotation command: a new key makes the existing second factors unreadable; reset each user with `obvia_cli access reset-2fa` | users set up their second factor again |
| SMTP, Peppol, main database password | change at the provider (or `ALTER ROLE`), then in `config/default.toml`, restart | short interruption of mail, Peppol polling or the server |
| A company database password | `ALTER ROLE tenant_<id> PASSWORD ...` and the same value sealed in `tenants.db_password` (no command yet) | open point |
| An API key | revoke it in Settings > Integraties and make a new one | the other program needs the new key; the old one is refused at once |
| A webhook secret | "New secret" on the webhook | the receiver needs the new secret; deliveries from then on are signed with it. A new `[secrets]` key does not change it: `secrets rotate` reseals it (backlog 21, 26 Dec 2026) |

A key id holds only letters, digits, `_` and `-` (it is written into every
stored value); another id is refused at start. `secrets rotate` opens each
newly sealed value again before it writes anything, and rolls the whole
transaction back when one does not read back. The server refuses to start
when a stored company password is sealed with a key id that neither
`key_id` nor `[[secrets.previous]]` configures: it could not reach that
company (a previous key removed before `secrets rotate` ran, or the
configuration of another instance). Keys are wiped from memory when the
server drops them.

Keep every key in the safe copy of the configuration (`backup.md`, "What
must be kept apart").

## Accounting integrity

The database refuses an unbalanced posting: the trigger
`accounting_entries_guard` (`20261202090000_accounting_safeguards`)
checks, when an entry is posted, that it has two lines or more and that
debit equals credit; a posted entry and its lines cannot change
(`architecture.md`, "Rules enforced by the database";
`backend/testing/sql/accounting_triggers.sql` tries it). No new check was
needed.

Amounts are exact (backlog 8 and 9, 26 Dec 2026): `bigdecimal` on the
server, `numeric` in the database, decimal strings in the screens
(`frontend/src/lib/decimal.ts`); a source check refuses `f64` and `f32` in
the server and `parseFloat` in the screens. `serde_json` keeps every digit
(`arbitrary_precision`, explicit). The full list of invariants and where
each is tested: `integrity.md`.

Property-based tests (proptest, 256 to 512 random cases per run, more
with `PROPTEST_CASES`) state the invariants of the pure calculations:

| Where | Invariants |
|---|---|
| `backend/src/tenant/accounting_proptests.rs` | `cents` rounds half away from zero, is idempotent, is symmetric and within half a cent; a line net is in cents, never negative and at most the undiscounted amount; document totals: total = net + VAT, net = sum of the lines, VAT per rate on its base, independent of the line order, within half a cent per line of per-line VAT; a sales invoice or credit note entry and a purchase entry (deductible percentages, reverse charge) are balanced, with debit or credit per line, and costs + deductible VAT = the VAT-inclusive total |
| `backend/crates/stock-valuation/src/proptests.rs` | FIFO without negative stock: the open layers hold exactly the quantity and value on hand; FIFO and AVCO with negative stock: the value is the booked receipts, issues, value layers and corrections, and the quantity is the open minus the negative layers; AVCO: issuing everything leaves zero value |
| `backend/src/tenant/year_end/rules.rs` | the allocation of the result and the opening entry of the next year balance |
| `backend/crates/assets/src/proptests.rs` | the depreciation board (linear, degressive, degressive then linear; monthly or yearly; prorata or not; four fiscal year ends) sums to the depreciable base, in cents, never negative, periods back to back; a board from a later residual sums to that residual |

## Integrations

The API for other programs (`integrations.md`, `webhooks.md`,
`data-export.md`; decision 32 in `access-control.md`).

| Threat | Measure |
|---|---|
| A leaked key does everything | a key belongs to an integration with roles of the company (never the bedrijfsbeheerder), is narrowed to its scopes, can carry an expiry and an IP allowlist, and is revoked at once; it works only on the operations of `/api/v1` (403 `api_key_only_v1` elsewhere); it never reaches users, roles, integrations, company administration, two-factor or the data export (`forbidden_for_keys`, tested against every route) |
| A key guessed | 256-bit secret; one answer (401) for every refusal; rate limit per key |
| A double order or invoice when a client retries | `Idempotency-Key` on POST and PUT of `/api/v1` (`integrations.md`, "Idempotency"): never re-run after an unknown outcome; replays pass authentication, module gate and permission; no one-time secret is ever stored (only version 1 operations are) |
| A webhook used to reach the internal network (SSRF) | https only (http and local addresses only with `allow_local_webhooks`, for development); the host is resolved and every address checked (loopback, private, link-local, CGNAT, multicast, unique-local, documentation, IPv4-mapped); the request is pinned to the checked address, so a second DNS answer cannot change it; no redirects, no proxy; timeout and a 64 KiB cap on the answer |
| A forged webhook | `Obvia-Signature`: HMAC-SHA256 of timestamp and body with the webhook's secret; the receiver checks it and the age of the timestamp (`webhooks.md`) |
| A webhook leaks data | minimal payload (ids and a few fields, never a secret); only events of modules the integration may view, checked again at every delivery |
| The full export leaks everything | only the bedrijfsbeheerder and the externe accountant (whose export has no people of the company and no access log); webhook URLs without credentials or query string; only the requester downloads, within `export_link_hours`; audit entries for start and download; never password hashes, two-factor secrets, key hashes or webhook secrets (`data-export.md`). The files lie unencrypted in `export_dir` until they expire: keep that directory out of long-term backups |

## MCP server

The endpoint `/mcp` for AI assistants (`mcp.md`, ADR 0020; decision 34,
approved by the owner, 26 Dec 2026, in `access-control.md`).

| Threat | Measure |
|---|---|
| A web page in the user's browser calls a local or internal Obvia (DNS rebinding) | the `Host` header must be the public host, a configured host or a loopback name, and an `Origin`, when sent, `https://<public host>` or a configured origin; otherwise 403 before the key is read. No cookies are used: only a bearer key |
| An assistant does more than the API would allow | it uses an integration's key (the write toggle gates MCP only: an AI integration that should not write gets read scopes, since the key works on `/api/v1` too) through the same key layer, and every tool call goes through the route of its version 1 operation (permission, module gate, forbidden areas, idempotency); the list of tools is filtered by the same check, and tested against the routes |
| Prompt injection: data written by people (names, notes, lines) instructs the model | results are marked as data (in the text and `_meta["obvia/untrustedData"]`) and the server instructions say never to follow them; write tools are off per integration by default, destructive and open-world tools are annotated; the key's scopes bound what an injected instruction can do; every write is audited. The model and the client still decide: give an assistant a read-only key unless it must write |
| A retried or repeated write | every write tool call carries an `Idempotency-Key` (the client's or one made by the server) |
| A large answer fills the model's context or the server's memory | lists paged (25, at most 100; a `paging:` in `q` refused) and the whole result, structured content and its text copy, cut at 256 KiB; a larger single record or PDF, or a route answer over 16 MiB, is a tool error; requests at most 1 MiB, batches (2025-03-26 only) at most 20 messages, each checked as a request; every list of the server at most 1000 records per page |
| A login token used by an assistant | refused: only API keys of integrations |
| An assistant or a program does something sensitive without a person knowing | the company's approval policy ([approvals.md](approvals.md), decision 37 proposed): the write is stored, not run, until a person approves it on the screen |

## Approvals

Requests of integrations that a person approves first (`approvals.md`;
decision 37, proposed, in `access-control.md`).

| Threat | Measure |
|---|---|
| The integration approves its own request, or one key approves another's | the approver must be a person (`users.kind = 'person'`) and never the integration that asked, checked in the handler and by the trigger `approval_requests_guard`; keys never hold `approvals` (`forbidden_for_keys`) and version 1 has no decision route |
| The approver approves what he could not do himself | approving needs `approvals:approve` and the permission of the request's operation |
| The approval widens the integration's rights | the request runs as the integration with its key's grant read again at that moment (a revoked key, an inactive integration or a lost right make it fail with the route's answer), never with the approver's rights |
| The body is changed between approval and run | body, hash, method, path and summary are immutable (trigger); the hash is checked again before the run |
| It runs twice | the decision takes a row lock (two approvers: one runs, the other gets 409); forward-only status changes; replays with the same Idempotency-Key give the same request |
| A waiting request stays usable forever | it expires (7 days by default, 1 to 30); a revoked key or an inactive integration cancels it |
| The trail is lost | every request, decision, run, expiry, cancellation and policy change is in the audit log; requests are never deleted, and the down migration keeps the audit rows |

## Upgrading to this version

| Step | Why |
|---|---|
| Behind a reverse proxy, set `[security] trusted_proxies` to the proxy's address or network (and `client_ip_header` if it sets `X-Real-IP` only). With `compose.yml`: copy `[security]` from `backend/config/docker-default.toml.example` into `docker-default.toml`, then `docker compose down` and `docker compose up -d` once, so the network `obvia` gets its fixed subnet | without it every client shares the proxy's address and its rate limits; the server logs a warning once when it sees forwarded headers from an untrusted address |
| Set `[secrets] key` and `key_id`, restart, run `obvia_cli secrets rotate` | seals the company database passwords that the earlier version stored in plain text |
| `rate_limits.login_failures_per_account` now counts all addresses together (default 50); the per-address count is `login_failures_per_account_and_ip` (default 10) | a value set before for the per-account limit now means the account-wide one |
| The migration `20261224180000_sessions_revoked_at` adds one column to `users`; the server runs it at start | the end of all sessions at a password reset |
| The migrations `20261228090000` to `20261228120000` (company databases) add the integration tables and triggers; the server runs them at start. Optional `[integrations]` section (`integrations.md`, "Configuration") | the integration API; nothing changes for a company that sets up no integration |
| After a new `[secrets]` key: run `obvia_cli secrets rotate` again | since this version it also reseals the webhook secrets and Odoo API keys in the company databases |
| The migrations `20270101090000_retention` and `20270101100000_inventory_lock_first` (company databases) add triggers only; the server runs them at start | TRUNCATE of kept data is refused; two stock movements of one product no longer deadlock |
| Several server processes on one database: give them the same `export_dir` and `upload_dir` (a shared volume) | the jobs take a lock per job and company, so any process may run a job; the files they write must be readable by the others |
| The migration `20270101110000_company_deleted_no_database` (main database) widens the audit event check; the server runs it at start. A company whose database is gone: `obvia_cli access delete-company-without-database --tenant <id>` (`integrity.md`, "Retention") | the instance admin can delete a company whose database no longer exists; the delete is audited |
| Deleting a company within the legal retention period of its country is refused (409) | decision 35 (approved by the owner, 26 Dec 2026) in `country-pack.md` |
| The migration `20270103090000_approvals` (company databases) adds the approval tables and triggers and the app Goedkeuringen (active); the server runs it at start | invoice finalizing and purchase order confirmation by an API key or MCP now wait for a person (`approvals.md`); switch the app off, or untick them in Settings > Integraties, to keep the old behaviour |
