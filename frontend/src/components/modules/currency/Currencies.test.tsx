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

import {
    cleanup,
    fireEvent,
    render,
    screen,
    waitFor,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import Currencies from "./Currencies";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    administers: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/api", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        list: action("list"),
        activate: action("activate"),
        deactivate: action("deactivate"),
        rates: action("rates"),
        saveRate: action("saveRate"),
        deleteRate: action("deleteRate"),
        fetchEcb: action("fetchEcb"),
        settings: action("settings"),
        saveSettings: action("saveSettings"),
    };
});
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: () => ({ kind: "accounts" }),
}));
vi.mock("@/components/modules/access/lib/use_access", () => ({
    useCan: () => mocks.administers,
}));
vi.mock("@/components/modules/accounting_shared/OptionCombobox", async () => {
    const { NativeSelect } = await import("../sales/test_select");
    return { OptionCombobox: NativeSelect };
});
vi.mock("@/components/modules/accounting_shared/OptionSelect", async () => {
    const { NativeSelect } = await import("../sales/test_select");
    return { OptionSelect: NativeSelect };
});

const currency = (code: string, extra: object = {}) => ({
    code,
    name: code,
    decimals: 2,
    cash_rounding: null,
    company: false,
    active: false,
    last_rate: null,
    last_rate_date: null,
    ...extra,
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

function respond(action: { kind: string; payload?: unknown }) {
    switch (action.kind) {
        case "list":
            return ok([
                currency("EUR", { company: true, active: true }),
                currency("USD", {
                    active: true,
                    last_rate: "1.0842",
                    last_rate_date: "2027-02-28",
                }),
                currency("GBP"),
                currency("JPY", { decimals: 0 }),
            ]);
        case "activate":
            return ok([
                currency("EUR", { company: true, active: true }),
                currency("USD", { active: true }),
                currency("GBP", { active: true }),
            ]);
        case "rates":
            return ok([
                {
                    id: "rate-1",
                    currency_code: "USD",
                    rate_date: "2027-02-28",
                    rate: "1.084200000000000000",
                    source: "ecb",
                    updated_at: "2027-02-28T16:00:00Z",
                },
            ]);
        case "settings":
            return ok({
                rate_source: "ecb",
                auto_fetch: true,
                gain_account_id: null,
                loss_account_id: null,
                last_fetch_at: null,
                last_fetch_ok: null,
                last_fetch_message: "",
                last_rate_date: null,
                updated_at: "2027-01-01T00:00:00Z",
                company_currency: "EUR",
                suggested_gain_account: "754",
                suggested_loss_account: "654",
                suggested_rate_source: "ecb",
            });
        case "accounts":
            return ok([{ value: "acc-754", title: "754 Koerswinst" }]);
        case "saveRate":
            return ok({});
        default:
            return ok(null);
    }
}

const sent = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action as { kind: string; payload: unknown })
        .filter((action) => action.kind === kind);

describe("currencies screen", () => {
    beforeEach(() => {
        mocks.administers = true;
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("lists the currencies in use with their last rate", async () => {
        render(<Currencies />);
        await screen.findAllByText(/1 EUR = 1[.,]0842 USD/);
        // The last rate of USD, the rate table and the example of the hint.
        expect(screen.getAllByText(/1 EUR = 1[.,]0842 USD/).length).toBe(3);
        // Proposals of the country pack for the exchange accounts.
        expect(screen.getByText(/javaslata: 754/)).toBeInTheDocument();
    });

    it("adds a currency with two decimals only", async () => {
        render(<Currencies />);
        const add = await screen.findByTestId("currency-add");
        const codes = [...add.querySelectorAll("option")].map((o) => o.value);
        expect(codes).toEqual(["", "GBP"]);
        fireEvent.change(add, { target: { value: "GBP" } });
        fireEvent.click(screen.getByRole("button", { name: /hozzáadás/i }));
        await waitFor(() =>
            expect(sent("activate")[0]?.payload).toEqual({
                currency_code: "GBP",
            }),
        );
    });

    it("saves a typed rate", async () => {
        render(<Currencies />);
        fireEvent.change(await screen.findByTestId("rate-currency"), {
            target: { value: "USD" },
        });
        fireEvent.change(document.getElementById("rate-date")!, {
            target: { value: "2027-03-01" },
        });
        fireEvent.change(document.getElementById("rate-value")!, {
            target: { value: "1,0901" },
        });
        fireEvent.click(
            screen.getByRole("button", { name: /árfolyam mentése/i }),
        );
        await waitFor(() =>
            expect(sent("saveRate")[0]?.payload).toEqual({
                currency_code: "USD",
                rate_date: "2027-03-01",
                rate: "1,0901",
            }),
        );
    });

    it("shows no buttons to a user who may only look", async () => {
        mocks.administers = false;
        render(<Currencies />);
        await screen.findAllByText(/1 EUR = 1[.,]0842 USD/);
        expect(screen.queryByTestId("currency-add")).toBeNull();
        expect(screen.queryByRole("button")).toBeNull();
    });
});
