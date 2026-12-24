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
