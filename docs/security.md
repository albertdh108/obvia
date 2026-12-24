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
takes it from the connection. Only when the connection comes from an
address in `[security] trusted_proxies` does it read `X-Forwarded-For`
(the last address that is not itself a trusted proxy) and then
`X-Real-IP`. A client that sends these headers itself, directly to the
server, cannot choose its address.

Assumption for a deployment: the server is reached only through the
reverse proxy (Traefik in `compose.yml`, Caddy, nginx), that proxy appends
the client address to `X-Forwarded-For`, and its address (or the Docker
network, e.g. `172.16.0.0/12`) is listed in `trusted_proxies`. Without the
list every client behind the proxy shares the proxy's address, so the
per-address limits apply to all of them together.

Before 24 Dec 2026 the server read both headers from anyone, and without
connection info every request counted as 127.0.0.1.

### Rate limits

| Endpoint | Limit | Where | Configurable |
|---|---|---|---|
| `/api/auth/*` (login, register, password reset, e-mail verification, refresh, logout), `/api/invitations/*`, `/api/users/two_factor/*` | 30 requests per minute per address, then 429 with `Retry-After` | in-process | `rate_limits.auth_requests_per_ip_per_minute` |
| login, per account | 10 failures (unknown address, wrong password, wrong second-factor code) lock the account's logins for 15 minutes; a success clears the count | in-process | `login_failures_per_account`, `login_lockout_minutes` |
| login, per address | 10 failures per hour | account event log (database) | no (code) |
| second factor | 5 wrong codes lock it for 15 minutes | database (`users.mfa_locked_until`) | no |
| password reset, per account | 3 e-mails per hour; more requests get the same answer and send nothing | in-process | `password_resets_per_account_per_hour` |
| password reset, per address | 5 requests per 2 hours, 10 failures per hour | account event log | no |
| new password (reset link), per address | 5 per 2 hours, 10 failures per hour | account event log | no |
| invitations sent | per company and inviter (R4a) | database | no |

The in-process counters live in the server process: they start empty
after a restart and are not shared between several server processes (one
process per instance today). A per-account lock can be used to keep a user
out for 15 minutes by guessing wrong on purpose; the per-address limits and
the short lock keep this small, and an operator sees the `blocked` entries
in the account event log.

Every login, successful or not, is in the account event log
(`account_event_log`: user, address given, outcome, client address, user
agent; for a failure the reason, never the password). An unknown address
costs the same password-hash work as a known one, so the answer time does
not reveal which addresses exist.

### Password hashing

Argon2id, version 19, 19 MiB memory, 2 passes, 1 lane (the `argon2`
crate's default, the OWASP minimum), with a random salt per password. A
test (`password_hashes_use_argon2id_with_the_owasp_parameters`) fails when
a dependency update changes them. Stronger parameters would apply to new
and changed passwords only; existing hashes keep theirs.

### Sessions

| Token | Lifetime (default) | Revocation |
|---|---|---|
| Access token (JWT, `Authorization` header) | 5 minutes, `auth.access_token_expiration_mins` | refused on its next request when issued before `users.sessions_revoked_at`; permissions and membership are read from the database on every request |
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
attributes), images, frames and workers from the site and `blob:` (PDFs
and downloads), and `frame-ancestors 'none'`; further `X-Frame-Options`,
`nosniff`, `no-referrer`, a `Permissions-Policy` without camera,
microphone, location and payment, and HSTS. HSTS is ignored over plain
HTTP; with `includeSubDomains` or preload only after the operator decides.
