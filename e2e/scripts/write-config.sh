#!/usr/bin/env bash
# Writes the server configuration of the E2E run (docs/ci.md, "E2E") to
# $E2E_RUN_DIR/config/default.toml. The server is started from that
# directory. Every value comes from the environment; nothing is secret
# (a scratch database and made-up keys).
#
#   E2E_PG_HOST, E2E_PG_PORT, E2E_PG_USER, E2E_PG_PASSWORD: a PostgreSQL 18
#     server where the user may create databases and roles
#   E2E_MAIN_DB: the main database to create (dropped first)
#   E2E_RUN_DIR: where config/ and logs/ go
#   E2E_BACKEND_PORT: the server port (default 4000)
set -euo pipefail
: "${E2E_PG_HOST:?}" "${E2E_PG_PORT:?}" "${E2E_PG_USER:?}" "${E2E_PG_PASSWORD:?}"
: "${E2E_MAIN_DB:?}" "${E2E_RUN_DIR:?}"
PORT=${E2E_BACKEND_PORT:-4000}
mkdir -p "$E2E_RUN_DIR/config" "$E2E_RUN_DIR/logs"
# The server finds the PDF templates relative to its working directory.
ln -sfn "$(cd "$(dirname "$0")/../../backend" && pwd)/templates" "$E2E_RUN_DIR/templates"
key() { head -c 32 /dev/urandom | base64; }
umask 077
cat > "$E2E_RUN_DIR/config/default.toml" <<TOML
[server]
bind_address = "127.0.0.1"
bind_port = $PORT
public_base_url = "http://127.0.0.1:5183"
environment = "test"
log_level = "info"
log_directory = "$E2E_RUN_DIR/logs"

[main_database]
host = "$E2E_PG_HOST"
port = $E2E_PG_PORT
username = "$E2E_PG_USER"
password = "$E2E_PG_PASSWORD"
database = "$E2E_MAIN_DB"
pool_size = 5

[auth]
jwt_secret = "$(key)"
jwt_key_id = "e2e"
jwt_issuer = "obvia"
jwt_audience = "obvia_users"
access_token_expiration_mins = 15
refresh_token_expiration_mins = 480
two_factor_key = "$(key)"
# The trial setting: a new company administrator works a day before setting up
# the second factor.
two_factor_grace_hours = 24

[mail]
mail_enabled = false
smtp_host = "localhost"
smtp_user = "e2e"
smtp_passwd = "e2e"
default_from = "noreply@example.com"
default_from_name = "Obvia E2E"
default_notification_email = "ops@example.com"

[secrets]
key_id = "e2e"
key = "$(key)"

[security]
trusted_proxies = ["127.0.0.1/32"]

# The suite logs in several times from one address within a minute.
[security.rate_limits]
auth_requests_per_ip_per_minute = 600

# The webhook step sends to a receiver on 127.0.0.1 over http, and waits
# for the delivery job (docs/integrations.md).
[integrations]
allow_local_webhooks = true
webhook_interval_secs = 1
TOML
PGPASSWORD="$E2E_PG_PASSWORD" psql -X -q -h "$E2E_PG_HOST" -p "$E2E_PG_PORT" -U "$E2E_PG_USER" -d postgres \
  -c "DROP DATABASE IF EXISTS $E2E_MAIN_DB WITH (FORCE)" -c "CREATE DATABASE $E2E_MAIN_DB"
echo "config written to $E2E_RUN_DIR/config/default.toml"
