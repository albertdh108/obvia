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

# The upgrade test (docs/ci.md, "Migration"): a main and a company database
# as an older release left them, with sample data, brought up to this
# version by the server itself, then used through the API.
#
#   OBVIA_TEST_PG_URL=postgres://user:password@127.0.0.1:5433 \
#     backend/testing/migration/upgrade_test.sh [revision]
#
# 1. The migrations of the revision (default: the commit of v0.37.0-beta,
#    the last upstream release before the fork's own migrations; by commit
#    because a clone of the fork has no upstream tags), from git, applied
#    through sqlx as that release's server applied them.
# 2. The sample data of main.sql and tenant.sql (the schema of that tag).
# 3. This version's server starts on the databases: it runs the newer
#    migrations, the VAT grid backfill and the roles of the members.
# 4. Through the API: the member logs in, works in the company, finds the
#    contacts, products and stock of before.
# 5. The company database password, plain in that release, is sealed
#    (obvia_cli secrets rotate); the server still opens the company.
#
# The user of OBVIA_TEST_PG_URL creates and drops the databases
# obvia_mig_main and obvia_mig_company and the role obvia_mig_company, and
# nothing else. The server listens on OBVIA_MIG_PORT (default 4100).

set -euo pipefail

: "${OBVIA_TEST_PG_URL:?set OBVIA_TEST_PG_URL=postgres://user:password@host:port}"
BASE=${OBVIA_TEST_PG_URL%/}
# v0.37.0-beta
TAG=${1:-84f1113991e07facaa4f79892c398929e4987e17}
PORT=${OBVIA_MIG_PORT:-4100}
cd "$(dirname "$0")/../.."
BACKEND=$PWD
SAMPLES=$BACKEND/testing/migration
MAIN_DB=obvia_mig_main
COMPANY_DB=obvia_mig_company
COMPANY_ROLE=obvia_mig_company
# Made up for this scratch database.
COMPANY_PASSWORD=mig-company-password-0001
WORK=$(mktemp -d)
SERVER_PID=

