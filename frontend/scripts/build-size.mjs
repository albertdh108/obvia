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
// Run after `npx vite build --manifest`:
//
//     node scripts/build-size.mjs                      # the table
//     node scripts/build-size.mjs --json               # the same as JSON
//     node scripts/build-size.mjs --without purchase_orders
//
// `--without <module>` fails when a file of components/modules/<module>
// or a text of src/i18n/locales/<module> is still in the build.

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
    files: assets.length,
    bytes: sum(assets, size),
    js_bytes: sum(js, size),
    js_gzip: sum(js, gzip),
    css_bytes: sum(css, size),
    initial_js_bytes: sum([...initial], size),
    initial_js_gzip: sum([...initial], gzip),
    purchase_orders_chunks: modules.purchase_orders?.size ?? 0,
    purchase_orders_bytes: sum([...(modules.purchase_orders ?? [])], size),
};

const without = args.indexOf("--without");
if (without >= 0) {
    const module = args[without + 1];
    const problems = [];
    if (modules[module]) {
        problems.push(`${modules[module].size} chunk(s) of ${module}`);
    }
    // Longer texts of the module's language files: none may be in the JS.
    const texts = readdirSync(join("src", "i18n", "locales", module)).flatMap(
        (name) =>
            [
                ...readFileSync(
                    join("src", "i18n", "locales", module, name),
                    "utf8",
                ).matchAll(/:\s*"([^"\\]{30,})"/g),
            ].map((match) => match[1]),
    );
    const code = js.map((path) => readFileSync(path, "utf8")).join("\n");
    const found = texts.filter((text) => code.includes(text));
    if (texts.length === 0) problems.push(`no texts of ${module} to look for`);
    if (found.length > 0) {
        problems.push(`${found.length} of ${texts.length} texts of ${module}`);
    }
    if (problems.length > 0) {
        console.error(`still in the build: ${problems.join(", ")}`);
        process.exit(1);
    }
    console.log(
        `${module}: no chunk and none of its ${texts.length} texts in the build`,
    );
}

if (args.includes("--json")) {
    console.log(JSON.stringify(result));
} else {
    for (const [key, value] of Object.entries(result)) {
        console.log(`${key.padEnd(24)} ${value}`);
    }
}
