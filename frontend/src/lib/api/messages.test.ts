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
import { apiRequest, onRefusal } from "@/lib/api/request";
import { getErrorMessage } from "@/lib/api/messages";
import {
    notifyApiError,
    notifyUnlessRefused,
    resetShownErrors,
} from "@/lib/api/notifyApiErrors";
import { toast } from "@/components/ui/toast-lib";

const anything = (_: unknown): _ is unknown => true;

function refuse(body: unknown) {
    vi.stubGlobal(
        "fetch",
        vi.fn().mockImplementation(() =>
            Promise.resolve(
                new Response(body === undefined ? "" : JSON.stringify(body), {
                    status: 403,
                    headers: { "Content-Type": "application/json" },
                }),
            ),
        ),
    );
}

describe("a refused request (403)", () => {
    afterEach(async () => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
        resetShownErrors();
        await i18n.changeLanguage(DEFAULT_LANGUAGE);
    });

    it("shows the server's message and keeps the missing permission", async () => {
        refuse({
            error: {
                message: "U hebt geen recht op deze handeling",
                permission: "customers:view",
            },
        });

        const result = await apiRequest("/api/customers/list", {
            guard: anything,
        });

        expect(result.kind).toBe("http_error");
        if (result.kind !== "http_error") return;
        expect(result.status).toBe(403);
        expect(getErrorMessage(result)).toBe(
            "U hebt geen recht op deze handeling",
        );
    });

    it("falls back to the translated 403 text without a body", async () => {
        refuse(undefined);
        await i18n.changeLanguage("nl");

        const result = await apiRequest("/api/customers/list", {
            guard: anything,
        });

        expect(result.kind).toBe("http_error");
        if (result.kind === "success") return;
        expect(getErrorMessage(result)).toBe(i18n.t("errors.status.403"));
    });

    it("shows one error message and does not throw", async () => {
        refuse({ error: { message: "Geen toegang" } });
        const add = vi.spyOn(toast, "add");

        const result = await apiRequest("/api/customers/list", {
            guard: anything,
        });

        expect(notifyApiError(result)).toBe(true);
        expect(add).toHaveBeenCalledTimes(1);
        expect(add.mock.calls[0][0]).toMatchObject({
            type: "error",
            description: "Geen toegang",
        });
    });

    it("shows the same message once when several requests are refused at once", async () => {
        refuse({ error: { message: "Geen toegang" } });
        const add = vi.spyOn(toast, "add");

        for (let i = 0; i < 3; i++) {
            const result = await apiRequest("/api/customers/list", {
                guard: anything,
            });
            expect(notifyApiError(result)).toBe(true);
        }

        expect(add).toHaveBeenCalledTimes(1);
    });

    it("stays silent for an optional part of a screen", async () => {
        refuse({ error: { message: "Geen toegang" } });
        const add = vi.spyOn(toast, "add");

        const result = await apiRequest("/api/fiches_28150/beneficiary", {
            guard: anything,
        });

        expect(notifyUnlessRefused(result)).toBe(true);
        expect(add).not.toHaveBeenCalled();
    });

    it("tells the listeners which permission was missing", async () => {
        refuse({ error: { message: "Geen toegang", permission: "bank:post" } });
        const listener = vi.fn();
        const stop = onRefusal(listener);

        await apiRequest("/api/bank_statements/post", { guard: anything });
        stop();
        await apiRequest("/api/bank_statements/post", { guard: anything });

        expect(listener).toHaveBeenCalledTimes(1);
        expect(listener).toHaveBeenCalledWith("bank:post", undefined);
    });

    it("tells the listeners the code of a two-factor refusal", async () => {
        refuse({
            error: {
                message: "Kétlépcsős azonosítás beállítása szükséges",
                code: "two_factor_setup_required",
            },
        });
        const listener = vi.fn();
        const stop = onRefusal(listener);
        await apiRequest("/api/quotes/list", { guard: anything });
        stop();
        expect(listener).toHaveBeenCalledWith(
            undefined,
            "two_factor_setup_required",
        );
    });
});
