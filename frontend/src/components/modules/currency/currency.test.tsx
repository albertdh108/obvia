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
import { DocumentCurrencyFields } from "./DocumentCurrencyFields";
import { DocumentCurrencySummary } from "./DocumentCurrencySummary";
import { documentCurrencies, inForeignCurrency } from "./lib/helpers";
import type { CompanyCurrency } from "./lib/schemas";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    active: true,
    can: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("./lib/api", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return { list: action("list"), rateOn: action("rateOn") };
});
vi.mock("@/components/modules/access/lib/use_access", () => ({
    useAccess: () => ({
        data: { inactive_modules: mocks.active ? [] : ["currency"] },
    }),
    useCan: () => mocks.can,
}));
vi.mock("@/components/modules/accounting_shared/OptionSelect", async () => {
    const { NativeSelect } = await import("../sales/test_select");
    return { OptionSelect: NativeSelect };
});

const currency = (
    code: string,
    extra: Partial<CompanyCurrency> = {},
): CompanyCurrency => ({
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

const LIST = [
    currency("EUR", { company: true, active: true }),
    currency("USD", { active: true, last_rate: "1.0842" }),
    currency("JPY", { active: true, decimals: 0 }),
    currency("GBP"),
];

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

function respond(action: { kind: string; payload?: { date?: string } }) {
    if (action.kind === "list") return ok(LIST);
    if (action.kind === "rateOn")
        return ok(
            action.payload?.date === "2027-01-02"
                ? {
                      currency_code: "USD",
                      date: "2027-01-02",
                      rate: null,
                      rate_date: null,
                      decimals: 2,
                  }
                : {
                      currency_code: "USD",
                      date: "2027-03-01",
                      rate: "1.084200000000000000",
                      rate_date: "2027-02-28",
                      decimals: 2,
                  },
        );
    return ok(null);
}

describe("document currency", () => {
    beforeEach(() => {
        mocks.active = true;
        mocks.can = true;
        mocks.dispatch.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("offers the company currency and the active ones with two decimals", () => {
        expect(documentCurrencies(LIST, "").map((c) => c.code)).toEqual([
            "EUR",
            "USD",
        ]);
        // A draft keeps the currency it has, even when switched off.
        expect(documentCurrencies(LIST, "GBP").map((c) => c.code)).toEqual([
            "EUR",
            "USD",
            "GBP",
        ]);
    });

    it("knows a document in another currency", () => {
        expect(
            inForeignCurrency({
                currency_code: "USD",
                company_currency: "EUR",
            }),
        ).toBe(true);
        expect(
            inForeignCurrency({
                currency_code: "EUR",
                company_currency: "EUR",
            }),
        ).toBe(false);
        // An older server sends no currency: nothing to show.
        expect(inForeignCurrency({})).toBe(false);
    });

    it("shows the rate of the table for a foreign currency", async () => {
        const onChange = vi.fn();
        const { rerender } = render(
            <DocumentCurrencyFields
                date="2027-03-01"
                value={{ currency_code: "", currency_rate: "" }}
                onChange={onChange}
            />,
        );
        const select = await screen.findByTestId("currency_code");
        expect(select).toHaveValue("EUR");
        fireEvent.change(select, { target: { value: "USD" } });
        expect(onChange).toHaveBeenCalledWith({
            currency_code: "USD",
            currency_rate: "",
        });
        rerender(
            <DocumentCurrencyFields
                date="2027-03-01"
                value={{ currency_code: "USD", currency_rate: "" }}
                onChange={onChange}
            />,
        );
        await waitFor(() =>
            expect(
                screen.getByTestId("currency-rate-hint").textContent,
            ).toMatch(/1 EUR = 1[.,]0842 USD/),
        );
        fireEvent.change(document.getElementById("currency_rate")!, {
            target: { value: "1,1" },
        });
        expect(onChange).toHaveBeenLastCalledWith({
            currency_code: "USD",
            currency_rate: "1,1",
        });
    });

    it("says so when the table has no rate for the day", async () => {
        render(
            <DocumentCurrencyFields
                date="2027-01-02"
                value={{ currency_code: "USD", currency_rate: "" }}
                onChange={vi.fn()}
            />,
        );
        await waitFor(() =>
            expect(
                screen.getByTestId("currency-rate-hint").textContent,
            ).not.toBe(""),
        );
        expect(
            screen.getByTestId("currency-rate-hint").textContent,
        ).not.toMatch(/1 EUR/);
    });

    it("stays away when the module is off or the user may not see it", () => {
        mocks.active = false;
        const { container } = render(
            <DocumentCurrencyFields
                date="2027-03-01"
                value={{ currency_code: "", currency_rate: "" }}
                onChange={vi.fn()}
            />,
        );
        expect(container).toBeEmptyDOMElement();
        expect(mocks.dispatch).not.toHaveBeenCalled();
        mocks.active = true;
        mocks.can = false;
        cleanup();
        const second = render(
            <DocumentCurrencyFields
                date="2027-03-01"
                value={{ currency_code: "", currency_rate: "" }}
                onChange={vi.fn()}
            />,
        );
        expect(second.container).toBeEmptyDOMElement();
    });

    it("shows the totals in company currency of a final document", () => {
        render(
            <DocumentCurrencySummary
                document={{
                    currency_code: "USD",
                    currency_rate: "1.25",
                    currency_rate_date: "2027-02-28",
                    currency_rate_manual: false,
                    company_currency: "EUR",
                    total_net_company: "80.00",
                    total_vat_company: "16.80",
                    total_company: "96.80",
                }}
            />,
        );
        expect(
            screen.getByTestId("currency-total-company").textContent,
        ).toMatch(/96[.,]80/);
        expect(screen.getByTestId("currency-summary").textContent).toMatch(
            /1 EUR = 1[.,]25 USD/,
        );
    });
});
