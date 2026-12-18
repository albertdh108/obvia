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
import i18n, { DEFAULT_LANGUAGE } from "@/i18n";
import { apiRequest } from "@/lib/api/request";

describe("apiRequest", () => {
    afterEach(async () => {
        vi.unstubAllGlobals();
        await i18n.changeLanguage(DEFAULT_LANGUAGE);
    });

    it("sends the interface language to the server", async () => {
        const fetchMock = vi.fn().mockResolvedValue(
            new Response(JSON.stringify({ ok: true }), {
                headers: { "Content-Type": "application/json" },
            }),
        );
        vi.stubGlobal("fetch", fetchMock);
        await i18n.changeLanguage("nl");

        await apiRequest("/api/test", {
            guard: (_: unknown): _ is unknown => true,
        });

        const init = fetchMock.mock.calls[0][1] as RequestInit;
        expect(init.headers).toMatchObject({ "Accept-Language": "nl-BE" });
    });

    it("answers a file with its headers, and a refused file as JSON", async () => {
        vi.stubGlobal(
            "fetch",
            vi
                .fn()
                .mockResolvedValueOnce(
                    new Response("a,b\n", {
                        headers: {
                            "Content-Type": "text/csv",
                            "x-obvia-rows": "7",
                        },
                    }),
                )
                .mockResolvedValueOnce(
                    new Response(
                        JSON.stringify({ error: { message: "no period" } }),
                        {
                            status: 422,
                            headers: { "Content-Type": "application/json" },
                        },
                    ),
                ),
        );
        const any = (_: unknown): _ is { blob: Blob; headers: Headers } => true;
        const file = await apiRequest("/api/file", { guard: any, file: true });
        expect(file.kind).toBe("success");
        if (file.kind === "success") {
            expect(await file.data.blob.text()).toBe("a,b\n");
            expect(file.data.headers.get("x-obvia-rows")).toBe("7");
        }
        const refused = await apiRequest("/api/file", {
            guard: any,
            file: true,
        });
        expect(refused).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { message: "no period" } },
        });
    });
});
