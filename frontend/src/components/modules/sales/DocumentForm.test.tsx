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
    within,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DocumentForm } from "./DocumentForm";

const mocks = vi.hoisted(() => ({
    id: undefined as string | undefined,
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    finalize: null as null | ((payload: unknown) => unknown),
    draft: null as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: mocks.id }),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/components/modules/peppol/lib/slice", () => ({
    peppolStatus: (payload: unknown) => ({ kind: "peppolStatus", payload }),
}));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        getQuote: action("getQuote"),
        getInvoice: action("getInvoice"),
        saveDocument: action("save"),
        finalizeDocument: action("finalize"),
        getSettings: action("settings"),
        getCustomer: action("customer"),
        getLineSource: action("lineSource"),
        listTaxes: action("taxes"),
        selectProducts: action("products"),
        selectServices: action("services"),
    };
});
vi.mock("@/components/modules/customers/lib/slice", () => ({
    select_list: () => ({ kind: "customers" }),
}));
// Plain selects instead of the searchable and styled lists, so tests can
// choose a value.
vi.mock("@/components/modules/accounting_shared/OptionCombobox", async () => {
    const { NativeSelect } = await import("./test_select");
    return { OptionCombobox: NativeSelect };
});
vi.mock("@/components/modules/accounting_shared/OptionSelect", async () => {
    const { NativeSelect } = await import("./test_select");
    return { OptionSelect: NativeSelect };
});

const TAXES = [
    {
        id: "tax-21",
        rate: "21",
        description: "Btw 21 %",
        is_rate_applicable: true,
        is_default: true,
        legal_text: null,
        status: "active",
    },
    {
        id: "tax-6",
        rate: "6",
        description: "Btw 6 %",
        is_rate_applicable: true,
        is_default: false,
        legal_text: null,
        status: "active",
    },
];

const CUSTOMERS: Record<string, object> = {
    "cust-business": {
        id: "cust-business",
        name: "Voorbeeld bv",
        email: "info@example.test",
        customer_type: "legal",
        language: "fr",
        payment_days: 14,
    },
    "cust-private": {
        id: "cust-private",
        name: "Jan Voorbeeld",
        email: null,
        customer_type: "natural",
        language: null,
        payment_days: null,
    },
};

// The draft as someone else left it: quantity 3 instead of 1.
const CHANGED_DRAFT = {
    id: "inv-1",
    number: null,
    year: null,
    display_number: null,
    kind: "invoice",
    customer_id: "cust-business",
    customer_name: "Voorbeeld bv",
    customer_type: "legal",
    language: "fr",
    status: "draft",
    notes: null,
    invoice_date: "2027-03-01",
    due_date: "2027-03-15",
    credited_invoice_id: null,
    credited_invoice_display_number: null,
    quote_id: null,
    structured_reference: null,
    journal_entry_id: null,
    journal_entry_display_number: null,
    finalized_at: null,
    finalized_by: null,
    total_net: "300.00",
    total_vat: "63.00",
    total: "363.00",
    created_by: "Test",
    created_at: "2027-03-01T10:00:00Z",
    updated_at: "version-2",
    lines: [
        {
            id: "line-1",
            line_no: 1,
            product_id: null,
            service_id: null,
            description: "Montage",
            quantity: "3.000",
            unit_price: "100.0000",
            discount_type: "none",
            discount_value: "0",
            tax_id: "tax-21",
            net: "300.00",
            vat_rate: "21",
            unit_price_incl: null,
            net_incl: null,
        },
    ],
    vat_breakdown: [],
};

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

