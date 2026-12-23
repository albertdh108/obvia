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
import View from "./View";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    invoice: null as unknown,
    // The user's permissions; null: everything.
    permissions: null as string[] | null,
}));

vi.mock(
    "@/components/modules/access/lib/use_access",
    async (importOriginal) => ({
        ...(await importOriginal<
            typeof import("@/components/modules/access/lib/use_access")
        >()),
        useCan: (module: string, action: string) =>
            mocks.permissions === null ||
            mocks.permissions.includes(`${module}:${action}`),
    }),
);

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "p-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
// The customs declarations of the invoice have tests of their own.
vi.mock("@/components/modules/import_declarations/OfPurchase", () => ({
    default: () => null,
}));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ claims: { tz: "Europe/Brussels" } }),
}));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        get: action("get"),
        remove: action("remove"),
        finalize: action("finalize"),
        credit: action("credit"),
        getAttachment: action("getAttachment"),
        uploadAttachment: action("upload"),
        removeAttachment: action("removeAttachment"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const invoice = (overrides: object) => ({
    id: "p-1",
    kind: "invoice",
    number: 4,
    year: 2027,
    display_number: "AAN/2027/00004",
    supplier_id: "sup-1",
    supplier_name: "Leverancier bv",
    supplier_number: "F-123",
    invoice_date: "2027-03-01",
    due_date: "2027-03-31",
    reverse_charge: false,
    status: "final",
    credited_invoice_id: null,
    credited_invoice_display_number: null,
    total_net: "200.00",
    total_vat: "42.00",
    total_deductible_vat: "21.00",
    total: "242.00",
    journal_entry_id: "je-1",
    journal_entry_display_number: "AAN/2027/00009",
    notes: null,
    created_by: "Test",
    created_at: "2027-03-01T10:00:00Z",
    updated_at: "version-1",
    lines: [
        {
            id: "l-1",
            line_no: 1,
            description: "Huur",
            quantity: "1.000",
            unit_price: "200.0000",
            tax_id: "tax-21",
            vat_rate: "21",
            deductible_percent: "50.00",
            expense_account_id: "acc-61",
            expense_account: "610000 Huur",
            net: "200.00",
        },
    ],
    vat_breakdown: [
        {
            tax_id: "tax-21",
            description: "Btw 21 %",
            rate: "21",
            base: "200.00",
            vat: "42.00",
            deductible_vat: "21.00",
        },
    ],
    attachments: [
        {
            id: "att-1",
            file_name: "factuur.pdf",
            content_type: "application/pdf",
            size: 1234,
            created_at: "2027-03-01T10:00:00Z",
        },
    ],
    ...overrides,
});

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "get":
            return ok(mocks.invoice);
        case "credit":
            return ok({ id: "cn-1", updated_at: "v1" });
        case "upload":
            return { kind: "success", status: 201, data: true };
        default:
            return ok(null);
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("purchase invoice view", () => {
    beforeEach(() => {
        mocks.permissions = null;
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("shows a final invoice read-only with its posting and attachment", async () => {
        mocks.invoice = invoice({});
        render(<View />);
        expect(await screen.findByText("AAN/2027/00004")).toBeInTheDocument();
        expect(screen.getByText("F-123")).toBeInTheDocument();
        expect(
            screen.getByRole("link", { name: "AAN/2027/00009" }),
        ).toHaveAttribute("href", "/konyveles/reszletek/je-1");
        expect(screen.getByText("610000 Huur")).toBeInTheDocument();
        expect(screen.getByTestId("view-total")).toHaveTextContent("242,00");
        expect(screen.getByText("factuur.pdf")).toBeInTheDocument();
        expect(
            screen.queryByTestId("attachment-input"),
        ).not.toBeInTheDocument();
        expect(screen.queryByText("Szerkesztés")).not.toBeInTheDocument();
        expect(screen.queryByTestId("view-payable")).not.toBeInTheDocument();

        fireEvent.click(
            screen.getByRole("button", { name: "Jóváírás készítése" }),
        );
        // The supplier's credit note number is asked first.
        fireEvent.change(
            screen.getByLabelText("A szállító jóváírásának száma"),
            { target: { value: "CN-17" } },
        );
        fireEvent.click(screen.getByRole("button", { name: "Létrehozás" }));
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/bejovo-szamla/modositas/cn-1",
            ),
        );
        expect(calls("credit")[0].payload).toEqual({
            id: "p-1",
            supplier_number: "CN-17",
        });
    });

    it("shows the payment status and the payments", async () => {
        mocks.invoice = invoice({
            open_amount: "42.00",
            payment_status: "partial",
            payments: [
                {
                    entry_date: "2027-03-15",
                    statement_display_number: "BNK/2027/003",
                    amount: "200.00",
                },
            ],
        });
        render(<View />);
        expect(await screen.findByTestId("payment-status")).toHaveTextContent(
            "Részben fizetve",
        );
        expect(screen.getByTestId("payments")).toHaveTextContent(
            "BNK/2027/003",
        );
        expect(screen.getByTestId("payments")).toHaveTextContent("200,00");
    });

    it("marks an invoice received via Peppol and a total difference", async () => {
        mocks.invoice = invoice({
            status: "draft",
            peppol_received: true,
            peppol_total_difference: "0.02",
        });
        render(<View />);
        expect(await screen.findByTestId("peppol-received")).toHaveTextContent(
            "Peppolon érkezett",
        );
        expect(screen.getByTestId("peppol-difference")).toHaveTextContent(
            "0,02",
        );
    });

    it("shows the booking date of a late invoice", async () => {
        mocks.invoice = invoice({ booking_date: "2027-04-01" });
        render(<View />);
        const booked = await screen.findByTestId("booked-on");
        expect(booked).toHaveTextContent("2027. 04. 01.");
        expect(booked).toHaveTextContent("lezárt áfaidőszakba");
    });

    it("shows no booking date when it is the invoice date", async () => {
        mocks.invoice = invoice({ booking_date: "2027-03-01" });
        render(<View />);
        await screen.findByText("AAN/2027/00009");
        expect(screen.queryByTestId("booked-on")).toBeNull();
    });

    it("shows what is owed under reverse charge", async () => {
        mocks.invoice = invoice({ reverse_charge: true });
        render(<View />);
        expect(await screen.findByTestId("view-payable")).toHaveTextContent(
            "200,00",
        );
    });

    it("uploads and removes attachments of a draft", async () => {
        mocks.invoice = invoice({
            status: "draft",
            display_number: null,
            journal_entry_id: null,
        });
        render(<View />);
        const input = await screen.findByTestId("attachment-input");
        const file = new File(["%PDF"], "nieuw.pdf", {
            type: "application/pdf",
        });
        fireEvent.change(input, { target: { files: [file] } });
        await waitFor(() => expect(calls("upload")).toHaveLength(1));
        expect(calls("upload")[0].payload).toEqual({
            purchaseInvoiceId: "p-1",
            file,
        });
        await waitFor(() => expect(calls("get")).toHaveLength(2));

        fireEvent.click(
            screen.getByRole("button", { name: /factuur\.pdf/ })
                .nextElementSibling as HTMLElement,
        );
        await waitFor(() =>
            expect(calls("removeAttachment")[0]?.payload).toEqual({
                uuid: "att-1",
            }),
        );
    });

    it("refuses a file over 10 MB without sending it", async () => {
        mocks.invoice = invoice({ status: "draft" });
        render(<View />);
        const input = await screen.findByTestId("attachment-input");
        const big = new File(["x"], "groot.pdf", { type: "application/pdf" });
        Object.defineProperty(big, "size", { value: 11 * 1024 * 1024 });
        fireEvent.change(input, { target: { files: [big] } });
        await waitFor(() => expect(mocks.toast).toHaveBeenCalled());
        expect(calls("upload")).toHaveLength(0);
    });

    it("shows the aankoper no finalize, only what his role allows", async () => {
        mocks.invoice = invoice({ status: "draft", journal_entry_id: null });
        mocks.permissions = [
            "purchase_invoices:view",
            "purchase_invoices:create",
            "purchase_invoices:update",
            "purchase_invoices:delete",
        ];
        render(<View />);
        expect(await screen.findByText("AAN/2027/00004")).toBeInTheDocument();
        expect(screen.getByText("Szerkesztés")).toBeInTheDocument();
        expect(
            screen.getByRole("button", { name: "Törlés" }),
        ).toBeInTheDocument();
        expect(
            screen.queryByRole("button", { name: "Véglegesítés" }),
        ).not.toBeInTheDocument();
    });

    it("shows a reader no buttons that change the invoice", async () => {
        mocks.invoice = invoice({ status: "draft", journal_entry_id: null });
        mocks.permissions = ["purchase_invoices:view"];
        render(<View />);
        expect(await screen.findByText("AAN/2027/00004")).toBeInTheDocument();
        for (const name of ["Szerkesztés", "Törlés", "Véglegesítés"]) {
            expect(screen.queryByText(name)).not.toBeInTheDocument();
        }
        expect(
            screen.queryByTestId("attachment-input"),
        ).not.toBeInTheDocument();
    });
});
