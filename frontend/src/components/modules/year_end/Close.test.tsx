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

import type React from "react";
import {
    cleanup,
    fireEvent,
    render,
    screen,
    waitFor,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import Close from "./Close";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    preview: null as unknown,
    simulation: null as unknown,
    closeResult: null as unknown,
}));

vi.mock("react-router", () => ({
    useParams: () => ({ id: "fy-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        preview: action("preview"),
        simulate: action("simulate"),
        close: action("close"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const year = {
    id: "fy-1",
    name: "2027",
    start_date: "2027-01-01",
    end_date: "2027-12-31",
    status: "open",
    updated_at: "v1",
};

const preview = (overrides: object) => ({
    fiscal_year: year,
    next_fiscal_year: { id: "fy-2", name: "2028", start_date: "2028-01-01" },
    checks: [
        {
            code: "vat_returns_open",
            level: "warning",
            message: "Open btw-aangifte",
            count: 1,
        },
    ],
    result_of_year: "1000.00",
    carried_forward: "-200.00",
    result_to_allocate: "800.00",
    accounts: {
        legal_reserve: { id: "a1", code: "130", name: "Wettelijke reserve" },
        dividend: { id: "a2", code: "471", name: "Dividenden" },
    },
    ...overrides,
});

const simulation = (overrides: object) => ({
    carry_forward: "800.00",
    allocation_lines: [
        {
            account_code: "693",
            account_name: "Over te dragen winst",
            debit: "800.00",
            credit: "0.00",
        },
    ],
    opening_lines: [
        {
            account_code: "400",
            account_name: "Klanten",
            contact_name: "Klant nv",
            debit: "121.00",
            credit: "0.00",
        },
    ],
    errors: [],
    field_errors: {},
    ...overrides,
});

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "preview":
            return ok(mocks.preview);
        case "simulate":
            return ok(mocks.simulation);
        case "close":
            if (mocks.closeResult) return mocks.closeResult;
            return ok({
                fiscal_year: { ...year, status: "closed" },
                allocation_entry_id: "e-1",
                opening_entry_id: "e-2",
            });
        default:
            return ok(null);
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

const closeButton = () =>
    screen.getByRole("button", { name: /^Üzleti év zárása/ });

describe("year-end closing", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.preview = preview({});
        mocks.simulation = simulation({});
        mocks.closeResult = null;
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
            abort: vi.fn(),
        }));
    });
    afterEach(cleanup);

    it("shows the result and simulates the allocation", async () => {
        render(<Close />);
        expect(await screen.findByTestId("result-of-year")).toHaveTextContent(
            /1\s?000,00/,
        );
        expect(screen.getByTestId("result-to-allocate")).toHaveTextContent(
            "800,00",
        );
        expect(screen.getByTestId("checks")).toHaveTextContent(
            "Open btw-aangifte (1)",
        );
        await waitFor(() => expect(calls("simulate")).toHaveLength(1));
        expect(await screen.findByTestId("opening-lines")).toHaveTextContent(
            "Klant nv",
        );

        mocks.simulation = simulation({ carry_forward: "700.00" });
        fireEvent.change(screen.getByLabelText(/osztalék/i), {
            target: { value: "100" },
        });
        // Locally computed at once, from the server after the delay.
        expect(screen.getByTestId("carry-forward")).toHaveTextContent("700,00");
        await waitFor(() => expect(calls("simulate")).toHaveLength(2));
        expect(calls("simulate")[1].payload).toMatchObject({
            fiscal_year_id: "fy-1",
            allocation: { dividend: "100.00" },
            silent: true,
        });
    });

    it("closes after confirmation and links the entries", async () => {
        render(<Close />);
        await waitFor(() => expect(closeButton()).toBeEnabled());
        fireEvent.click(closeButton());
        fireEvent.click(
            await screen.findByRole("button", { name: "Üzleti év zárása" }),
        );
        await waitFor(() => expect(calls("close")).toHaveLength(1));
        expect(calls("close")[0].payload).toMatchObject({
            fiscal_year_id: "fy-1",
            updated_at: "v1",
            result_to_allocate: "800.00",
        });
        const done = await screen.findByTestId("year-end-done");
        expect(
            done.querySelector('a[href="/konyveles/reszletek/e-1"]'),
        ).not.toBeNull();
        expect(
            done.querySelector('a[href="/konyveles/reszletek/e-2"]'),
        ).not.toBeNull();
    });

    it("cannot close while an error check or a simulation error remains", async () => {
        mocks.preview = preview({
            checks: [
                {
                    code: "next_missing",
                    level: "error",
                    message: "Er is geen volgend boekjaar",
                },
            ],
        });
        render(<Close />);
        await waitFor(() => expect(calls("simulate")).toHaveLength(1));
        expect(
            screen.getByText("Er is geen volgend boekjaar").closest("li"),
        ).toHaveAttribute("data-level", "error");
        expect(closeButton()).toBeDisabled();
        cleanup();

        mocks.preview = preview({});
        mocks.simulation = simulation({
            errors: ["Geen uitkering bij een verlies"],
            field_errors: { dividend: "Te hoog" },
        });
        render(<Close />);
        expect(
            await screen.findByTestId("simulation-errors"),
        ).toHaveTextContent("Geen uitkering bij een verlies");
        expect(screen.getByText("Te hoog")).toBeInTheDocument();
        expect(closeButton()).toBeDisabled();
    });

    it("reloads the preview when the year changed meanwhile", async () => {
        mocks.closeResult = {
            kind: "http_error",
            status: 409,
            body: { error: { message: "Az eredmény időközben módosult" } },
        };
        render(<Close />);
        await waitFor(() => expect(closeButton()).toBeEnabled());
        expect(calls("preview")).toHaveLength(1);
        fireEvent.click(closeButton());
        fireEvent.click(
            await screen.findByRole("button", { name: "Üzleti év zárása" }),
        );
        await waitFor(() => expect(calls("preview")).toHaveLength(2));
        expect(screen.queryByTestId("year-end-done")).toBeNull();
        await waitFor(() => expect(closeButton()).toBeEnabled());
    });

    it("says when all checks pass and when nothing is carried forward", async () => {
        mocks.preview = preview({
            checks: [],
            result_of_year: "0.00",
            carried_forward: "0.00",
            result_to_allocate: "0.00",
        });
        mocks.simulation = simulation({
            carry_forward: "0.00",
            allocation_lines: [],
        });
        render(<Close />);
        expect(await screen.findByTestId("checks-ok")).toHaveTextContent(
            "Minden ellenőrzés rendben",
        );
        expect(screen.queryByTestId("checks")).toBeNull();
        expect(screen.getByTestId("carry-forward")).toHaveTextContent(
            "Nincs átviendő összeg",
        );
        expect(screen.getByTestId("carry-forward")).not.toHaveTextContent(
            "693",
        );
    });

    it("shows only the errors of the current simulation", async () => {
        mocks.simulation = simulation({
            errors: ["Geen uitkering bij een verlies"],
        });
        render(<Close />);
        expect(
            await screen.findByTestId("simulation-errors"),
        ).toBeInTheDocument();
        mocks.simulation = simulation({});
        fireEvent.change(screen.getByLabelText(/osztalék/i), {
            target: { value: "1" },
        });
        // While the new amounts are simulated, the old errors are gone.
        expect(screen.queryByTestId("simulation-errors")).toBeNull();
    });

    it("refuses invalid amounts without asking the server", async () => {
        render(<Close />);
        await waitFor(() => expect(calls("simulate")).toHaveLength(1));
        fireEvent.change(screen.getByLabelText(/osztalék/i), {
            target: { value: "abc" },
        });
        await new Promise((resolve) => setTimeout(resolve, 500));
        expect(calls("simulate")).toHaveLength(1);
        expect(closeButton()).toBeDisabled();
    });

    it("shows a closed year without the form", async () => {
        mocks.preview = preview({
            fiscal_year: { ...year, status: "closed" },
        });
        render(<Close />);
        expect(
            await screen.findByTestId("year-end-already-closed"),
        ).toBeInTheDocument();
        expect(screen.queryByLabelText(/osztalék/i)).toBeNull();
        expect(calls("simulate")).toHaveLength(0);
    });

    it("links the entries of a closed year after a reload", async () => {
        mocks.preview = preview({
            fiscal_year: { ...year, status: "closed" },
            allocation_entry_id: "e-1",
            opening_entry_id: "e-2",
        });
        const { container } = render(<Close />);
        expect(
            await screen.findByTestId("year-end-already-closed"),
        ).toBeInTheDocument();
        const links = [...container.querySelectorAll("a")].map((a) =>
            a.getAttribute("href"),
        );
        expect(links.some((href) => href?.includes("e-1"))).toBe(true);
        expect(links.some((href) => href?.includes("e-2"))).toBe(true);
    });
});
