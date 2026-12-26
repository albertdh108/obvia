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
import Edit from "./Edit";

const mocks = vi.hoisted(() => ({
    id: undefined as string | undefined,
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    finalize: null as null | (() => unknown),
    draft: null as unknown,
    countriesLoaded: true,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: mocks.id }),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
// A Belgian company; the EU list may still be loading.
vi.mock(
    "@/components/modules/countries/lib/use_company_pack",
    async (importOriginal) => ({
        ...(await importOriginal<
            typeof import("@/components/modules/countries/lib/use_company_pack")
        >()),
        useCompanyPack: () => ({ country: "BE" }),
    }),
);
vi.mock(
    "@/components/modules/countries/lib/use_countries",
    async (importOriginal) => {
        const { COUNTRIES } = await import("@/test/countries");
        return {
            ...(await importOriginal<
                typeof import("@/components/modules/countries/lib/use_countries")
            >()),
            useCountries: () => (mocks.countriesLoaded ? COUNTRIES : null),
        };
    },
);
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        get: action("get"),
        save: action("save"),
        finalize: action("finalize"),
    };
});
vi.mock("@/components/modules/sales/lib/slice", () => ({
    listTaxes: () => ({ kind: "taxes" }),
    getSettings: () => ({ kind: "settings" }),
}));
vi.mock("@/components/modules/customers/lib/slice", () => ({
    select_list: (payload: unknown) => ({ kind: "suppliers", payload }),
    get_full: (payload: { uuid: string }) => ({ kind: "contact", payload }),
}));
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: () => ({ kind: "accounts" }),
}));
vi.mock("@/components/modules/accounting_shared/OptionCombobox", async () => {
    const { NativeSelect } =
        await import("@/components/modules/sales/test_select");
    return { OptionCombobox: NativeSelect };
});
vi.mock("@/components/modules/accounting_shared/OptionSelect", async () => {
    const { NativeSelect } =
        await import("@/components/modules/sales/test_select");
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
];

const CONTACTS: Record<string, object> = {
    "sup-nl": {
        id: "sup-nl",
        name: "Leverancier NL",
        payment_days: 14,
        expense_account_id: "acc-604",
        billing_address: { country_code: "NL" },
    },
    "sup-be": {
        id: "sup-be",
        name: "Leverancier BE",
        payment_days: null,
        expense_account_id: null,
        billing_address: { country_code: "BE" },
    },
};

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

function respond(action: { kind: string; payload?: { uuid?: string } }) {
    switch (action.kind) {
        case "taxes":
            return ok(TAXES);
        case "settings":
            return ok({ payment_days: 30, language: "nl" });
        case "suppliers":
            return ok([
                { value: "sup-nl", title: "Leverancier NL" },
                { value: "sup-be", title: "Leverancier BE" },
            ]);
        case "accounts":
            return ok([
                { value: "acc-604", title: "604000 Aankopen" },
                { value: "acc-61", title: "610000 Diensten" },
            ]);
        case "contact":
            return ok(CONTACTS[action.payload?.uuid ?? ""]);
        case "get":
            return ok(mocks.draft);
        case "save":
            return ok({ id: "p-1", updated_at: "v1" });
        case "finalize":
            return mocks.finalize ? mocks.finalize() : ok(null);
        default:
            return ok(null);
    }
}

const saves = () =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === "save");

async function fillLine(price: string) {
    fireEvent.change(screen.getByLabelText("Leírás"), {
        target: { value: "Onderdelen" },
    });
    fireEvent.change(screen.getAllByLabelText("Egységár (nettó)")[0], {
        target: { value: price },
    });
}

