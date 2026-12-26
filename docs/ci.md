# Continuous integration

`.github/workflows/ci.yml` runs on every push and on every pull request to
`main`. The jobs run in parallel; each can be run locally with the same
commands.

| Job | What it runs |
|---|---|
| Supply chain | `cargo deny --all-features check` (`backend/deny.toml`), `npm audit --omit=dev` (screens) and `npm audit` (E2E suite), `gitleaks git` over the whole history (`.gitleaks.toml`); `security.md`, "Supply chain" |
| Backend | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (with Typst for the PDF tests; among them the source checks of `integrity.md`: no `f64`/`f32` in money code, no `parseFloat` in the screens (Frontend job)), property tests with 256 to 512 cases (`PROPTEST_CASES` for more); "API v1 against the baseline": the document of `/api/v1` against the snapshot `backend/testing/openapi-v1.json` of the baseline commit, so a commit that rewrites its own snapshot still fails on a breaking change (ADR 0018, `integrations.md`, "Versioning"; below) |
| Reduced builds | ADR 0017: `cargo clippy -p obvia-app --no-default-features` for the core alone, `--features be` and `--features be,be-intervat`; `--features purchase-orders` (purchase orders on the core, without integrations); `cargo test -p obvia-app --lib` in the core build, `--features be` and `--features purchase-orders` (the tests that pin the whole API, such as `permissions.txt` and the API contract, run only in the full build; the pilot `tests::integrations::pilot_matrix` runs in each); "Module crates of the builds": `backend/testing/builds/check_builds.py` (below) |
| Database tests | `backend/testing/db_tests.sh` on a PostgreSQL 18 service container, the restore test included (`backup.md`, "The restore test") |
| Upgrade | `backend/testing/migration/upgrade_test.sh`: databases of an older release with sample data, brought up to this version by the server ("Migration" below) |
| E2E | the Playwright suite in `e2e/` against the debug server, the built frontend (`vite preview`) and a PostgreSQL 18 service container ("E2E" below) |
| Frontend | `npm ci`, `npm run fmt-check`, `npx tsc -b`, `npm run lint`, `npx vitest run`, `npm run build`; "Build with and without purchase orders": with source maps, `scripts/build-size.mjs --with purchase_orders` must find the module's files and texts in the full build and `--without purchase_orders` none in the build with `OBVIA_FEATURES=be` (`build-profiles.md`) |

The workflow `build-profiles.yml` (Actions > Build profiles, by hand, and
when it or its scripts change) measures the full and the reduced builds
before and after a change on one runner: `build-profiles.md`.

Rust and Typst have the versions of `backend/Dockerfile`; Node 24. Cargo and
npm downloads and builds are cached. No secrets are needed. cargo-deny and
gitleaks are release binaries checked against a SHA-256 in the workflow.

## Database tests

The tests that need PostgreSQL are marked `#[ignore]` and read
`OBVIA_TEST_DATABASE_URL` (company database) and
`OBVIA_TEST_MAIN_DATABASE_URL` (main database). `backend/testing/db_tests.sh`
runs all of them, each on its own fresh scratch databases, then the SQL
trigger scripts in `backend/testing/sql/`:

1. it applies the tenant and the main migrations through sqlx, as the server
   does, to two template databases;
2. for every ignored test it creates a company and a main database from
   these templates (an empty company database for the tests that apply the
   migrations themselves), runs the test, and drops both;
3. it runs each SQL script on a fresh copy of the tenant template.

The restore test (`backup::db_tests`, docs/backup.md) also needs `pg_dump`
and `pg_restore` of the server's major version: CI installs the PostgreSQL
18 client and points `OBVIA_PG_BIN_DIR` at it; locally they come from
`PATH` unless `OBVIA_PG_BIN_DIR` is set. It creates its own databases and
login roles named `obvia_scratch_bk_*`, so the user must also be allowed
to create roles.

A new `#[ignore]` test is picked up automatically. Tests that are not
database tests, or need copies of real data, are listed in `SKIP` in the
script; tests that need an empty database in `EMPTY`.

Locally, against the development database (port 5433) or any PostgreSQL
server where the user may create databases:

    OBVIA_TEST_PG_URL=postgres://user:password@127.0.0.1:5433 \
      backend/testing/db_tests.sh

With an argument, only the tests whose name contains it run (and no SQL
scripts), e.g. `backend/testing/db_tests.sh inventory`. The script only
creates and drops databases named `obvia_scratch_<pid>_*` (or
`$OBVIA_TEST_DB_PREFIX*`, which must start with `obvia_scratch_`, to tell
two runs on one server apart); real databases are never touched.

The concurrency tests among them (`integrity.md`, "Concurrency") run two
or more writers at once on one company database: double finalize, gap-free
numbers, allocations against one invoice, stock deliveries and valuation
runs, a VAT closing against a posting, two job runners. The random
allocation test takes `PROPTEST_CASES` steps (60 by default). The full run takes about a minute after the build.

## Migration

`backend/testing/migration/upgrade_test.sh` checks that a company of an
older release survives the upgrade to this version:

1. it takes the migrations of the older release from git (`git archive`;
   default the commit of `v0.37.0-beta`, the last upstream release before
   the fork's own migrations, by commit because a clone of the fork has no
   upstream tags) and applies them through sqlx to a new main database and
   a company database owned by its own login role, as that release did;
2. it loads `main.sql` and `tenant.sql` of the same folder: a member, the
   company (database password in plain text, as the release stored it),
   contacts with addresses, VAT rates, products, a service, stock moved by
   the release's trigger, a worksheet with a task;
3. it starts this version's server on them: the server runs the newer
   migrations, the VAT grid backfill and the roles of the members;
