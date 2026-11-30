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
import Edit from "./Edit";

const mocks = vi.hoisted(() => ({
    id: undefined as string | undefined,
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: mocks.id }),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => ({
    get: (payload: unknown) => ({ kind: "get", payload }),
    save: (payload: unknown) => ({ kind: "save", payload }),
    post: (payload: unknown) => ({ kind: "post", payload }),
}));
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: () => ({ kind: "accounts" }),
}));
vi.mock("@/components/modules/journals/lib/slice", () => ({
    select_list: () => ({ kind: "journals" }),
}));
vi.mock("@/components/modules/customers/lib/slice", () => ({
    select_list: () => ({ kind: "customers" }),
}));
// A plain select instead of the searchable list, so tests can choose a value.
vi.mock("@/components/modules/accounting_shared/OptionCombobox", () => ({
    OptionCombobox: ({
        id,
        options,
        value,
        onChange,
    }: {
        id: string;
        options: { value: string; title: string }[];
        value: string;
        onChange: (value: string) => void;
    }) => (
        <select
            data-testid={id}
            value={value}
            onChange={(e) => onChange(e.target.value)}
        >
            <option value="" />
            {options.map((option) => (
                <option key={option.value} value={option.value}>
                    {option.title}
                </option>
            ))}
        </select>
    ),
}));

const options: Record<string, { value: string; title: string }[]> = {
    accounts: [
        { value: "acc-400", title: "400000 Handelsdebiteuren" },
        { value: "acc-700", title: "700000 Verkopen" },
    ],
    journals: [{ value: "jr-1", title: "VER Verkopen" }],
    customers: [],
};

function respond(action: { kind: string; payload?: unknown }) {
    if (action.kind in options) {
        return {
            kind: "success",
            status: 200,
            data: { data: options[action.kind] },
        };
    }
    if (action.kind === "save") {
        return {
            kind: "success",
            status: 200,
            data: { data: { id: "entry-1", updated_at: "version-1" } },
        };
    }
    return { kind: "success", status: 200, data: { data: null } };
}

const draft = {
    id: "entry-2",
    journal_id: "jr-old",
    journal_code: "OLD",
    journal_name: "Oud dagboek",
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
    updated_at: "version-2",
    total_debit: "10.00",
    total_credit: "10.00",
    lines: [
        {
            id: "l1",
            line_no: 1,
            account_id: "acc-old",
            account_code: "499999",
            account_name: "Oude rekening",
            description: "",
            debit: "10.00",
            credit: "0.00",
            customer_id: "cust-old",
            customer_name: "Oude klant",
        },
        {
            id: "l2",
            line_no: 2,
            account_id: "acc-700",
            account_code: "700000",
            account_name: "Verkopen",
            description: "",
            debit: "0.00",
            credit: "10.00",
            customer_id: null,
            customer_name: null,
        },
    ],
};

function amountInputs(row: HTMLElement) {
    return {
        debit: within(row).getByLabelText("Tartozik"),
        credit: within(row).getByLabelText("Követel"),
    };
}

async function fillBalancedEntry() {
    await waitFor(() =>
        expect(screen.getByTestId("journal_id")).toHaveTextContent(
            "VER Verkopen",
        ),
    );
    fireEvent.change(screen.getByTestId("journal_id"), {
        target: { value: "jr-1" },
    });
    fireEvent.change(screen.getByLabelText("Dátum"), {
        target: { value: "2027-01-15" },
    });
    const [first, second] = screen.getAllByTestId("entry-line");
    fireEvent.change(screen.getByTestId("account_0"), {
        target: { value: "acc-400" },
    });
    fireEvent.change(amountInputs(first).debit, {
        target: { value: "121,00" },
    });
    fireEvent.change(screen.getByTestId("account_1"), {
        target: { value: "acc-700" },
    });
    fireEvent.change(amountInputs(second).credit, { target: { value: "121" } });
}

