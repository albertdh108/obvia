#!/usr/bin/env bash
# This file is part of the Obvia ERP.
#
# Copyright (C) 2026 Albert D'Haen
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published
# by the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.

# The database tests: every #[ignore] test that needs PostgreSQL, each on
# fresh scratch databases, then the SQL trigger scripts in testing/sql/.
# CI runs exactly this (docs/ci.md).
#
#   OBVIA_TEST_PG_URL=postgres://user:password@127.0.0.1:5433 \
#     backend/testing/db_tests.sh [filter]
#
# OBVIA_TEST_PG_URL names a PostgreSQL server, without a database; the user
# must be allowed to create databases (and roles, for the restore test,
# which also needs pg_dump/pg_restore of the server's major version from
# PATH or OBVIA_PG_BIN_DIR). The script only creates and drops databases
# named obvia_scratch_<pid>_*, the restore test databases and roles named
# obvia_scratch_bk_*, never anything else. An optional
# filter runs only the tests whose name contains it (and no SQL scripts).
#
# How it works: the tenant and main migrations are applied once through
# sqlx, as the server applies them, to two template databases; every test
# then gets its own copies (CREATE DATABASE ... TEMPLATE), so it starts from
# "all migrations and nothing else". Tests that apply the migrations
# themselves get an empty database instead.

set -euo pipefail

: "${OBVIA_TEST_PG_URL:?set OBVIA_TEST_PG_URL=postgres://user:password@host:port}"
BASE=${OBVIA_TEST_PG_URL%/}
FILTER=${1:-}
cd "$(dirname "$0")/.."

# Not database tests, or not on scratch databases.
SKIP=(
  # needs copies of a real company and main database (see its doc comment)
  access::db_tests::access_on_copies_of_a_company
  # writes Peppol fixtures to a directory; a generator, not a test
  tenant::peppol::tests::write_fixtures
  # the start of the upgrade test of the migration job (ci.yml), which
  # brings the migrations of an older release
  common::database::migration_versions::old_release_migrations_on_a_database
  # upstream test, ignored because it fails (query parser, no database)
  common::query_parser::tests::test_filtering_can_handle_strangely_placed_pipes
)
# Tests that apply migrations themselves: an empty database.
EMPTY=(
  common::database::migration_versions::tenant_migrations_on_a_database
  common::database::migration_versions::main_migrations_on_a_database
  tenant::vat_returns::tests::vat_return_country_migration_on_a_database
)

# OBVIA_TEST_DB_PREFIX: another prefix for the scratch databases (it must
# start with obvia_scratch_), e.g. to tell two runs on one server apart.
PREFIX="${OBVIA_TEST_DB_PREFIX:-obvia_scratch_$$}"
[[ $PREFIX == obvia_scratch_* ]] || { echo "OBVIA_TEST_DB_PREFIX must start with obvia_scratch_" >&2; exit 1; }
TENANT_TEMPLATE="${PREFIX}_tpl_tenant"
MAIN_TEMPLATE="${PREFIX}_tpl_main"

# psql without the NOTICE lines (the SQL scripts print one per check).
pg() { PGOPTIONS="-c client_min_messages=warning" psql -X "$@"; }
sql() { pg "$BASE/postgres" -q -v ON_ERROR_STOP=1 -c "$1" >/dev/null; }
create() { sql "DROP DATABASE IF EXISTS $1" && sql "CREATE DATABASE $1${2:+ TEMPLATE $2}"; }
drop() { sql "DROP DATABASE IF EXISTS $1 WITH (FORCE)"; }
cleanup() {
  for db in $(pg "$BASE/postgres" -At -c \
    "SELECT datname FROM pg_database WHERE datname LIKE '${PREFIX}\\_%'"); do
    drop "$db" || true
  done
}
trap cleanup EXIT

contains() {
  local x=$1
  shift
  for y in "$@"; do [[ $x == "$y" ]] && return 0; done
  return 1
}

# One test on its own: OBVIA_TEST_DATABASE_URL is the company database,
# OBVIA_TEST_MAIN_DATABASE_URL the main database.
run_test() {
  local name=$1 company=$2 main=${3:-}
  OBVIA_TEST_DATABASE_URL="$BASE/$company" \
    OBVIA_TEST_MAIN_DATABASE_URL="${main:+$BASE/$main}" \
    cargo test -q --workspace --lib "$name" -- --ignored --exact
}

echo "== build"
cargo test --workspace --lib --no-run -q

echo "== templates (migrations through sqlx)"
create "$TENANT_TEMPLATE"
run_test common::database::migration_versions::tenant_migrations_on_a_database "$TENANT_TEMPLATE" >/dev/null
create "$MAIN_TEMPLATE"
run_test common::database::migration_versions::main_migrations_on_a_database "$MAIN_TEMPLATE" >/dev/null

mapfile -t TESTS < <(cargo test -q --workspace --lib -- --ignored --list --format terse 2>/dev/null |
  sed -n 's/: test$//p' | sort)

failed=()
passed=0
for t in "${TESTS[@]}"; do
  contains "$t" "${SKIP[@]}" && continue
  [[ -n $FILTER && $t != *"$FILTER"* ]] && continue
  company="${PREFIX}_company"
  main="${PREFIX}_main"
  if contains "$t" "${EMPTY[@]}"; then
    create "$company"
  else
    create "$company" "$TENANT_TEMPLATE"
  fi
  create "$main" "$MAIN_TEMPLATE"
  echo "== $t"
  if run_test "$t" "$company" "$main"; then
    passed=$((passed + 1))
  else
    failed+=("$t")
  fi
  drop "$company"
  drop "$main"
done

if [[ -z $FILTER ]]; then
  for s in testing/sql/*.sql; do
    db="${PREFIX}_sql"
    create "$db" "$TENANT_TEMPLATE"
    echo "== $s"
    if pg "$BASE/$db" -q -v ON_ERROR_STOP=1 -f "$s" >/dev/null; then
      passed=$((passed + 1))
    else
      failed+=("$s")
    fi
    drop "$db"
  done
fi

echo
echo "passed: $passed, failed: ${#failed[@]}"
for f in "${failed[@]}"; do echo "  FAILED: $f"; done
[[ ${#failed[@]} -eq 0 ]]
