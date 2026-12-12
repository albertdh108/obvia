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
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import List from "./List";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    templates: null as string[] | null,
}));

vi.mock("react-router", () => ({
    useSearchParams: () => [new URLSearchParams(), vi.fn()],
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        list: action("list"),
        deleteItem: action("delete"),
        load_template: action("template"),
    };
});
vi.mock("@/components/modules/countries/lib/use_company_pack", () => ({
    useCompanyPack: () =>
        mocks.templates === null
            ? null
            : { country: "HU", chart_templates: mocks.templates },
}));

describe("account list", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.dispatch.mockReturnValue({
            unwrap: async () => ({
                kind: "success",
                status: 200,
                data: { data: [] },
            }),
        });
    });
    afterEach(cleanup);

    it("offers the Belgian chart when the pack has it or is unknown", async () => {
        mocks.templates = null;
        render(<List />);
        expect(
            await screen.findByRole("button", {
                name: "Belga számlatükör betöltése",
            }),
        ).toBeInTheDocument();
        cleanup();
        mocks.templates = ["be_mar"];
        render(<List />);
        expect(
            await screen.findByRole("button", {
                name: "Belga számlatükör betöltése",
            }),
        ).toBeInTheDocument();
    });

    it("hides the Belgian chart when the pack lacks it", async () => {
        mocks.templates = [];
        render(<List />);
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalled());
        expect(
            screen.queryByRole("button", {
                name: "Belga számlatükör betöltése",
            }),
        ).not.toBeInTheDocument();
    });
});