describe("journal entry form", () => {
    beforeEach(() => {
        mocks.id = undefined;
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("adds and removes lines and keeps the totals", async () => {
        render(<Edit />);
        expect(screen.getAllByTestId("entry-line")).toHaveLength(2);
        fireEvent.click(screen.getByRole("button", { name: /Sor hozzáadása/ }));
        expect(screen.getAllByTestId("entry-line")).toHaveLength(3);

        const [first, second] = screen.getAllByTestId("entry-line");
        fireEvent.change(amountInputs(first).debit, {
            target: { value: "121" },
        });
        fireEvent.change(amountInputs(second).credit, {
            target: { value: "100" },
        });
        expect(screen.getByTestId("total-debit")).toHaveTextContent("121,00");
        expect(screen.getByTestId("total-credit")).toHaveTextContent("100,00");
        expect(screen.getByTestId("difference")).toHaveTextContent("21,00");

        const third = screen.getAllByTestId("entry-line")[2];
        fireEvent.click(
            within(third).getByRole("button", { name: "Sor törlése" }),
        );
        expect(screen.getAllByTestId("entry-line")).toHaveLength(2);
    });

    it("keeps posting disabled until the entry balances", async () => {
        render(<Edit />);
        const post = screen.getByRole("button", { name: "Könyvelés" });
        expect(post).toBeDisabled();
        await fillBalancedEntry();
        expect(screen.getByTestId("difference")).toHaveTextContent("");
        expect(post).toBeEnabled();

        const [, second] = screen.getAllByTestId("entry-line");
        fireEvent.change(amountInputs(second).credit, {
            target: { value: "120" },
        });
        expect(post).toBeDisabled();
    });

    it("clears the other amount of a line when one is typed", async () => {
        render(<Edit />);
        const [first] = screen.getAllByTestId("entry-line");
        fireEvent.change(amountInputs(first).debit, { target: { value: "5" } });
        fireEvent.change(amountInputs(first).credit, {
            target: { value: "7" },
        });
        expect(amountInputs(first).debit).toHaveValue("");
        expect(amountInputs(first).credit).toHaveValue("7");
    });

    it("saves a draft with the lines as the API expects", async () => {
        render(<Edit />);
        await fillBalancedEntry();
        fireEvent.click(
            screen.getByRole("button", { name: "Mentés tervezetként" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/konyveles/reszletek/entry-1",
            ),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "save",
            payload: {
                input: {
                    id: null,
                    journal_id: "jr-1",
                    entry_date: "2027-01-15",
                    description: "",
                    lines: [
                        {
                            account_id: "acc-400",
                            description: "",
                            debit: "121.00",
                            credit: "0.00",
                            customer_id: null,
                        },
                        {
                            account_id: "acc-700",
                            description: "",
                            debit: "0.00",
                            credit: "121.00",
                            customer_id: null,
                        },
                    ],
                },
            },
        });
    });

    it("posts after the confirmation", async () => {
        render(<Edit />);
        await fillBalancedEntry();
        fireEvent.click(screen.getByRole("button", { name: "Könyvelés" }));
        const buttons = await screen.findAllByRole("button", {
            name: "Könyvelés",
        });
        fireEvent.click(buttons[buttons.length - 1]);
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/konyveles/reszletek/entry-1",
            ),
        );
        const kinds = mocks.dispatch.mock.calls.map(
            ([action]) => (action as { kind: string }).kind,
        );
        expect(kinds.slice(-2)).toEqual(["save", "post"]);
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "post",
            payload: { id: "entry-1", updated_at: "version-1" },
        });
    });

    it("shows the errors of the lines from the server", async () => {
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "save"
                    ? {
                          kind: "http_error",
                          status: 422,
                          body: {
                              error: {
                                  message: "Invalid",
                                  fields: {
                                      lines: "Nincs egyensúlyban",
                                      line_errors: [
                                          null,
                                          { account_id: "Inaktív számla" },
                                      ],
                                  },
                              },
                          },
                      }
                    : respond(action),
        }));
        render(<Edit />);
        await fillBalancedEntry();
        fireEvent.click(
            screen.getByRole("button", { name: "Mentés tervezetként" }),
        );
        expect(
            await screen.findByText("Nincs egyensúlyban"),
        ).toBeInTheDocument();
        expect(screen.getByText("Inaktív számla")).toBeInTheDocument();
        expect(mocks.navigate).not.toHaveBeenCalled();
    });

    it("posts the version returned by the save, after reloading when the save does not return it", async () => {
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "save"
                    ? {
                          kind: "success",
                          status: 200,
                          data: { data: { id: "entry-2" } },
                      }
                    : action.kind === "get"
                      ? { kind: "success", status: 200, data: { data: draft } }
                      : respond(action),
        }));
        render(<Edit />);
        await fillBalancedEntry();
        fireEvent.click(screen.getByRole("button", { name: "Könyvelés" }));
        const buttons = await screen.findAllByRole("button", {
            name: "Könyvelés",
        });
        fireEvent.click(buttons[buttons.length - 1]);
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "post",
                payload: { id: "entry-2", updated_at: "version-2" },
            }),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "get",
            payload: { uuid: "entry-2" },
        });
    });

    it("reloads the entry when it changed before posting (409)", async () => {
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "post"
                    ? {
                          kind: "http_error",
                          status: 409,
                          body: {
                              error: {
                                  message: "A tétel időközben megváltozott",
                              },
                          },
                      }
                    : action.kind === "get"
                      ? {
                            kind: "success",
                            status: 200,
                            data: { data: { ...draft, id: "entry-1" } },
                        }
                      : respond(action),
        }));
        render(<Edit />);
        await fillBalancedEntry();
        fireEvent.click(screen.getByRole("button", { name: "Könyvelés" }));
        const buttons = await screen.findAllByRole("button", {
            name: "Könyvelés",
        });
        fireEvent.click(buttons[buttons.length - 1]);
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "get",
                payload: { uuid: "entry-1" },
            }),
        );
        // The form now shows the current content of the draft.
        await waitFor(() =>
            expect(screen.getByPlaceholderText("Számla 2027-001")).toHaveValue(
                "Concept",
            ),
        );
        expect(mocks.navigate).not.toHaveBeenCalledWith(
            "/konyveles/reszletek/entry-1",
        );
    });

    it("keeps showing an inactive customer, account and journal of a saved draft", async () => {
        mocks.id = "entry-2";
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "get"
                    ? { kind: "success", status: 200, data: { data: draft } }
                    : respond(action),
        }));
        render(<Edit />);
        await waitFor(() =>
            expect(screen.getByTestId("account_0")).toHaveValue("acc-old"),
        );
        expect(screen.getByTestId("account_0")).toHaveTextContent(
            "499999 Oude rekening",
        );
        expect(screen.getByTestId("customer_0")).toHaveValue("cust-old");
        expect(screen.getByTestId("customer_0")).toHaveTextContent(
            "Oude klant",
        );
        expect(screen.getByTestId("journal_id")).toHaveValue("jr-old");
        expect(screen.getByTestId("journal_id")).toHaveTextContent(
            "OLD Oud dagboek",
        );
        // Accounts that are in the list are not added twice.
        expect(
            screen
                .getByTestId("account_1")
                .querySelectorAll('option[value="acc-700"]'),
        ).toHaveLength(1);
    });

    it("opens a posted entry read-only", async () => {
        mocks.id = "entry-9";
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "get"
                    ? {
                          kind: "success",
                          status: 200,
                          data: { data: { id: "entry-9", status: "posted" } },
                      }
                    : respond(action),
        }));
        render(<Edit />);
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/konyveles/reszletek/entry-9",
                { replace: true },
            ),
        );
    });
});
