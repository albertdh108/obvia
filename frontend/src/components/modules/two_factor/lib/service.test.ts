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

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as api from "./service";
import { groupedKey, recoveryCodesText } from "./codes";

function json(body: unknown, status = 200) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

describe("two-factor API", () => {
    const fetchMock = vi.fn<typeof fetch>();
    beforeEach(() => {
        fetchMock.mockReset();
        vi.stubGlobal("fetch", fetchMock);
    });
    afterEach(() => vi.unstubAllGlobals());

    it.each([
        [
            "status",
            () => api.getStatus("t"),
            "/api/users/two_factor/status",
            "GET",
            undefined,
        ],
        [
            "setup",
            () => api.startSetup("pw", "t"),
            "/api/users/two_factor/setup",
            "POST",
            { password: "pw" },
        ],
        [
            "confirm",
            () => api.confirmSetup("123456", "pw", "t"),
            "/api/users/two_factor/confirm",
            "POST",
            { code: "123456", password: "pw" },
        ],
        [
            "codes",
            () => api.renewRecoveryCodes("123456", "t"),
            "/api/users/two_factor/recovery_codes",
            "POST",
            { code: "123456" },
        ],
        [
            "disable",
            () => api.disable("123456", "t"),
            "/api/users/two_factor/disable",
            "POST",
            { code: "123456" },
        ],
    ])("sends %s with the token", async (_name, call, url, method, body) => {
        fetchMock.mockResolvedValue(json({ data: {} }));
        await call();
        const [actual, options] = fetchMock.mock.calls[0];
        expect(actual).toBe(url);
        expect(options?.method ?? "GET").toBe(method);
        expect(options?.headers).toMatchObject({ Authorization: "Bearer t" });
        if (body === undefined) expect(options?.body).toBeUndefined();
        else expect(JSON.parse(options?.body as string)).toEqual(body);
    });

    it("checks the answers", async () => {
        const setup = { secret: "ABCD", uri: "otpauth://totp/x" };
        fetchMock.mockResolvedValueOnce(json({ data: setup }));
        expect(await api.startSetup("pw", null)).toEqual({
            kind: "success",
            status: 200,
            data: { data: setup },
        });
        fetchMock.mockResolvedValueOnce(json({ data: { secret: 1 } }));
        expect((await api.startSetup("pw", null)).kind).toBe(
            "invalid_response",
        );
        fetchMock.mockResolvedValueOnce(
            json({ data: { recovery_codes: ["AAAA-BBBB-CCCC"] } }),
        );
        expect((await api.confirmSetup("1", "pw", null)).kind).toBe("success");
        fetchMock.mockResolvedValueOnce(
            json(
                { error: { message: "Hibás kétlépcsős azonosító kód!" } },
                422,
            ),
        );
        expect(await api.confirmSetup("1", "pw", null)).toMatchObject({
            kind: "http_error",
            status: 422,
        });
        fetchMock.mockResolvedValueOnce(
            json({
                data: {
                    on: true,
                    required: true,
                    passed: true,
                    recovery_codes_left: 9,
                },
            }),
        );
        expect((await api.getStatus(null)).kind).toBe("success");
    });
});

describe("recovery code helpers", () => {
    it("writes one code a line under a title", () => {
        expect(recoveryCodesText(["A", "B"], "Title", "Note")).toBe(
            "Title\nNote\n\nA\nB\n",
        );
    });
    it("groups the setup key by four", () => {
        expect(groupedKey("ABCDEFGHIJ")).toBe("ABCD EFGH IJ");
        expect(groupedKey("ABCD")).toBe("ABCD");
    });
});
