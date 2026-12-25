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

# Clean release builds of the server, one profile after the other, by the
# method of ADR 0017 (docs/build-profiles.md): each from an empty target
# directory, `cargo build --release -p obvia-app <features>`, the wall time
# and the size of obvia_server and obvia_cli. One JSON line per profile.
#
#   testing/builds/build_profiles.sh <label> [profile ...]   # from backend/
#
# Profiles: full, core, be, be-intervat, purchase-orders (default: all).
# The dependencies are fetched first, so downloads are not timed. The
# target directory is $BUILD_PROFILES_TARGET (default: a temporary one)
# and is removed after every build.

set -euo pipefail
cd "$(dirname "$0")/../.."

label=${1:?usage: build_profiles.sh <label> [profile ...]}
shift
profiles=("$@")
[[ ${#profiles[@]} -gt 0 ]] || profiles=(full core be be-intervat purchase-orders)
target=${BUILD_PROFILES_TARGET:-$(mktemp -d)}

flags() {
  case $1 in
    full) echo "" ;;
    core) echo "--no-default-features" ;;
    be) echo "--no-default-features --features be" ;;
    be-intervat) echo "--no-default-features --features be,be-intervat" ;;
    purchase-orders) echo "--no-default-features --features purchase-orders" ;;
    *) echo "unknown profile $1" >&2; exit 2 ;;
  esac
}

for profile in "${profiles[@]}"; do flags "$profile" >/dev/null; done
cargo fetch --locked -q
for profile in "${profiles[@]}"; do
  rm -rf "$target"
  start=$(date +%s.%N)
  # shellcheck disable=SC2046 # the flags are words
  CARGO_TARGET_DIR="$target" cargo build --release --locked -q -p obvia-app $(flags "$profile")
  end=$(date +%s.%N)
  server=$(stat -c %s "$target/release/obvia_server")
  cli=$(stat -c %s "$target/release/obvia_cli")
  printf '{"label":"%s","profile":"%s","seconds":%.0f,"server_bytes":%s,"cli_bytes":%s}\n' \
    "$label" "$profile" "$(awk "BEGIN { print $end - $start }")" "$server" "$cli"
done
rm -rf "$target"
