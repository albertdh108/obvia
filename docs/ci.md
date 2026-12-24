# Continuous integration

`.github/workflows/ci.yml` runs on every push and on every pull request to
`main`. The jobs run in parallel; each can be run locally with the same
commands.

| Job | What it runs |
|---|---|
| Supply chain | `cargo deny --all-features check` (`backend/deny.toml`), `npm audit --omit=dev`, `gitleaks git` over the whole history (`.gitleaks.toml`); `security.md`, "Supply chain" |
| Backend | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (with Typst for the PDF tests) |
| Reduced builds | ADR 0017: `cargo clippy -p obvia-app --no-default-features` for the core alone, `--features be` and `--features be,be-intervat`; `cargo test -p obvia-app --lib --no-default-features --features be` (the tests that pin the whole API, such as `permissions.txt` and the API contract, run only in the full build); the reduced builds hold no module crate |
| Database tests | `backend/testing/db_tests.sh` on a PostgreSQL 18 service container |
| Frontend | `npm ci`, `npm run fmt-check`, `npx tsc -b`, `npm run lint`, `npx vitest run`, `npm run build` |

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
creates and drops databases named `obvia_scratch_<pid>_*`; real databases
are never touched. The full run takes about a minute after the build.
