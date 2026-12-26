/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

// The size of a production build of the screens (docs/build-profiles.md).
// Run after `npx vite build --manifest` (and `--sourcemap` for the checks):
//
//     node scripts/build-size.mjs                      # the table
//     node scripts/build-size.mjs --json               # the same as JSON
//     node scripts/build-size.mjs --without purchase_orders
//     node scripts/build-size.mjs --with purchase_orders
//
// The checks read the source files of every chunk from its source map, so
// a file bundled into a shared chunk counts too. `--without <module>`
// fails when a file of components/modules/<module>, or a text of
// src/i18n/locales/<module>, is in the build; `--with <module>` fails
// unless its files and every one of those texts are, which proves the
// search finds what `--without` looks for.

import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const dist = "dist";
const args = process.argv.slice(2);
const manifest = JSON.parse(
    readFileSync(join(dist, ".vite", "manifest.json"), "utf8"),
);

function files(dir) {
    return readdirSync(dir).flatMap((name) => {
        const path = join(dir, name);
        return statSync(path).isDirectory() ? files(path) : [path];
    });
}

const assets = files(join(dist, "assets"));
// What a browser gets: the source maps of a check build do not count.
const shipped = assets.filter((path) => !path.endsWith(".map"));
const size = (path) => statSync(path).size;
const gzip = (path) => gzipSync(readFileSync(path)).length;
const sum = (list, f) => list.reduce((total, path) => total + f(path), 0);
const js = assets.filter((path) => path.endsWith(".js"));
const css = assets.filter((path) => path.endsWith(".css"));

// The JavaScript loaded before the first screen: the entry and its static
// imports.
const initial = new Set();
function load(key) {
    const chunk = manifest[key];
    if (!chunk || initial.has(join(dist, chunk.file))) return;
    initial.add(join(dist, chunk.file));
    for (const next of chunk.imports ?? []) load(next);
}
for (const [key, chunk] of Object.entries(manifest)) {
    if (chunk.isEntry) load(key);
}

// The chunks of the screens of each module.
const modules = {};
for (const [key, chunk] of Object.entries(manifest)) {
    const match = key.match(/components\/modules\/([^/]+)\//);
    if (!match || !chunk.file.endsWith(".js")) continue;
    (modules[match[1]] ??= new Set()).add(join(dist, chunk.file));
}

const result = {
    files: shipped.length,
    bytes: sum(shipped, size),
    js_bytes: sum(js, size),
    js_gzip: sum(js, gzip),
    css_bytes: sum(css, size),
    initial_js_bytes: sum([...initial], size),
    initial_js_gzip: sum([...initial], gzip),
    purchase_orders_chunks: modules.purchase_orders?.size ?? 0,
    purchase_orders_bytes: sum([...(modules.purchase_orders ?? [])], size),
};

/** The source files of the chunks, from their source maps. */
function chunkSources() {
    const maps = assets.filter((path) => path.endsWith(".js.map"));
    if (maps.length === 0) {
        console.error("no source maps: build with --sourcemap for the checks");
        process.exit(2);
    }
    return maps.flatMap(
        (path) => JSON.parse(readFileSync(path, "utf8")).sources,
    );
}

/** The longer texts of a module's language files. */
function moduleTexts(module) {
    const dir = join("src", "i18n", "locales", module);
    return readdirSync(dir).flatMap((name) =>
        [
            ...readFileSync(join(dir, name), "utf8").matchAll(
                /:\s*"([^"\\]{30,})"/g,
            ),
        ].map((match) => match[1]),
    );
}

for (const [flag, wanted] of [
    ["--without", false],
    ["--with", true],
]) {
    const at = args.indexOf(flag);
    if (at < 0) continue;
    const module = args[at + 1];
    const files = [
        ...new Set(
            chunkSources().filter((source) =>
                source.includes(`/components/modules/${module}/`),
            ),
        ),
    ];
    const texts = moduleTexts(module);
    const code = js.map((path) => readFileSync(path, "utf8")).join("\n");
    const found = texts.filter((text) => code.includes(text));
    if (texts.length === 0) {
        console.error(`no texts of ${module} to look for`);
        process.exit(1);
    }
    const ok = wanted
        ? files.length > 0 && found.length === texts.length
        : files.length === 0 && found.length === 0;
    const state = `${files.length} source file(s) of ${module}, ${found.length} of its ${texts.length} texts in the build`;
    if (!ok) {
        console.error(`${flag} ${module} refused: ${state}`);
        process.exit(1);
    }
    console.log(`${flag} ${module}: ${state}`);
}

if (args.includes("--json")) {
    console.log(JSON.stringify(result));
} else {
    for (const [key, value] of Object.entries(result)) {
        console.log(`${key.padEnd(24)} ${value}`);
    }
}