# Host, port, user and password of OBVIA_TEST_PG_URL.
read -r PG_HOST PG_PORT PG_USER PG_PASSWORD < <(python3 -c '
import sys, urllib.parse
u = urllib.parse.urlsplit(sys.argv[1])
print(u.hostname, u.port or 5432, urllib.parse.unquote(u.username or ""),
      urllib.parse.unquote(u.password or ""))' "$BASE")

pg() { PGOPTIONS="-c client_min_messages=warning" psql -X -q -v ON_ERROR_STOP=1 "$@"; }
sql() { pg "$BASE/postgres" -c "$1" >/dev/null; }
cleanup() {
  [[ -n $SERVER_PID ]] && kill "$SERVER_PID" 2>/dev/null && wait "$SERVER_PID" 2>/dev/null
  sql "DROP DATABASE IF EXISTS $COMPANY_DB WITH (FORCE)" || true
  sql "DROP DATABASE IF EXISTS $MAIN_DB WITH (FORCE)" || true
  sql "DROP ROLE IF EXISTS $COMPANY_ROLE" || true
  rm -rf "$WORK"
}
trap cleanup EXIT

echo "== build"
cargo build -q -p obvia-app --bin obvia_server --bin obvia_cli
cargo test -q -p obvia --lib --no-run

echo "== databases of ${TAG:0:12}"
git -C "$BACKEND/.." archive "$TAG" backend/migrations | tar -x -C "$WORK"
sql "DROP DATABASE IF EXISTS $COMPANY_DB WITH (FORCE)"
sql "DROP DATABASE IF EXISTS $MAIN_DB WITH (FORCE)"
sql "DROP ROLE IF EXISTS $COMPANY_ROLE"
sql "CREATE ROLE $COMPANY_ROLE LOGIN PASSWORD '$COMPANY_PASSWORD'"
sql "CREATE DATABASE $MAIN_DB"
sql "CREATE DATABASE $COMPANY_DB OWNER $COMPANY_ROLE"
old_migrations() {
  OBVIA_TEST_DATABASE_URL=$1 OBVIA_TEST_OLD_MIGRATIONS=$2 \
    cargo test -q -p obvia --lib \
    common::database::migration_versions::old_release_migrations_on_a_database \
    -- --ignored --exact >/dev/null
}
old_migrations "$BASE/$MAIN_DB" "$WORK/backend/migrations/main"
# The company database as the release made it: owned by its own role.
COMPANY_URL="postgres://$COMPANY_ROLE:$COMPANY_PASSWORD@$PG_HOST:$PG_PORT/$COMPANY_DB"
old_migrations "$COMPANY_URL" "$WORK/backend/migrations/tenant"

echo "== sample data"
pg "$BASE/$MAIN_DB" -f "$SAMPLES/main.sql" -v db_host="$PG_HOST" -v db_port="$PG_PORT" \
  -v tenant_db="$COMPANY_DB" -v tenant_user="$COMPANY_ROLE" \
  -v tenant_password="$COMPANY_PASSWORD"
pg "$COMPANY_URL" -f "$SAMPLES/tenant.sql"

echo "== this version's server on them"
key() { head -c 32 /dev/urandom | base64; }
mkdir -p "$WORK/run/config" "$WORK/run/logs"
ln -s "$BACKEND/templates" "$WORK/run/templates"
cat > "$WORK/run/config/default.toml" <<TOML
[server]
bind_address = "127.0.0.1"
bind_port = $PORT
public_base_url = "http://127.0.0.1:$PORT"
environment = "test"
log_level = "info"
log_directory = "$WORK/run/logs"

[main_database]
host = "$PG_HOST"
port = $PG_PORT
username = "$PG_USER"
password = "$PG_PASSWORD"
database = "$MAIN_DB"
pool_size = 5

[auth]
jwt_secret = "$(key)"
jwt_issuer = "obvia"
jwt_audience = "obvia_users"
access_token_expiration_mins = 15
refresh_token_expiration_mins = 480
two_factor_key = "$(key)"
two_factor_grace_hours = 24

[mail]
mail_enabled = false
smtp_host = "localhost"
smtp_user = "mig"
smtp_passwd = "mig"
default_from = "noreply@example.com"
default_from_name = "Obvia migration test"
default_notification_email = "ops@example.com"

[secrets]
key_id = "mig"
key = "$(key)"
TOML

start_server() {
  (cd "$WORK/run" && exec "$BACKEND/target/debug/obvia_server" >>"$WORK/run/server.log" 2>&1) &
  SERVER_PID=$!
  for _ in $(seq 120); do
    # Any answer: the server listens (it migrates before it listens).
    if [[ $(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/api/auth/login") != 000 ]]; then
      return 0
    fi
    if ! kill -0 "$SERVER_PID" 2>/dev/null; then
      echo "the server stopped:"; tail -50 "$WORK/run/server.log"; exit 1
    fi
    sleep 1
  done
  echo "the server did not start:"; tail -50 "$WORK/run/server.log"; exit 1
}
stop_server() {
  kill "$SERVER_PID" && wait "$SERVER_PID" 2>/dev/null || true
  SERVER_PID=
}

# The checks through the API, in Python (the runner has it; no packages).
api_checks() {
  python3 - "$PORT" <<'PY'
import json, sys, urllib.request
base = f"http://127.0.0.1:{sys.argv[1]}/api"
token = None
def call(method, path, body=None):
    headers = {"Accept-Language": "en", "Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(base + path, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read())["data"]
    except urllib.error.HTTPError as e:
        sys.exit(f"{method} {path}: {e.code} {e.read()[:500]!r}")
token = call("POST", "/auth/login",
             {"email": "mia.claes@example.com", "password": "Proef-Wachtwoord-2027!"})["token"]
tenants = call("GET", "/tenants/list")
assert [t["name"] for t in tenants] == ["Klaproos Proef BV"], tenants
token = call("POST", "/tenants/activate", {"uuid": tenants[0]["id"]})["token"]
customers = sorted(c["name"] for c in call("GET", "/customers/list"))
assert customers == ["Klant Lelie NV", "Sofie Wouters"], customers
products = sorted(p["name"] for p in call("GET", "/products/list"))
assert products == ["Fietslamp LED", "Fietsslot"], products
stock = sorted(str(i["quantity_on_hand"]) for i in call("GET", "/inventory/list"))
assert [float(q) for q in stock] == [10.0, 25.0], stock
services = [s["name"] for s in call("GET", "/services/list")]
assert services == ["Herstelling"], services
print("API: login, company, contacts, products, stock and services as before")
PY
}

start_server
api_checks

echo "== migrations applied"
expect() {
  local db=$1 dir=$2
  local want got
  want=$(ls "$BACKEND/migrations/$dir" | sed -n 's/^\([0-9]*\)_.*\.up\.sql$/\1/p' | sort -u | wc -l)
  got=$(pg "$db" -At -c "SELECT count(*) FROM _sqlx_migrations WHERE success")
  echo "$dir: $got of $want"
  [[ $got -eq $want ]]
}
expect "$BASE/$MAIN_DB" main
expect "$BASE/$COMPANY_DB" tenant
if grep -a 'ERROR' "$WORK/run/server.log"; then
  echo "errors in the server log"; exit 1
fi

echo "== the company database password sealed"
stop_server
(cd "$WORK/run" && "$BACKEND/target/debug/obvia_cli" secrets rotate) | tee "$WORK/rotate.txt"
grep -q '0 plain, 1 sealed with the current key' "$WORK/rotate.txt"
start_server
api_checks

echo
echo "upgrade from ${TAG:0:12}: passed"
