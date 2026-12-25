#!/usr/bin/env python3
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

"""The module crates of each build (ADR 0017, issue #10 part 1).

The optional workspace dependencies of obvia-app and its features come from
`cargo metadata` (its Cargo.toml), not from a list kept by hand. For every
build the crates the features enable are compared, by package id, with the
normal dependencies Cargo resolves for that build (`cargo tree`): a module
crate that is in a build without its feature (pulled in by another crate),
or missing although its feature is on, fails.

    python3 testing/builds/check_builds.py            # run from backend/
    python3 testing/builds/check_builds.py --self-test

The self-test feeds a resolved tree in which obvia-integrations is in the
core build, and checks that the comparison refuses it.
"""

import json
import subprocess
import sys

APP = "obvia-app"

# The builds CI checks: the core alone, Belgian accounting with and without
# Intervat, purchase orders alone on the core (orders without integrations),
# and the full build (the default features).
BUILDS = ["", "be", "be,be-intervat", "purchase-orders", None]


def metadata():
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(out)


def app_manifest(meta):
    """The optional workspace dependencies of obvia-app (name -> package
    id), its features, and the ids of the workspace packages by
    (name, version, directory)."""
    packages = {p["name"]: p for p in meta["packages"]}
    app = packages[APP]
    optional = {}
    for dep in app["dependencies"]:
        if dep.get("optional") and dep.get("path") and dep.get("kind") in (None, "normal"):
            optional[dep["name"]] = packages[dep["name"]]["id"]
    ids = {}
    for p in meta["packages"]:
        directory = p["manifest_path"].rsplit("/", 1)[0]
        ids[(p["name"], p["version"], directory)] = p["id"]
    return optional, app["features"], ids


def enabled(features, selected):
    """The optional dependencies the selected features turn on, through
    the feature graph (`dep:x`, `x/feature`, other features)."""
    seen, deps, todo = set(), set(), list(selected)
    while todo:
        f = todo.pop()
        if f in seen:
            continue
        seen.add(f)
        for item in features.get(f, []):
            if item.startswith("dep:"):
                deps.add(item[4:])
            elif "/" in item:
                name = item.split("/", 1)[0].rstrip("?")
                if not item.split("/", 1)[0].endswith("?"):
                    deps.add(name)
                todo.append(name)
            else:
                todo.append(item)
    return deps


def selected_features(features, build):
    return ["default"] if build is None else [f for f in build.split(",") if f]


def resolved(build):
    """The `cargo tree` lines of the normal dependencies of a build."""
    args = ["cargo", "tree", "-p", APP, "-e", "normal", "--prefix", "none", "--format", "{p}"]
    if build is not None:
        args.append("--no-default-features")
        if build:
            args += ["--features", build]
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout


def ids_in_tree(tree, ids):
    """The package ids of the workspace packages in a tree."""
    found = set()
    for line in tree.splitlines():
        parts = line.replace(" (*)", "").split(" ", 2)
        if len(parts) < 3 or not parts[2].startswith("("):
            continue
        name, version, directory = parts[0], parts[1].lstrip("v"), parts[2].strip("()")
        if (name, version, directory) in ids:
            found.add(ids[(name, version, directory)])
    return found


def compare(build, optional, features, tree_ids):
    """The problems of one build: optional crates present without their
    feature, or absent although enabled."""
    want = enabled(features, selected_features(features, build))
    problems = []
    label = "full" if build is None else (build or "core")
    for name, pid in sorted(optional.items()):
        present = pid in tree_ids
        if present and name not in want:
            problems.append(f"{label}: {name} is in the build without its feature")
        if not present and name in want:
            problems.append(f"{label}: {name} is enabled but not in the build")
    return problems


def self_test(optional, features, ids):
    core_ids = {pid for key, pid in ids.items() if key[0] == "obvia"}
    assert compare("", optional, features, core_ids) == [], "the bare core must pass"
    pulled = core_ids | {optional["obvia-integrations"]}
    problems = compare("", optional, features, pulled)
    assert problems == ["core: obvia-integrations is in the build without its feature"], problems
    # Purchase orders bring stock valuation by their feature: fine.
    po = core_ids | {optional["obvia-purchase-orders"], optional["obvia-stock-valuation"]}
    assert compare("purchase-orders", optional, features, po) == []
    missing = compare("purchase-orders", optional, features, core_ids)
    assert len(missing) == 2, missing
    print("self-test: a module crate pulled into the core build is refused")


def main():
    meta = metadata()
    optional, features, ids = app_manifest(meta)
    if not optional:
        sys.exit("no optional workspace dependency found in obvia-app")
    if "--self-test" in sys.argv:
        self_test(optional, features, ids)
        return
    problems = []
    for build in BUILDS:
        tree_ids = ids_in_tree(resolved(build), ids)
        found = compare(build, optional, features, tree_ids)
        problems += found
        label = "full" if build is None else (build or "core")
        names = sorted(n for n, pid in optional.items() if pid in tree_ids)
        print(f"{label}: {', '.join(names) or 'no module crate'}")
    print(f"optional crates of {APP} (from its Cargo.toml): {', '.join(sorted(optional))}")
    if problems:
        sys.exit("\n".join(problems))


if __name__ == "__main__":
    main()
