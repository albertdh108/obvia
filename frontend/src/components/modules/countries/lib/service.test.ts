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

import { afterEach, describe, expect, it, vi } from "vitest";
import { companyPack } from "./service";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

describe("countries service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads the pack of the company", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, {
                data: {
                    country: "HU",
                    pack: "HU",
                    reports: [],
                    bank_formats: [],
                    chart_templates: [],
                },
            }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await companyPack("token");
        expect(String((fetch.mock.calls[0] as unknown[])[0])).toContain(
            "/api/countries/company",
        );
        expect(result).toMatchObject({
            kind: "success",
            data: { data: { country: "HU", reports: [] } },
        });
    });

    it("refuses an answer without the reports", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => jsonResponse(200, { data: { pack: "BE" } })),
        );
        const result = await companyPack("token");
        expect(result.kind).not.toBe("success");
    });
});
