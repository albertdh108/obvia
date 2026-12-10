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
import InvoicingSettings from "./InvoicingSettings";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    settings: {} as Record<string, unknown>,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/components/modules/accounting_shared/use_select_options", () => ({
    useSelectOptions: () => [],
}));
vi.mock("@/components/modules/peppol/PeppolSetupPanel", () => ({
    PeppolSetupPanel: () => null,
}));
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: () => ({ kind: "accounts" }),
}));
vi.mock("@/components/modules/journals/lib/slice", () => ({
    select_list: () => ({ kind: "journals" }),
}));
vi.mock("@/components/modules/sales/lib/slice", () => ({
    getSettings: () => ({ kind: "get" }),
    updateSettings: (payload: unknown) => ({ kind: "update", payload }),
}));

const settings = {
    payment_days: 30,
    quote_validity_days: 30,
    language: "nl",
    sales_journal_id: null,
    receivable_account_id: null,
    revenue_account_id: null,
    vat_account_id: null,
    vat_period: "month",
    vat_settlement_payable_account_id: "acc-451",
    vat_settlement_recoverable_account_id: null,
    vat_locked_until: "2027-03-31",
    closing_journal_id: "j-div",
    opening_journal_id: "j-ope",
    carried_forward_account_id: "acc-14",
    legal_reserve_account_id: "acc-130",
    other_reserves_account_id: null,
    dividend_account_id: "acc-471",
    updated_at: "v1",
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("invoicing settings: VAT return", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => ({
                kind: "success",
                status: 200,
                data: { data: settings },
            }),
        }));
    });
    afterEach(cleanup);

    it("shows the lock date and saves the period and accounts", async () => {
        render(<InvoicingSettings />);
        expect(await screen.findByTestId("vat-locked-until")).toHaveTextContent(
            "2027. 03. 31.",
        );
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(calls("update")[0].payload.input).toMatchObject({
            vat_period: "month",
            vat_settlement_payable_account_id: "acc-451",
            vat_settlement_recoverable_account_id: null,
        });
    });

    it("saves the year-end journals and accounts", async () => {
        render(<InvoicingSettings />);
        expect(await screen.findByText("Évzárás")).toBeInTheDocument();
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(calls("update")[0].payload.input).toMatchObject({
            closing_journal_id: "j-div",
            opening_journal_id: "j-ope",
            carried_forward_account_id: "acc-14",
            legal_reserve_account_id: "acc-130",
            other_reserves_account_id: null,
            dividend_account_id: "acc-471",
            directors_account_id: null,
        });
    });
});
