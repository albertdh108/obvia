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
import type React from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import View from "./View";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "entry-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ claims: { tz: "Europe/Brussels" } }),
}));
vi.mock("./lib/slice", () => ({
    get: (payload: unknown) => ({ kind: "get", payload }),
    post: (payload: unknown) => ({ kind: "post", payload }),
    reverse: (payload: unknown) => ({ kind: "reverse", payload }),
    deleteItem: (payload: unknown) => ({ kind: "delete", payload }),
}));

const line = (id: string, debit: string, credit: string) => ({
    id,
    line_no: 1,
    account_id: `acc-${id}`,
    account_code: "400000",
    account_name: "Handelsdebiteuren",
    description: "",
    debit,
    credit,
    customer_id: null,
    customer_name: null,
});

const draft = {
    id: "entry-1",
    journal_id: "jr-1",
    journal_code: "VER",
    journal_name: "Verkopen",
    fiscal_year_id: "fy-1",
    fiscal_year_name: "2027",
    number: null,
    display_number: null,
    entry_date: "2027-01-15",
    description: "Concept",
    status: "draft",
    reversal_of_id: null,
    reversed_by_id: null,
    posted_at: null,
    posted_by: null,
    created_by: "Test",
    created_at: "2027-01-15T10:00:00Z",
    updated_at: "version-1",
    total_debit: "10.00",
    total_credit: "10.00",
    lines: [line("l1", "10.00", "0.00"), line("l2", "0.00", "10.00")],
};
const posted = {
    ...draft,
    status: "posted",
    number: 1,
    display_number: "VER/2027/00001",
    posted_at: "2027-01-15T11:00:00Z",
    posted_by: "Test",
};

let entry: Record<string, unknown> = draft;
let actionResult: Record<string, unknown> = {
    kind: "success",
    status: 200,
    data: { data: null },
};

function getCalls() {
    return mocks.dispatch.mock.calls.filter(
        ([action]) => (action as { kind: string }).kind === "get",
    ).length;
}

async function confirm(name: string) {
    fireEvent.click(await screen.findByRole("button", { name }));
    const buttons = await screen.findAllByRole("button", { name });
    fireEvent.click(buttons[buttons.length - 1]);
}

describe("journal entry page", () => {
    beforeEach(() => {
        entry = draft;
        actionResult = { kind: "success", status: 200, data: { data: null } };
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "get"
                    ? { kind: "success", status: 200, data: { data: entry } }
                    : actionResult,
        }));
    });
    afterEach(cleanup);

    it("posts the version the user sees", async () => {
        render(<View />);
        await confirm("Könyvelés");
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "post",
                payload: { id: "entry-1", updated_at: "version-1" },
            }),
        );
        await waitFor(() => expect(getCalls()).toBe(2));
        expect(mocks.toast).toHaveBeenCalledWith({
            type: "success",
            title: "A tétel könyvelve.",
        });
    });

    it("reloads the entry when the server refuses because it changed (409)", async () => {
        actionResult = {
            kind: "http_error",
            status: 409,
            body: { error: { message: "A tétel időközben megváltozott" } },
        };
        render(<View />);
        await confirm("Könyvelés");
        await waitFor(() => expect(getCalls()).toBe(2));
        expect(mocks.toast).not.toHaveBeenCalled();
    });

    it("reloads after a failed reversal and opens a successful one", async () => {
        entry = posted;
        actionResult = {
            kind: "http_error",
            status: 422,
            body: { error: { message: "Már ellentételezve" } },
        };
        render(<View />);
        await confirm("Ellentétel");
        await waitFor(() => expect(getCalls()).toBe(2));
        expect(mocks.navigate).not.toHaveBeenCalled();
        expect(mocks.toast).not.toHaveBeenCalled();
        cleanup();

        actionResult = { kind: "success", status: 200, data: { data: null } };
        render(<View />);
        // The reload after the reversal shows the link to it.
        entry = { ...posted, reversed_by_id: "entry-2" };
        await confirm("Ellentétel");
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/konyveles/reszletek/entry-2",
            ),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "reverse",
            payload: { id: "entry-1", entry_date: expect.any(String) },
        });
    });
});
