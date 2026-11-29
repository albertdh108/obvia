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

import { describe, expect, it } from "vitest";

// Every text on screen comes from the language files. Hungarian letters in
// the code (outside comments) mean a text was written in directly.
const sources = import.meta.glob<string>(
    ["/src/**/*.{ts,tsx}", "!/src/**/*.test.{ts,tsx}", "!/src/i18n/locales/**"],
    { query: "?raw", import: "default", eager: true },
);

const HUNGARIAN_LETTERS = /[áéíóöőúüűÁÉÍÓÖŐÚÜŰ]/;

function withoutComments(source: string): string {
    return source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
}

describe("screen texts", () => {
    it("are not written directly in the code", () => {
        const found = Object.entries(sources).flatMap(([file, source]) =>
            withoutComments(source)
                .split("\n")
                // The author's name in the footer is not a translatable text.
                .map((line) => line.replace("Kovács Dávid", ""))
                .filter((line) => HUNGARIAN_LETTERS.test(line))
                .map((line) => `${file}: ${line.trim()}`),
        );
        expect(Object.keys(sources).length).toBeGreaterThan(100);
        expect(found).toEqual([]);
    });
});
