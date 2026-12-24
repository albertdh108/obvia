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
import { levelName, sortOverview, statusVariant, textIn } from "./helpers";
import type { CustomerFollowup, Level } from "./schemas";

function row(
    name: string,
    status: CustomerFollowup["status"],
    oldest: string | null,
): CustomerFollowup {
    return {
        customer_id: name,
        customer_name: name,
        email: null,
        language: "nl",
        status,
        level: 0,
        level_name: null,
        level_due: null,
        level_due_name: null,
        next_reminder: null,
        overdue_count: 1,
        oldest_due_date: oldest,
        total_overdue: "1.00",
        total_open: "1.00",
        excluded: status === "excluded",
        postponed_until: null,
        note: "",
    };
}

describe("follow-up helpers", () => {
    it("falls back to another language for a level text", () => {
        expect(textIn({ nl: "Eerste", fr: "Premier" }, "fr")).toBe("Premier");
        expect(textIn({ nl: "Eerste", fr: "" }, "fr")).toBe("Eerste");
        expect(textIn({ hu: "Első" }, "en")).toBe("Első");
        const level = {
            id: "1",
            sequence: 2,
            days: 30,
            send_email: true,
            print_letter: true,
            automatic: false,
            add_interest: false,
            names: {},
            texts: {},
        } satisfies Level;
        expect(levelName(level, "nl")).toBe("2");
    });

    it("lists the customers to act on first, the oldest first", () => {
        const sorted = sortOverview([
            row("C", "overdue", "2026-09-01"),
            row("B", "action", "2026-10-01"),
            row("A", "action", "2026-09-15"),
            row("D", "excluded", "2026-01-01"),
        ]);
        expect(sorted.map((r) => r.customer_name)).toEqual([
            "A",
            "B",
            "C",
            "D",
        ]);
        expect(statusVariant("action")).toBe("destructive");
        expect(statusVariant("none")).toBe("outline");
    });
});
