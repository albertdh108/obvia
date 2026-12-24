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
import { DocumentView } from "./DocumentView";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    pdf: vi.fn(),
    document: null as unknown,
    peppol: { enabled: false } as unknown,
    inactive: [] as string[],
    customer: { id: "cust-1", email: "info@example.test" } as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "doc-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/components/modules/access/lib/modules", async (original) => ({
    ...(await original<
        typeof import("@/components/modules/access/lib/modules")
    >()),
    moduleActive: (_: unknown, module: string) =>
        !mocks.inactive.includes(module),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ claims: { tz: "Europe/Brussels" } }),
}));
vi.mock("./print", () => ({ openDocumentPdf: mocks.pdf }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        getQuote: action("getQuote"),
        getInvoice: action("getInvoice"),
        deleteDocument: action("delete"),
        finalizeDocument: action("finalize"),
        setQuoteStatus: action("setStatus"),
        quoteToInvoice: action("toInvoice"),
        confirmQuote: action("confirmQuote"),
        creditInvoice: action("credit"),
        getCustomer: action("customer"),
        sendDocument: action("send"),
    };
});

vi.mock("@/components/modules/peppol/lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        peppolStatus: action("peppolStatus"),
        sendPeppol: action("peppolSend"),
        refreshPeppol: action("peppolRefresh"),
        downloadXml: action("peppolXml"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const line = {
    id: "line-1",
    line_no: 1,
    product_id: null,
    service_id: null,
    description: "Montage",
    quantity: "2.000",
    unit_price: "100.0000",
    discount_type: "none",
    discount_value: "0",
    tax_id: "tax-21",
    net: "200.00",
    vat_rate: "21",
    unit_price_incl: null,
    net_incl: null,
};

const common = {
    id: "doc-1",
    year: 2027,
    customer_id: "cust-1",
    customer_name: "Voorbeeld bv",
    customer_type: "legal",
    language: "nl",
    notes: null,
    total_net: "200.00",
    total_vat: "42.00",
    total: "242.00",
    created_by: "Test",
    created_at: "2027-03-01T10:00:00Z",
    updated_at: "version-1",
    lines: [line],
    vat_breakdown: [
        {
            tax_id: "tax-21",
            description: "Btw 21 %",
            rate: "21",
            base: "200.00",
            vat: "42.00",
            legal_text: null,
        },
    ],
};

const invoice = (overrides: object) => ({
    ...common,
    kind: "invoice",
    number: 7,
    display_number: "2027/0007",
    status: "final",
    invoice_date: "2027-03-01",
    due_date: "2027-03-31",
    credited_invoice_id: null,
    credited_invoice_display_number: null,
    quote_id: null,
    structured_reference: "+++000/0000/07097+++",
    journal_entry_id: "je-1",
    journal_entry_display_number: "VER/2027/00007",
    finalized_at: "2027-03-01T11:00:00Z",
    finalized_by: "Test",
    ...overrides,
});

const quote = (overrides: object) => ({
    ...common,
    number: 3,
    display_number: "OFF/2027/00003",
    status: "issued",
    quote_date: "2027-03-01",
    valid_until: "2027-03-31",
    ...overrides,
});

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "getQuote":
        case "getInvoice":
            return ok(mocks.document);
        case "customer":
            return ok(mocks.customer);
        case "peppolStatus":
            return ok(mocks.peppol);
        case "toInvoice":
            return ok({ id: "inv-9" });
        case "confirmQuote":
            return ok({ id: "order-9" });
        case "credit":
            return ok({ id: "cn-1" });
        default:
            return ok(null);
    }
}