4. through the API the member logs in, opens the company and finds the
   contacts, products, stock and services; every migration of this version
   is recorded in both databases and the server log has no error;
5. it seals the company database password (`obvia_cli secrets rotate`),
   restarts the server and repeats the API checks.

Locally, with a PostgreSQL server where the user may create databases and
roles (it creates and drops only `obvia_mig_main`, `obvia_mig_company` and
the role `obvia_mig_company`; the server listens on `OBVIA_MIG_PORT`,
default 4100):

    OBVIA_TEST_PG_URL=postgres://user:password@127.0.0.1:5433 \
      backend/testing/migration/upgrade_test.sh [revision]

A new fork release should become the starting point: tag it, pass its
commit, and write its sample data in its schema (the files of the older
release stay valid for that release only).

## E2E

`e2e/tests/flow.spec.ts` follows one fictional Belgian company,
"Zonnebloem Proef BV", through its first fiscal year (last year, so every
date is in a closed period by the end): register, confirm the address and
log in; create the company and set it up with the Belgian pack; contacts
and a product; quote, sales order and delivery from stock; the invoice and
its PDF; a CODA statement that pays it by its structured communication; a
purchase invoice and a second, unpaid sales invoice; a SEPA payment run
(the supplier's IBAN trusted by a second person, the financial director,
invited by the owner; the pain.001 file checked); the first reminder
(letter); closing the VAT return of the first quarter (grids and XML);
closing the fiscal year (result 1,300.00, the next year opened); then another program (`integrations.md`): an integration with the
Verkoper role, a webhook to a receiver in the test process and an API key;
a contact created through `/api/v1` twice with one idempotency key (the
second is a replay), a route outside version 1 (404) and one never open
to keys (403); the signed `contact.created` event received and its
signature checked (`allow_local_webhooks` and a delivery job every second
in the E2E configuration); the same key through the MCP server (`mcp.md`):
refused until MCP is on for the integration, then its read tools listed,
`customers_list` called and the write tool refused; last, a CSV of three contacts imported on the
data import screen (`migration.md`): suggested mapping, test, import (two
new, one matched by its VAT number and updated), and the same file again
unchanged.

Where a person would use the screens (registration, company set-up, the
bank statement upload, the reminder letter, closing the VAT return and the
year), the suite uses them; data entry that the screens' own tests cover
goes through the API, so the run stays short (about 20 seconds after the
builds). Two steps go to the database (`e2e/tests/lib/db.ts`): approving
the new account (closed beta) and giving the invitation a known token (mail
is off). Waits are on what the page shows or on the API, never a fixed
sleep. All names, addresses, VAT numbers and IBANs are made up.

The suite runs the full Chromium in headless mode (`channel: "chromium"`,
not the headless shell), so the invoice PDF and the reminder letter open
in the browser's PDF viewer as a user sees them. Every page and popup
reports what the Content-Security-Policy blocks; one violation fails the
step.

The server configuration comes from `e2e/scripts/write-config.sh`
(made-up keys, mail off, two-factor grace of a day, the main database
dropped and created). Locally, from the repository root:

    export E2E_PG_HOST=127.0.0.1 E2E_PG_PORT=5434 E2E_PG_USER=obvia \
      E2E_PG_PASSWORD=obvia E2E_MAIN_DB=obvia_e2e_main E2E_RUN_DIR=/tmp/obvia-e2e
    e2e/scripts/write-config.sh
    (cd backend && cargo build -p obvia-app --bin obvia_server)
    server=$PWD/backend/target/debug/obvia_server
    (cd "$E2E_RUN_DIR" && "$server") &
    (cd frontend && npm run build && OBVIA_API_URL=http://127.0.0.1:4000 \
      npx vite preview --port 5183 --strictPort) &
    (cd e2e && npm ci && npx playwright install chromium && npx playwright test)

`OBVIA_API_URL` points the frontend's `/api` proxy at the E2E server
(default `http://localhost:3000`, the development server). On a failure CI
keeps the Playwright report, the traces and the server log as the artifact
`e2e-report` for a week. A run needs a fresh main database: run
`write-config.sh` again before the next one.

## API v1 against the baseline

`backend/testing/builds/v1_baseline.sh` picks the commit whose snapshot
of `/api/v1` is the contract, fetches it when it is not there (the job
checks out the whole history), and runs
`tests::integrations::v1_has_no_breaking_change` against it.

| Event | Baseline |
|---|---|
| pull request | the base commit of the pull request |
| push to main | the commit before the push (`github.event.before`) |
| push to another branch | the merge base with `origin/main` |

| Baseline | Result |
|---|---|
| has a snapshot | compared; a snapshot that cannot be read fails, and so does the bootstrap file below |
| has no snapshot | fails, unless `backend/testing/openapi-v1.bootstrap` exists: the explicit first snapshot. Remove that file in the first commit after the snapshot is on main |

`--self-test` (run in CI first) builds a repository in which a commit
removes an operation and rewrites its snapshot, and checks that both a
pull request and a push to main refuse it, and the bootstrap rules.

## Module crates of the builds

`backend/testing/builds/check_builds.py` reads the optional module
crates and the features of `obvia-app` from `cargo metadata` (no hand
list), resolves the normal dependencies of each build (`cargo tree`: core,
`be`, `be,be-intervat`, `purchase-orders`, full) and compares by package
id: a build holds exactly the module crates its features enable.
`--self-test` checks that `obvia-integrations` pulled into the core build
is refused. Run both locally from `backend`:

    python3 testing/builds/check_builds.py --self-test
    python3 testing/builds/check_builds.py