describe("purchase invoice form", () => {
    beforeEach(() => {
        mocks.id = undefined;
        mocks.finalize = null;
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

    it("asks only suppliers for the choice", async () => {
        render(<Edit />);
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "suppliers",
                payload: { role: "supplier" },
            }),
        );
    });

    it("takes term, expense account and reverse charge from an EU supplier", async () => {
        render(<Edit />);
        const supplier = await screen.findByTestId("supplier_id");
        await screen.findByText("Leverancier NL");
        fireEvent.change(supplier, { target: { value: "sup-nl" } });
        await waitFor(() =>
            expect(screen.getByLabelText("Fordított adózás")).toBeChecked(),
        );
        fireEvent.change(screen.getByLabelText("Beszállító számlaszáma"), {
            target: { value: "NL-77" },
        });
        fireEvent.change(screen.getByLabelText("Számla dátuma"), {
            target: { value: "2027-03-01" },
        });
        await fillLine("100");
        expect(screen.getByTestId("expense_account_0")).toHaveValue("acc-604");
        expect(screen.getByTestId("total-payable")).toHaveTextContent("100,00");
        expect(screen.getByTestId("total-deductible")).toHaveTextContent(
            "21,00",
        );

        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(saves()).toHaveLength(1));
        expect(saves()[0].payload.input).toEqual({
            id: null,
            supplier_id: "sup-nl",
            supplier_number: "NL-77",
            invoice_date: "2027-03-01",
            due_date: "2027-03-15",
            // Not set by the user: the server decides by the invoice date.
            reverse_charge: null,
            notes: "",
            payment_reference: "",
            currency_code: "",
            currency_rate: "",
            lines: [
                {
                    description: "Onderdelen",
                    quantity: "1",
                    unit_price: "100",
                    tax_id: "tax-21",
                    deductible_percent: "100",
                    expense_account_id: "acc-604",
                    purchase_order_line_id: null,
                },
            ],
        });
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/bejovo-szamla/reszletek/p-1",
            ),
        );
    });

    it("never shows reverse charge off while the EU list is loading", async () => {
        mocks.countriesLoaded = false;
        try {
            render(<Edit />);
            await screen.findByText("Leverancier NL");
            fireEvent.change(screen.getByTestId("supplier_id"), {
                target: { value: "sup-nl" },
            });
            await waitFor(() =>
                expect(
                    screen.getByLabelText("Fordított adózás"),
                ).toBeDisabled(),
            );
            fireEvent.change(screen.getByLabelText("Beszállító számlaszáma"), {
                target: { value: "NL-78" },
            });
            await fillLine("100");
            fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
            await waitFor(() => expect(saves()).toHaveLength(1));
            expect(saves()[0].payload.input.reverse_charge).toBeNull();
        } finally {
            mocks.countriesLoaded = true;
        }
    });

    it("counts only the deductible part of the VAT", async () => {
        render(<Edit />);
        await screen.findByText("Leverancier BE");
        fireEvent.change(screen.getByTestId("supplier_id"), {
            target: { value: "sup-be" },
        });
        await fillLine("100");
        fireEvent.change(screen.getByLabelText("Levonható %"), {
            target: { value: "50" },
        });
        expect(screen.getByLabelText("Fordított adózás")).not.toBeChecked();
        expect(screen.getByTestId("total")).toHaveTextContent("121,00");
        expect(screen.getByTestId("total-deductible")).toHaveTextContent(
            "10,50",
        );
        expect(screen.queryByTestId("total-payable")).not.toBeInTheDocument();
    });

    it("reloads the draft when it changed before making it final", async () => {
        mocks.finalize = () => ({ kind: "http_error", status: 409 });
        mocks.draft = {
            id: "p-1",
            kind: "invoice",
            supplier_id: "sup-be",
            supplier_name: "Leverancier BE",
            supplier_number: "BE-1",
            invoice_date: "2027-03-01",
            due_date: "2027-03-31",
            reverse_charge: false,
            status: "draft",
            total_net: "300.00",
            total_vat: "63.00",
            total_deductible_vat: "63.00",
            total: "363.00",
            notes: null,
            updated_at: "v2",
            lines: [
                {
                    id: "l-1",
                    line_no: 1,
                    description: "Gewijzigd",
                    quantity: "3.000",
                    unit_price: "100.0000",
                    tax_id: "tax-21",
                    vat_rate: "21",
                    deductible_percent: "100.00",
                    expense_account_id: "acc-61",
                    net: "300.00",
                },
            ],
        };
        render(<Edit />);
        await screen.findByText("Leverancier BE");
        fireEvent.change(screen.getByTestId("supplier_id"), {
            target: { value: "sup-be" },
        });
        fireEvent.change(screen.getByLabelText("Beszállító számlaszáma"), {
            target: { value: "BE-1" },
        });
        await fillLine("100");
        fireEvent.change(screen.getByTestId("expense_account_0"), {
            target: { value: "acc-61" },
        });
        fireEvent.click(
            screen.getByRole("button", { name: /mentés és véglegesítés/i }),
        );
        const buttons = await screen.findAllByRole("button", {
            name: "Véglegesítés",
        });
        fireEvent.click(buttons[buttons.length - 1]);
        await waitFor(() =>
            expect(screen.getByLabelText("Leírás")).toHaveValue("Gewijzigd"),
        );
        expect(mocks.navigate).not.toHaveBeenCalled();
    });
});
