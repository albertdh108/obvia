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
import { PayBillsButton } from "./PayBillsButton";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return { payables: action("payables"), register: action("register") };
});
vi.mock("@/components/modules/journals/lib/slice", () => ({
    select_list: () => ({ kind: "journals" }),
}));

const row = (id: string, available: string, kind = "invoice") => ({
    target: "purchase_invoice",
    id,
    kind,
    display_number: id,
    supplier_number: id,
    supplier_id: "s-1",
    supplier_name: "Agrolait",
    invoice_date: "2026-12-01",
    due_date: "2026-12-31",
    open_amount: available,
    in_payment: "0.00",
    available,
    communication: id,
    payment_method: "manual",
    iban: null,
    iban_trusted: false,
});

describe("Betalen in the bills list", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "payables"
                    ? {
                          kind: "success",
                          status: 200,
                          data: {
                              data: [
                                  row("b-1", "49.00"),
                                  row("cn-1", "-5.00", "credit_note"),
                                  row("b-2", "12.00"),
                                  row("b-3", "0.00"),
                              ],
                          },
                      }
                    : { kind: "success", status: 200, data: { data: [] } },
        }));
    });
    afterEach(cleanup);

    it("pays the ticked bills that are still open, credit notes deducted", async () => {
        render(
            <PayBillsButton ids={["b-1", "cn-1", "b-3"]} onPaid={vi.fn()} />,
        );
        fireEvent.click(screen.getByRole("button"));
        expect(
            await screen.findByText("Dokumentumok: 2, összesen 44,00"),
        ).toBeInTheDocument();
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "payables",
            payload: { all: true },
        });
    });

    it("says so when nothing ticked is left to pay", async () => {
        render(<PayBillsButton ids={["b-3"]} onPaid={vi.fn()} />);
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() => expect(mocks.toast).toHaveBeenCalled());
        expect(screen.queryByText(/Dokumentumok/)).not.toBeInTheDocument();
    });

    it("is disabled without a ticked bill", () => {
        render(<PayBillsButton ids={[]} onPaid={vi.fn()} />);
        expect(screen.getByRole("button")).toBeDisabled();
    });
});