/** The last of the elements, e.g. the dialog's button after the page's. */
function last(elements: HTMLElement[]): HTMLElement {
    return elements[elements.length - 1];
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("document view", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.pdf.mockReset();
        mocks.peppol = { enabled: false };
        mocks.inactive = [];
        mocks.customer = { id: "cust-1", email: "info@example.test" };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("shows a final invoice read-only with its journal entry", async () => {
        mocks.document = invoice({});
        render(<DocumentView kind="invoice" />);
        expect(await screen.findByText("2027/0007")).toBeInTheDocument();
        expect(screen.getByText("+++000/0000/07097+++")).toBeInTheDocument();
        expect(
            screen.getByRole("link", { name: "VER/2027/00007" }),
        ).toHaveAttribute("href", "/konyveles/reszletek/je-1");
        expect(screen.getByTestId("view-total")).toHaveTextContent("242,00");
        expect(
            screen.queryByRole("button", { name: "Véglegesítés" }),
        ).not.toBeInTheDocument();
        expect(screen.queryByText("Szerkesztés")).not.toBeInTheDocument();

        fireEvent.click(screen.getByRole("button", { name: "PDF" }));
        expect(mocks.pdf).toHaveBeenCalledWith(
            mocks.dispatch,
            "invoice",
            "doc-1",
        );
    });

    it("makes a credit note from a final invoice", async () => {
        mocks.document = invoice({});
        render(<DocumentView kind="invoice" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Jóváírás készítése" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/szamla/modositas/cn-1",
            ),
        );
        expect(calls("credit")[0].payload).toEqual({ id: "doc-1" });
    });

    it("offers no credit note for a credit note", async () => {
        mocks.document = invoice({
            kind: "credit_note",
            credited_invoice_id: "inv-0",
            credited_invoice_display_number: "2027/0001",
        });
        render(<DocumentView kind="invoice" />);
        expect(await screen.findByText("2027/0007")).toBeInTheDocument();
        expect(
            screen.queryByRole("button", { name: "Jóváírás készítése" }),
        ).not.toBeInTheDocument();
        expect(screen.getByRole("link", { name: "2027/0001" })).toHaveAttribute(
            "href",
            "/szamla/reszletek/inv-0",
        );
    });

    it("sends the PDF to the customer's e-mail address", async () => {
        mocks.document = invoice({});
        render(<DocumentView kind="invoice" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Küldés e-mailben" }),
        );
        const to = await screen.findByLabelText("Címzett");
        expect(to).toHaveValue("info@example.test");
        fireEvent.change(to, { target: { value: "boekhouding@example.test" } });
        fireEvent.click(
            last(screen.getAllByRole("button", { name: "Küldés e-mailben" })),
        );
        await waitFor(() => expect(calls("send")).toHaveLength(1));
        expect(calls("send")[0].payload).toEqual({
            kind: "invoice",
            id: "doc-1",
            to: "boekhouding@example.test",
        });
        await waitFor(() =>
            expect(mocks.toast).toHaveBeenCalledWith({
                type: "success",
                title: "Az e-mail elküldve.",
            }),
        );
    });

    it("makes a draft final with the version it shows", async () => {
        mocks.document = invoice({
            status: "draft",
            number: null,
            display_number: null,
            structured_reference: null,
            journal_entry_id: null,
            journal_entry_display_number: null,
            updated_at: "version-4",
        });
        render(<DocumentView kind="invoice" />);
        expect(await screen.findByText("Szerkesztés")).toBeInTheDocument();
        expect(
            screen.queryByRole("button", { name: "Küldés e-mailben" }),
        ).not.toBeInTheDocument();
        fireEvent.click(screen.getByRole("button", { name: "Véglegesítés" }));
        const buttons = await screen.findAllByRole("button", {
            name: "Véglegesítés",
        });
        fireEvent.click(last(buttons));
        await waitFor(() => expect(calls("finalize")).toHaveLength(1));
        expect(calls("finalize")[0].payload).toEqual({
            kind: "invoice",
            id: "doc-1",
            updated_at: "version-4",
        });
    });

    it("asks to send via Peppol when the customer is on Peppol", async () => {
        mocks.peppol = { enabled: true };
        mocks.customer = {
            id: "cust-1",
            name: "Voorbeeld bv",
            customer_type: "legal",
            on_peppol: true,
        };
        mocks.document = invoice({
            status: "draft",
            number: null,
            display_number: null,
            updated_at: "version-5",
        });
        render(<DocumentView kind="invoice" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Véglegesítés" }),
        );
        const box = await screen.findByRole("checkbox", {
            name: "Küldés Peppolon",
        });
        await waitFor(() => expect(box).toBeChecked());
        const buttons = await screen.findAllByRole("button", {
            name: "Véglegesítés",
        });
        fireEvent.click(last(buttons));
        await waitFor(() => expect(calls("finalize")).toHaveLength(1));
        expect(calls("finalize")[0].payload).toEqual({
            kind: "invoice",
            id: "doc-1",
            updated_at: "version-5",
            send_peppol: true,
        });
    });

    it("neither asks nor sends via Peppol when the Peppol app is not active", async () => {
        // ADR 0017: the server ignores the request too.
        mocks.inactive = ["peppol"];
        mocks.peppol = { enabled: true };
        mocks.customer = {
            id: "cust-1",
            name: "Voorbeeld bv",
            customer_type: "legal",
            on_peppol: true,
        };
        mocks.document = invoice({
            status: "draft",
            number: null,
            display_number: null,
            updated_at: "version-6",
        });
        render(<DocumentView kind="invoice" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Véglegesítés" }),
        );
        const buttons = await screen.findAllByRole("button", {
            name: "Véglegesítés",
        });
        expect(
            screen.queryByRole("checkbox", { name: "Küldés Peppolon" }),
        ).not.toBeInTheDocument();
        fireEvent.click(last(buttons));
        await waitFor(() => expect(calls("finalize")).toHaveLength(1));
        expect(calls("finalize")[0].payload).toEqual({
            kind: "invoice",
            id: "doc-1",
            updated_at: "version-6",
        });
        expect(calls("peppolStatus")).toHaveLength(0);
    });

    it("does not ask about Peppol when Peppol is off", async () => {
        mocks.document = invoice({
            status: "draft",
            number: null,
            display_number: null,
        });
        render(<DocumentView kind="invoice" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Véglegesítés" }),
        );
        await screen.findAllByRole("button", { name: "Véglegesítés" });
        await waitFor(() => expect(calls("peppolStatus")).toHaveLength(1));
        expect(
            screen.queryByRole("checkbox", { name: "Küldés Peppolon" }),
        ).not.toBeInTheDocument();
    });

    it("shows a failed Peppol delivery and sends again", async () => {
        mocks.document = invoice({
            peppol_status: "failed",
            peppol_errors: [
                { message: "Buyer VAT number missing", rule: "BR-CO-09" },
            ],
            peppol_document_id: "pd-1",
        });
        render(<DocumentView kind="invoice" />);
        expect(await screen.findByTestId("peppol-status")).toHaveTextContent(
            "Sikertelen",
        );
        expect(screen.getByTestId("peppol-errors")).toHaveTextContent(
            "Buyer VAT number missing",
        );
        expect(
            screen.getByRole("button", { name: "UBL letöltése" }),
        ).toBeInTheDocument();
        fireEvent.click(
            screen.getByRole("button", { name: "Küldés Peppolon" }),
        );
        await waitFor(() => expect(calls("peppolSend")).toHaveLength(1));
        expect(calls("peppolSend")[0].payload).toEqual({ invoice_id: "doc-1" });
    });

    it("offers no Peppol sending once delivered", async () => {
        mocks.document = invoice({ peppol_status: "delivered" });
        render(<DocumentView kind="invoice" />);
        expect(await screen.findByTestId("peppol-status")).toHaveTextContent(
            "Kézbesítve",
        );
        expect(
            screen.queryByRole("button", { name: "Küldés Peppolon" }),
        ).not.toBeInTheDocument();
    });

    it("turns an issued quote into a draft invoice", async () => {
        mocks.document = quote({});
        render(<DocumentView kind="quote" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Számla készítése" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/szamla/modositas/inv-9",
            ),
        );
    });

    it("confirms an issued quote into an order", async () => {
        mocks.document = quote({});
        render(<DocumentView kind="quote" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Visszaigazolás" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/rendeles/reszletek/order-9",
            ),
        );
        expect(calls("confirmQuote")[0].payload).toEqual({ id: "doc-1" });
    });

    it("links the order of a confirmed quote and offers no second one", async () => {
        mocks.document = quote({
            status: "accepted",
            sales_order_id: "order-9",
            sales_order_display_number: "B2027/00001",
        });
        render(<DocumentView kind="quote" />);
        const link = await screen.findByText("B2027/00001");
        expect(link.closest("a")).toHaveAttribute(
            "href",
            "/rendeles/reszletek/order-9",
        );
        expect(
            screen.queryByRole("button", { name: "Visszaigazolás" }),
        ).not.toBeInTheDocument();
        expect(
            screen.queryByRole("button", { name: "Számla készítése" }),
        ).not.toBeInTheDocument();
    });

    it("records that the customer accepted the quote", async () => {
        mocks.document = quote({});
        render(<DocumentView kind="quote" />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Elfogadva" }),
        );
        await waitFor(() => expect(calls("setStatus")).toHaveLength(1));
        expect(calls("setStatus")[0].payload).toEqual({
            id: "doc-1",
            status: "accepted",
        });
    });

    it("shows the server's rounding of prices incl. VAT", async () => {
        mocks.document = quote({
            customer_type: "natural",
            lines: [
                {
                    ...line,
                    quantity: "1.000",
                    unit_price: "9.9999",
                    discount_type: "amount",
                    discount_value: "1.0000",
                    net: "9.00",
                    unit_price_incl: "12.10",
                    net_incl: "10.89",
                },
            ],
        });
        render(<DocumentView kind="quote" />);
        const [row] = await screen.findAllByTestId("view-line");
        const cells = row.querySelectorAll("td");
        // unit price, discount and amount incl. VAT: 12.10 − 1.21 = 10.89
        expect(cells[2]).toHaveTextContent("12,10");
        expect(cells[3]).toHaveTextContent("1,21");
        expect(cells[5]).toHaveTextContent("10,89");
    });

    it("keeps a percentage discount a percentage", async () => {
        mocks.document = quote({
            customer_type: "natural",
            lines: [
                {
                    ...line,
                    discount_type: "percent",
                    discount_value: "10.0000",
                    net: "180.00",
                },
            ],
        });
        render(<DocumentView kind="quote" />);
        const [row] = await screen.findAllByTestId("view-line");
        expect(row.querySelectorAll("td")[3]).toHaveTextContent("10 %");
    });

    it("shows prices including VAT for a private customer", async () => {
        mocks.document = quote({ customer_type: "natural" });
        render(<DocumentView kind="quote" />);
        expect(
            await screen.findByText(
                "Magánszemély vevő: az árak az áfát tartalmazzák.",
            ),
        ).toBeInTheDocument();
        const [row] = screen.getAllByTestId("view-line");
        expect(row).toHaveTextContent("121,00");
        expect(row).toHaveTextContent("242,00");
    });
});