function respond(action: { kind: string; payload?: { uuid?: string } }) {
    switch (action.kind) {
        case "customers":
            return ok([
                { value: "cust-business", title: "Voorbeeld bv" },
                { value: "cust-private", title: "Jan Voorbeeld" },
            ]);
        case "products":
            return ok([{ value: "prod-1", title: "Dakdrager" }]);
        case "services":
            return ok([]);
        case "taxes":
            return ok(TAXES);
        case "settings":
            return ok({
                payment_days: 30,
                quote_validity_days: 30,
                language: "nl",
                sales_journal_id: null,
                receivable_account_id: null,
                revenue_account_id: null,
                vat_account_id: null,
                updated_at: null,
            });
        case "customer":
            return ok(CUSTOMERS[action.payload?.uuid ?? ""]);
        case "peppolStatus":
            return ok({ enabled: false });
        case "lineSource":
            return ok({
                id: "prod-1",
                name: "Dakdrager",
                sale_price: "250.0000",
                default_price: null,
                default_tax_id: "tax-6",
            });
        case "getInvoice":
            return ok(mocks.draft ?? CHANGED_DRAFT);
        case "save":
            return ok({ id: "inv-1", updated_at: "version-1" });
        case "finalize":
            return mocks.finalize
                ? mocks.finalize(action.payload)
                : ok({ id: "inv-1" });
        default:
            return ok(null);
    }
}

function lineInputs(row: HTMLElement) {
    return {
        description: within(row).getByLabelText("Leírás"),
        quantity: within(row).getByLabelText("Mennyiség"),
        price: within(row).getByLabelText("Egységár (nettó)"),
    };
}

async function chooseCustomer(id: string) {
    await waitFor(() =>
        expect(screen.getByTestId("customer_id")).toHaveTextContent(
            "Voorbeeld bv",
        ),
    );
    fireEvent.change(screen.getByTestId("customer_id"), {
        target: { value: id },
    });
    await waitFor(() =>
        expect(screen.getByTestId("price-hint")).toBeInTheDocument(),
    );
}

async function fillLine(index: number, quantity: string, price: string) {
    await waitFor(() =>
        expect(screen.getByTestId(`tax_${index}`)).toHaveValue("tax-21"),
    );
    const row = screen.getAllByTestId("document-line")[index];
    const inputs = lineInputs(row);
    fireEvent.change(inputs.description, { target: { value: "Montage" } });
    fireEvent.change(inputs.quantity, { target: { value: quantity } });
    fireEvent.change(inputs.price, { target: { value: price } });
}

