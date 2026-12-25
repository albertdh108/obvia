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
import {
    fieldsByColumn,
    isBusy,
    jobSchema,
    mapColumn,
    missingRequired,
} from "./service";

const field = (key: string, required: boolean) => ({
    key,
    required,
    kind: "text",
    example: "",
});

describe("the import helpers", () => {
    it("knows when a job still runs", () => {
        expect(isBusy("testing")).toBe(true);
        expect(isBusy("running")).toBe(true);
        expect(isBusy("fetching")).toBe(true);
        expect(isBusy("tested")).toBe(false);
        expect(isBusy("done")).toBe(false);
    });

    it("gives each column its field", () => {
        expect(fieldsByColumn(["a", "b", "c"], { name: 2, email: 0 })).toEqual([
            "email",
            "",
            "name",
        ]);
    });

    it("keeps one field per column and one column per field", () => {
        const start = { name: 0, email: 1 };
        expect(mapColumn(start, 1, "name")).toEqual({ name: 1 });
        expect(mapColumn(start, 2, "phone")).toEqual({
            name: 0,
            email: 1,
            phone: 2,
        });
        expect(mapColumn(start, 0, "")).toEqual({ email: 1 });
    });

    it("lists the required fields without a column", () => {
        const fields = [field("name", true), field("email", false)];
        expect(missingRequired(fields, { email: 0 })).toEqual(["name"]);
        expect(missingRequired(fields, { name: 0 })).toEqual([]);
    });

    it("reads a job as the server sends it", () => {
        const parsed = jobSchema.safeParse({
            id: "j1",
            target: "contacts",
            source: "file",
            source_system: "import",
            status: "uploaded",
            file_name: "c.csv",
            file_format: "csv",
            file_size: 10,
            options: { separator: ";" },
            columns: ["Naam"],
            preview: [["Proef BV"]],
            row_count: null,
            mapping: { name: 0 },
            summary: null,
            error_count: 0,
            created_by: "Ann",
            created_at: "2026-12-25T10:00:00Z",
            file_deleted: false,
        });
        expect(parsed.success).toBe(true);
    });
});
