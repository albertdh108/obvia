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
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, describe, expect, it, vi } from "vitest";
import OpenItems from "./OpenItems";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    items: [] as unknown[],
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("./lib/slice", () => ({
    openItems: (payload: unknown) => ({ kind: "open_items", payload }),
}));

const item = (overrides: object) => ({
    id: "oi-1",
    account_code: "400000",
    contact_id: "c-1",
    contact_name: "Klant",
    document_number: "F-1",
    document_date: "2025-12-15",
    due_date: "2026-01-15",
    payment_reference: null,
    incoming: true,
    amount: "121.00",
    open_amount: "121.00",
    payment_status: "open",
    ...overrides,
});

function setup(items: unknown[]) {
    mocks.items = items;
    mocks.dispatch.mockReset();
    mocks.dispatch.mockImplementation(() => ({
        unwrap: async () => ({
            kind: "success",
            status: 200,
            data: { data: mocks.items },
        }),
        abort: vi.fn(),
    }));
}

describe("open items of a contact", () => {
    afterEach(cleanup);

    it("lists the open items with their total", async () => {
        setup([
            item({}),
            item({
                id: "oi-2",
                document_number: "F-2",
                open_amount: "50.00",
                payment_status: "partial",
            }),
        ]);
        render(<OpenItems contactId="c-1" />);
        expect(await screen.findByTestId("open-items")).toHaveTextContent(
            "F-2",
        );
        expect(screen.getByTestId("open-items-total")).toHaveTextContent(
            "171,00",
        );
        expect(mocks.dispatch.mock.calls[0][0].payload).toMatchObject({
            contact_id: "c-1",
        });
    });

    it("shows nothing without open items", async () => {
        setup([]);
        render(<OpenItems contactId="c-1" />);
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalled());
        expect(screen.queryByTestId("open-items")).toBeNull();
    });
});