describe("document form", () => {
    beforeEach(() => {
        mocks.id = undefined;
        mocks.finalize = null;
        mocks.draft = null;
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation(
            (action: { kind: string; payload?: { uuid?: string } }) => ({
                unwrap: async () => respond(action),
            }),
        );
    });
    afterEach(cleanup);

    it("takes language and due date from the customer", async () => {
        render(<DocumentForm kind="invoice" />);
        fireEvent.change(document.getElementById("document_date")!, {
            target: { value: "2027-03-01" },
        });
        await chooseCustomer("cust-business");
        expect(screen.getByTestId("language")).toHaveValue("fr");
        expect(document.getElementById("end_date")).toHaveValue("2027-03-15");
        expect(screen.getByTestId("price-hint")).toHaveTextContent(
            "Céges vevő",
        );

        fireEvent.change(document.getElementById("document_date")!, {
            target: { value: "2027-04-01" },
        });
        expect(document.getElementById("end_date")).toHaveValue("2027-04-15");
    });

    it("uses the company defaults for a customer without its own", async () => {
        render(<DocumentForm kind="invoice" />);
        fireEvent.change(document.getElementById("document_date")!, {
            target: { value: "2027-03-01" },
        });
        await chooseCustomer("cust-private");
        expect(screen.getByTestId("language")).toHaveValue("nl");
        expect(document.getElementById("end_date")).toHaveValue("2027-03-31");
    });

    it("shows the totals and the VAT per rate while typing", async () => {
        render(<DocumentForm kind="quote" />);
        await chooseCustomer("cust-business");
        await fillLine(0, "2", "100");
        expect(screen.getAllByTestId("line-amount")[0]).toHaveTextContent(
            "200,00",
        );

        fireEvent.click(
            screen.getByRole("button", { name: /Tétel hozzáadása/ }),
        );
        await fillLine(1, "1", "50");
        fireEvent.change(screen.getByTestId("tax_1"), {
            target: { value: "tax-6" },
        });
        expect(screen.getByTestId("total-net")).toHaveTextContent("250,00");
        // 200 × 21 % + 50 × 6 %
        expect(screen.getByTestId("total")).toHaveTextContent("295,00");

        const second = screen.getAllByTestId("document-line")[1];
        fireEvent.click(
            within(second).getByRole("button", { name: "Tétel törlése" }),
        );
        expect(screen.getAllByTestId("document-line")).toHaveLength(1);
        expect(screen.getByTestId("total")).toHaveTextContent("242,00");
    });

    it("applies a discount as a percentage or an amount", async () => {
        render(<DocumentForm kind="quote" />);
        await chooseCustomer("cust-business");
        await fillLine(0, "2", "100");
        fireEvent.change(screen.getByTestId("discount_type_0"), {
            target: { value: "percent" },
        });
        fireEvent.change(screen.getByLabelText("Kedvezmény"), {
            target: { value: "10" },
        });
        expect(screen.getByTestId("total-net")).toHaveTextContent("180,00");

        fireEvent.change(screen.getByTestId("discount_type_0"), {
            target: { value: "amount" },
        });
        fireEvent.change(screen.getByLabelText("Kedvezmény"), {
            target: { value: "25" },
        });
        expect(screen.getByTestId("total-net")).toHaveTextContent("175,00");
    });

    it("shows amounts including VAT for a private customer", async () => {
        render(<DocumentForm kind="quote" />);
        await chooseCustomer("cust-private");
        expect(screen.getByTestId("price-hint")).toHaveTextContent(
            "Magánszemély vevő",
        );
        await fillLine(0, "2", "100");
        expect(screen.getAllByTestId("line-amount")[0]).toHaveTextContent(
            "242,00",
        );
        expect(screen.getByTestId("total-net")).toHaveTextContent("200,00");
    });

    it("shows unit price and amount discount incl. VAT to a private customer", async () => {
        render(<DocumentForm kind="quote" />);
        await chooseCustomer("cust-private");
        await fillLine(0, "2", "9,9999");
        expect(screen.getByTestId("unit-price-incl")).toHaveTextContent(
            "12,0999",
        );
        fireEvent.change(screen.getByTestId("discount_type_0"), {
            target: { value: "amount" },
        });
        fireEvent.change(screen.getByLabelText("Kedvezmény"), {
            target: { value: "10" },
        });
        expect(screen.getByTestId("discount-incl")).toHaveTextContent("12,10");
        // (19.9998 − 10) × 1.21 = 12.0978 → 12.10
        expect(screen.getAllByTestId("line-amount")[0]).toHaveTextContent(
            "12,10",
        );

        fireEvent.change(screen.getByTestId("discount_type_0"), {
            target: { value: "percent" },
        });
        expect(screen.queryByTestId("discount-incl")).not.toBeInTheDocument();
    });

    it("shows no incl. VAT hints to a business customer", async () => {
        render(<DocumentForm kind="quote" />);
        await chooseCustomer("cust-business");
        await fillLine(0, "1", "100");
        expect(screen.queryByTestId("unit-price-incl")).not.toBeInTheDocument();
    });

    it("keeps the rate of a VAT rate that is no longer active", async () => {
        mocks.id = "inv-1";
        mocks.draft = {
            ...CHANGED_DRAFT,
            lines: [
                {
                    ...CHANGED_DRAFT.lines[0],
                    tax_id: "tax-12-old",
                    tax_label: "Btw 12 % (oud)",
                    vat_rate: "12",
                },
            ],
        };
        render(<DocumentForm kind="invoice" />);
        await waitFor(() =>
            expect(screen.getByTestId("tax_0")).toHaveValue("tax-12-old"),
        );
        await waitFor(() =>
            expect(screen.getByTestId("tax_0")).toHaveTextContent("Btw 21 %"),
        );
        expect(screen.getByTestId("tax_0")).toHaveTextContent("Btw 12 % (oud)");
        expect(screen.getByTestId("inactive-tax")).toHaveTextContent(
            "már nem aktív",
        );
        // 300 + 12 %, not 0 % VAT
        expect(screen.getByTestId("total")).toHaveTextContent("336,00");

        fireEvent.change(screen.getByTestId("tax_0"), {
            target: { value: "tax-21" },
        });
        expect(screen.queryByTestId("inactive-tax")).not.toBeInTheDocument();
        expect(screen.getByTestId("total")).toHaveTextContent("363,00");
    });

    it("fills a line from the chosen product", async () => {
        render(<DocumentForm kind="quote" />);
        await chooseCustomer("cust-business");
        fireEvent.change(screen.getByTestId("source_0"), {
            target: { value: "product" },
        });
        await waitFor(() =>
            expect(screen.getByTestId("product_0")).toHaveTextContent(
                "Dakdrager",
            ),
        );
        fireEvent.change(screen.getByTestId("product_0"), {
            target: { value: "prod-1" },
        });
        const row = screen.getAllByTestId("document-line")[0];
        await waitFor(() =>
            expect(lineInputs(row).description).toHaveValue("Dakdrager"),
        );
        expect(lineInputs(row).price).toHaveValue("250");
        expect(screen.getByTestId("tax_0")).toHaveValue("tax-6");
    });

    it("saves, then makes final exactly the saved version", async () => {
        render(<DocumentForm kind="invoice" />);
        await chooseCustomer("cust-business");
        const finalize = screen.getByRole("button", {
            name: "Mentés és véglegesítés",
        });
        expect(finalize).toBeDisabled();
        await fillLine(0, "1", "100");
        expect(finalize).toBeEnabled();

        fireEvent.click(finalize);
        fireEvent.click(
            await screen.findByRole("button", { name: "Véglegesítés" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/szamla/reszletek/inv-1",
            ),
        );
        const kinds = mocks.dispatch.mock.calls.map(([action]) => action.kind);
        expect(kinds.indexOf("save")).toBeLessThan(kinds.indexOf("finalize"));
        const save = mocks.dispatch.mock.calls.find(
            ([action]) => action.kind === "save",
        )?.[0];
        expect(save.payload).toMatchObject({
            kind: "invoice",
            input: {
                id: null,
                customer_id: "cust-business",
                language: "fr",
                lines: [
                    {
                        description: "Montage",
                        quantity: "1",
                        unit_price: "100",
                        discount_type: "none",
                        tax_id: "tax-21",
                    },
                ],
            },
        });
        const final = mocks.dispatch.mock.calls.find(
            ([action]) => action.kind === "finalize",
        )?.[0];
        expect(final.payload).toEqual({
            kind: "invoice",
            id: "inv-1",
            updated_at: "version-1",
        });
    });

    it("reloads the draft when it changed in the meantime", async () => {
        mocks.finalize = () => ({ kind: "http_error", status: 409 });
        render(<DocumentForm kind="invoice" />);
        await chooseCustomer("cust-business");
        await fillLine(0, "1", "100");
        fireEvent.click(
            screen.getByRole("button", { name: "Mentés és véglegesítés" }),
        );
        fireEvent.click(
            await screen.findByRole("button", { name: "Véglegesítés" }),
        );
        await waitFor(() =>
            expect(
                mocks.dispatch.mock.calls.some(
                    ([action]) =>
                        action.kind === "getInvoice" &&
                        action.payload.uuid === "inv-1",
                ),
            ).toBe(true),
        );
        expect(mocks.navigate).not.toHaveBeenCalledWith(
            "/szamla/reszletek/inv-1",
        );
        await waitFor(() =>
            expect(screen.getByTestId("total-net")).toHaveTextContent("300,00"),
        );
    });
});
