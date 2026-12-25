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

# The baseline of the check against breaking changes of /api/v1 (ADR 0018,
# issue #10 part 1): the snapshot of the previous contract.
#
#   pull request      the base commit of the pull request
#   push to main      the commit before the push (github.event.before)
#   push elsewhere    the merge base with origin/main
#
# The commit is fetched when it is not there. When the baseline has no
# snapshot yet, the first snapshot is allowed only with the explicit file
# backend/testing/openapi-v1.bootstrap (it names why); once a baseline
# exists, that file must go, and a baseline that cannot be read fails.
#
#   EVENT=pull_request BASE_SHA=... REF_NAME=... BEFORE_SHA=... \
#     backend/testing/builds/v1_baseline.sh <out file>
#   backend/testing/builds/v1_baseline.sh --self-test
#
# It writes the baseline snapshot to <out file>, or leaves it absent for a
# bootstrap. The self-test makes a repository with a snapshot that has one
# operation more than this commit's (as if this commit removed it and
# rewrote its snapshot), resolves the baseline as a pull request and as a
# push to main, and checks that the Rust check refuses both.

set -euo pipefail

SNAPSHOT=backend/testing/openapi-v1.json
BOOTSTRAP=backend/testing/openapi-v1.bootstrap
ZERO=0000000000000000000000000000000000000000

# resolve <repo> <out>: the baseline of the event in <repo>.
resolve() {
  local repo=$1 out=$2 base
  case "${EVENT:?EVENT is pull_request or push}" in
    pull_request)
      base=${BASE_SHA:?BASE_SHA is needed for a pull request}
      ;;
    push)
      if [ "${REF_NAME:-}" = main ] && [ -n "${BEFORE_SHA:-}" ] && [ "$BEFORE_SHA" != "$ZERO" ]; then
        base=$BEFORE_SHA
      else
        git -C "$repo" fetch --no-tags --quiet origin main 2>/dev/null || true
        base=$(git -C "$repo" merge-base HEAD origin/main) || {
          echo "no merge base with origin/main: the baseline cannot be found" >&2
          return 1
        }
      fi
      ;;
    *)
      echo "unknown event $EVENT" >&2
      return 1
      ;;
  esac
  if ! git -C "$repo" cat-file -e "$base^{commit}" 2>/dev/null; then
    git -C "$repo" fetch --no-tags --quiet --depth=1 origin "$base" || {
      echo "the baseline commit $base cannot be fetched" >&2
      return 1
    }
  fi
  rm -f "$out"
  if git -C "$repo" cat-file -e "$base:$SNAPSHOT" 2>/dev/null; then
    if [ -e "$repo/$BOOTSTRAP" ]; then
      echo "the baseline $base has a snapshot of /api/v1: remove $BOOTSTRAP" >&2
      return 1
    fi
    git -C "$repo" show "$base:$SNAPSHOT" > "$out" || {
      echo "the snapshot of the baseline $base cannot be read" >&2
      return 1
    }
    echo "baseline of /api/v1: $base ($EVENT)"
  elif [ -e "$repo/$BOOTSTRAP" ]; then
    echo "first snapshot of /api/v1 ($BOOTSTRAP): no baseline at $base"
  else
    echo "the baseline $base has no snapshot of /api/v1 and $BOOTSTRAP is absent" >&2
    return 1
  fi
}

# check <baseline file>: the Rust check against the generated document.
check() {
  (cd "$(git rev-parse --show-toplevel)/backend" &&
    OBVIA_V1_BASE=$1 cargo test -q -p obvia-app --lib tests::integrations::v1_has_no_breaking_change)
}

self_test() {
  local top tmp a b out
  top=$(git rev-parse --show-toplevel)
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' RETURN
  git -C "$tmp" init -q -b main
  git -C "$tmp" config user.email ci@example.com
  git -C "$tmp" config user.name ci
  mkdir -p "$tmp/backend/testing"
  # A: this commit's snapshot with one operation more.
  python3 - "$top/$SNAPSHOT" "$tmp/$SNAPSHOT" <<'PY'
import json, sys
doc = json.load(open(sys.argv[1]))
doc["paths"]["/api/v1/fixture/removed"] = doc["paths"]["/api/v1/customers/list"]
json.dump(doc, open(sys.argv[2], "w"), indent=2)
PY
  git -C "$tmp" add -A && git -C "$tmp" commit -q -m A
  a=$(git -C "$tmp" rev-parse HEAD)
  # B: the operation removed and the snapshot rewritten in the same commit.
  cp "$top/$SNAPSHOT" "$tmp/$SNAPSHOT"
  git -C "$tmp" commit -q -am B
  b=$(git -C "$tmp" rev-parse HEAD)
  out="$tmp/base.json"
  for event in pull_request push; do
    EVENT=$event BASE_SHA=$a BEFORE_SHA=$a REF_NAME=main resolve "$tmp" "$out" >/dev/null
    cmp -s "$out" <(git -C "$tmp" show "$a:$SNAPSHOT") || {
      echo "self-test: $event did not take the previous contract" >&2
      return 1
    }
    if check "$out" > "$tmp/check.log" 2>&1; then
      echo "self-test: $event accepted a removed operation" >&2
      return 1
    fi
    grep -q "GET /api/v1/fixture/removed: operation removed" "$tmp/check.log" || {
      echo "self-test: $event failed for another reason:" >&2
      tail -20 "$tmp/check.log" >&2
      return 1
    }
    echo "self-test: $event refuses an operation removed with its snapshot rewritten"
  done
  # A baseline without a snapshot needs the bootstrap file.
  git -C "$tmp" rm -q "$SNAPSHOT" && git -C "$tmp" commit -q -m C
  local c
  c=$(git -C "$tmp" rev-parse HEAD)
  if EVENT=pull_request BASE_SHA=$c resolve "$tmp" "$out" 2>/dev/null; then
    echo "self-test: a missing baseline snapshot passed without the bootstrap file" >&2
    return 1
  fi
  mkdir -p "$(dirname "$tmp/$BOOTSTRAP")" && touch "$tmp/$BOOTSTRAP"
  EVENT=pull_request BASE_SHA=$c resolve "$tmp" "$out" >/dev/null
  [ ! -e "$out" ] || { echo "self-test: bootstrap wrote a baseline" >&2; return 1; }
  # With a baseline snapshot, the bootstrap file is refused.
  if EVENT=pull_request BASE_SHA=$b resolve "$tmp" "$out" 2>/dev/null; then
    echo "self-test: the bootstrap file passed although a baseline exists" >&2
    return 1
  fi
  echo "self-test: the bootstrap is explicit and only for the first snapshot"
}

if [ "${1:-}" = --self-test ]; then
  self_test
else
  out=${1:?out file}
  resolve "$(git rev-parse --show-toplevel)" "$out"
  if [ -e "$out" ]; then
    check "$out"
  fi
fi
