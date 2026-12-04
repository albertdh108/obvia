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

import { describe, expect, it, vi } from "vitest";
import type { AppDispatch } from "@/store";
import { canLookUp, lookUpQuietly } from "./lookup";

vi.mock("./slice", () => ({
    peppolStatus: (args: object) => ({ type: "status", args }),
    verifyCustomer: (args: object) => ({ type: "verify", args }),
}));

const checked = {
    peppol_id: "0208:0000000097",
    on_peppol: true,
    peppol_checked_at: "2026-12-01T10:00:00Z",
};

/** A dispatch that answers the status and the lookup as given. */
function fakeDispatch(enabled: boolean, verify: unknown) {
    const calls: { type: string; args: object }[] = [];
    const dispatch = (action: { type: string; args: object }) => {
        calls.push(action);
        const answer =
            action.type === "status"
                ? { kind: "success", data: { data: { enabled } } }
                : verify;
        return {
            unwrap: () =>
                answer instanceof Error
                    ? Promise.reject(answer)
                    : Promise.resolve(answer),
        };
    };
    return { dispatch: dispatch as unknown as AppDispatch, calls };
}

describe("peppol lookup", () => {
    it("only looks up business customers with a VAT number", () => {
        expect(
            canLookUp({ customer_type: "legal", vat_number: "BE0000000097" }),
        ).toBe(true);
        expect(canLookUp({ customer_type: "legal", vat_number: " " })).toBe(
            false,
        );
        expect(
            canLookUp({ customer_type: "natural", vat_number: "BE0000000097" }),
        ).toBe(false);
    });

    it("returns the stored check, quietly", async () => {
        const { dispatch, calls } = fakeDispatch(true, {
            kind: "success",
            data: { data: checked },
        });
        expect(await lookUpQuietly(dispatch, "c-1")).toEqual(checked);
        expect(calls[1]).toEqual({
            type: "verify",
            args: { customer_id: "c-1", silent: true },
        });
    });

    it("does nothing when Peppol is off", async () => {
        const { dispatch, calls } = fakeDispatch(false, null);
        expect(await lookUpQuietly(dispatch, "c-1")).toBeNull();
        expect(calls.map((c) => c.type)).toEqual(["status"]);
    });

    it("gives null when the provider cannot answer", async () => {
        const failed = fakeDispatch(true, { kind: "error", error: {} });
        expect(await lookUpQuietly(failed.dispatch, "c-1")).toBeNull();
        const thrown = fakeDispatch(true, new Error("network"));
        expect(await lookUpQuietly(thrown.dispatch, "c-1")).toBeNull();
    });
});
