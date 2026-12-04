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
import PeppolInbox from "./Inbox";
import { CustomerPeppolRows } from "./CustomerPeppolRows";
import { PeppolSetupPanel } from "./PeppolSetupPanel";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    answers: {} as Record<string, unknown>,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ claims: { tz: "Europe/Brussels" } }),
}));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        peppolStatus: action("status"),
        registerCompany: action("register"),
        verifyCustomer: action("verify"),
        fetchPeppol: action("fetch"),
        peppolInbox: action("inbox"),
        retryImport: action("retry"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map((call) => call[0] as { kind: string; payload: unknown })
        .filter((action) => action.kind === kind);

describe("peppol screens", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.answers = {};
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => ok(mocks.answers[action.kind] ?? {}),
        }));
    });
    afterEach(cleanup);

    it("lists received documents that need attention and retries one", async () => {
        mocks.answers.inbox = [
            {
                id: "in-1",
                received_at: "2027-02-01T09:00:00Z",
                counterparty_id: "0208:0876543270",
                supplier_name: "Voorbeeld leverancier",
                document_number: "F-17",
                reason: "Geen btw-tarief van 6 %",
            },
        ];
        render(<PeppolInbox />);
        const row = await screen.findByTestId("inbox-row");
        expect(row).toHaveTextContent("Voorbeeld leverancier");
        expect(row).toHaveTextContent("F-17");
        expect(row).toHaveTextContent("Geen btw-tarief van 6 %");
        fireEvent.click(screen.getByRole("button", { name: "Újra" }));
        await waitFor(() => expect(calls("retry")).toHaveLength(1));
        expect(calls("retry")[0].payload).toEqual({ id: "in-1" });
        await waitFor(() => expect(calls("inbox")).toHaveLength(2));
    });

    it("says so when nothing waits and fetches on request", async () => {
        mocks.answers.inbox = [];
        render(<PeppolInbox />);
        expect(await screen.findByTestId("inbox-empty")).toBeInTheDocument();
        fireEvent.click(screen.getByRole("button", { name: "Lekérés most" }));
        await waitFor(() => expect(calls("fetch")).toHaveLength(1));
    });

    it("checks whether a customer is on Peppol", async () => {
        mocks.answers.verify = {
            on_peppol: true,
            peppol_id: "0208:0876543270",
            peppol_checked_at: "2027-01-02T10:00:00Z",
        };
        render(
            <table>
                <tbody>
                    <CustomerPeppolRows
                        customerId="cust-1"
                        initial={{
                            on_peppol: null,
                            peppol_id: null,
                            peppol_checked_at: null,
                        }}
                    />
                </tbody>
            </table>,
        );
        expect(screen.getByTestId("on-peppol")).toHaveTextContent(
            "még nem ellenőrizve",
        );
        fireEvent.click(screen.getByRole("button", { name: "Ellenőrzés" }));
        await waitFor(() =>
            expect(screen.getByTestId("on-peppol")).toHaveTextContent("igen"),
        );
        expect(calls("verify")[0].payload).toEqual({ customer_id: "cust-1" });
        expect(screen.getByText("0208:0876543270")).toBeInTheDocument();
    });

    it("shows the playground and registers the company", async () => {
        mocks.answers.status = {
            enabled: false,
            provider: "Recommand",
            playground: true,
            company_registered: false,
            own_peppol_id: "0208:0876543270",
            verification_url: null,
        };
        mocks.answers.register = {
            verification_url: "https://example.test/verify",
        };
        render(<PeppolSetupPanel />);
        expect(await screen.findByTestId("peppol-mode")).toHaveTextContent(
            "Tesztkörnyezet",
        );
        fireEvent.click(
            screen.getByRole("button", { name: "Cég regisztrálása" }),
        );
        const link = await screen.findByRole("link", {
            name: "Igazolás megnyitása",
        });
        expect(link).toHaveAttribute("href", "https://example.test/verify");
    });
});
