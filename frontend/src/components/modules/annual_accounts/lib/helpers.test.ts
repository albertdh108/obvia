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
import { cellKey, listLabel, splitValues } from "./helpers";

describe("annual account helpers", () => {
    it("labels a list item in the interface language", () => {
        const item = {
            code: "m610",
            label: { nl: "Besloten vennootschap", en: "Private company" },
        };
        expect(listLabel(item, "nl")).toBe("Besloten vennootschap");
        expect(listLabel(item, "hu")).toBe("Private company");
        expect(listLabel(item, "fr")).toBe("Private company");
        expect(listLabel({ code: "m1", label: {} }, "nl")).toBe("m1");
    });

    it("splits the rubrics typed in per year", () => {
        expect(
            splitValues({
                [cellKey("current", "9087")]: "1,5",
                [cellKey("previous", "9087")]: "2",
                [cellKey("current", "1001-1002")]: "3",
            }),
        ).toEqual({
            current: { "9087": "1,5", "1001-1002": "3" },
            previous: { "9087": "2" },
        });
    });
});
