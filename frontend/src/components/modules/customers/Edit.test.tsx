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
    reports: ["fiches_28150"] as string[],
    // The user's permissions; null: everything.
    permissions: null as string[] | null,
    companyCountry: "BE",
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
    useParams: () => ({ id: mocks.id }),
    useSearchParams: () => [new URLSearchParams()],
}));
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: (payload: unknown) => ({ kind: "accounts", payload }),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/modules/customers/lib/slice.ts", () => ({
    get_full: (payload: unknown) => ({ kind: "get", payload }),
    create: (payload: unknown) => ({ kind: "create", payload }),
    update: (payload: unknown) => ({ kind: "update", payload }),
}));
vi.mock("@/components/modules/fiches_28150/lib/slice", () => ({
    getBeneficiary: (payload: unknown) => ({ kind: "get_fiche", payload }),
    checkBeneficiary: (payload: unknown) => ({ kind: "check_fiche", payload }),
    saveBeneficiary: (payload: unknown) => ({ kind: "save_fiche", payload }),
}));
vi.mock("@/components/modules/address/Address", () => ({
    default: () => null,
}));
vi.mock("@/components/modules/countries/lib/use_company_pack", () => ({
    useCompanyPack: () => ({
        country: mocks.companyCountry,
        pack: "BE",
        reports: mocks.reports,
        bank_formats: [],
        chart_templates: [],
    }),
    companyCountry: () => "BE",
    companyCurrency: () => "EUR",
    companyChanged: () => undefined,
}));
vi.mock("@/components/modules/countries/lib/use_countries", () => ({
    // Only the Dutch pack asks a register number (KvK or OIN).
    useCountries: () => ({
        countries: [
            { country: "BE", setup: { identifiers: ["vat_number"] } },
            {
                country: "NL",
                setup: { identifiers: ["vat_number", "registration_number"] },
            },
        ],
    }),
}));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));

const customer = {
    id: "customer-id",
    name: "Customer",
    contact_name: null,
    email: null,
    phone_number: null,
    status: "active",
    customer_type: "natural",
    billing_address: null,
    mailing_address: null,
};

describe("customer editor mode", () => {
    beforeEach(() => {
        mocks.id = undefined;
        mocks.reports = ["fiches_28150"];
        mocks.permissions = null;
        mocks.companyCountry = "BE";
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "accounts"
                    ? { kind: "success", data: { data: [] } }
                    : { kind: "success", data: { data: customer } },
        }));
    });
    afterEach(cleanup);

    it("creates independently of the enclosing route and calls success", async () => {
        mocks.id = "handover-id";
        const onSuccess = vi.fn();
        render(<Edit createOnly onSuccess={onSuccess} />);

        expect(screen.getByText("Vevő létrehozás")).toBeInTheDocument();
        expect(mocks.dispatch).not.toHaveBeenCalledWith(
            expect.objectContaining({ kind: "get" }),
        );
        fireEvent.change(screen.getByLabelText("Név"), {
            target: { value: "New customer" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Létrehozás" }));

        await waitFor(() => expect(onSuccess).toHaveBeenCalledWith(customer));
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "create",
            payload: {
                input: expect.objectContaining({
                    id: null,
                    name: "New customer",
                }),
            },
        });
        expect(mocks.dispatch).not.toHaveBeenCalledWith(
            expect.objectContaining({ kind: "get" }),
        );
        expect(mocks.dispatch).not.toHaveBeenCalledWith(
            expect.objectContaining({ kind: "update" }),
        );
        expect(mocks.navigate).not.toHaveBeenCalled();
    });

    it("calls cancel without navigating in create-only mode", () => {
        mocks.id = "worksheet-id";
        const onCancel = vi.fn();
        render(<Edit createOnly onCancel={onCancel} />);

        fireEvent.click(screen.getByRole("button", { name: "Mégse" }));
        expect(onCancel).toHaveBeenCalledOnce();
        expect(mocks.navigate).not.toHaveBeenCalled();
    });

    it("continues to fetch and update a standalone customer", async () => {
        mocks.id = "customer-id";
        render(<Edit />);

        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "get",
            payload: { uuid: "customer-id" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith("/vevo/lista"),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "update",
            payload: { input: expect.objectContaining({ id: "customer-id" }) },
        });
    });

    it("keeps the screen when the server refuses (403)", async () => {
        mocks.id = "customer-id";
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "accounts"
                    ? { kind: "success", data: { data: [] } }
                    : {
                          kind: "http_error",
                          status: 403,
                          body: {
                              error: {
                                  message:
                                      "Nincs jogosultsága ehhez a művelethez",
                                  permission: "customers:edit",
                              },
                          },
                      },
        }));
        render(<Edit />);

        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith(
                expect.objectContaining({ kind: "get" }),
            ),
        );
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));

        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith(
                expect.objectContaining({ kind: "update" }),
            ),
        );
        expect(screen.getByLabelText("Név")).toBeInTheDocument();
        expect(mocks.navigate).not.toHaveBeenCalled();
    });

    it("continues to create on the standalone creation route", async () => {
        render(<Edit />);
        fireEvent.click(screen.getByRole("button", { name: "Létrehozás" }));

        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith("/vevo/lista"),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "create",
            payload: { input: expect.objectContaining({ id: null }) },
        });
    });

    it("checks the 281.50 data before saving the contact", async () => {
        mocks.id = "customer-id";
        const supplier = { ...customer, is_supplier: true };
        const base = 850730033;
        const valid = `${base}${String(97 - (base % 97)).padStart(2, "0")}`;
        let check: unknown = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Kérjük ellenőrizze a hibás mezőket!",
                    fields: { birth_place: "Túl hosszú" },
                },
            },
        };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => {
                switch (action.kind) {
                    case "accounts":
                        return { kind: "success", data: { data: [] } };
                    case "get_fiche":
                        return {
                            kind: "success",
                            data: {
                                data: {
                                    customer_id: "customer-id",
                                    is_beneficiary: true,
                                    customer_type: "natural",
                                    national_number: null,
                                },
                            },
                        };
                    case "check_fiche":
                        return check;
                    case "save_fiche":
                        return {
                            kind: "success",
                            status: 200,
                            data: {
                                data: {
                                    customer_id: "customer-id",
                                    is_beneficiary: true,
                                },
                            },
                        };
                    default:
                        return { kind: "success", data: { data: supplier } };
                }
            },
        }));
        const kinds = () =>
            mocks.dispatch.mock.calls.map(([action]) => action.kind);
        render(<Edit />);

        const number = await screen.findByLabelText(
            "Belga személyi azonosító szám",
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "get_fiche",
            payload: { customer_id: "customer-id", full: true, silent: true },
        });
        // A wrong check digit is refused here: nothing is saved.
        fireEvent.change(number, { target: { value: "12345678901" } });
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        expect(
            await screen.findByText(
                "Érvénytelen belga személyi azonosító szám",
            ),
        ).toBeInTheDocument();
        expect(kinds()).not.toContain("check_fiche");
        expect(kinds()).not.toContain("update");

        // The server refuses: still nothing saved.
        fireEvent.change(number, { target: { value: valid } });
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        expect(await screen.findByText("Túl hosszú")).toBeInTheDocument();
        expect(kinds()).not.toContain("update");
        expect(kinds()).not.toContain("save_fiche");

        // Accepted: the contact, then its 281.50 data.
        check = { kind: "success", status: 200, data: { data: true } };
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith("/vevo/lista"),
        );
        const order = kinds();
        expect(order.indexOf("update")).toBeLessThan(
            order.indexOf("save_fiche"),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "save_fiche",
            payload: {
                input: expect.objectContaining({
                    customer_id: "customer-id",
                    is_beneficiary: true,
                    national_number: valid,
                }),
            },
        });
    });

    it("calls success after an update in a dialog", async () => {
        mocks.id = "customer-id";
        const onSuccess = vi.fn();
        render(<Edit onSuccess={onSuccess} />);
        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() => expect(onSuccess).toHaveBeenCalledWith(customer));
        expect(mocks.navigate).not.toHaveBeenCalled();
    });

    it("hides the 281.50 data of a contact that is no supplier", async () => {
        mocks.id = "customer-id";
        render(<Edit />);
        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        expect(screen.queryByTestId("fiche-28150")).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() => expect(mocks.navigate).toHaveBeenCalled());
        expect(mocks.dispatch).not.toHaveBeenCalledWith(
            expect.objectContaining({ kind: "save_fiche" }),
        );
    });

    it("has no 281.50 data for a company outside Belgium", async () => {
        mocks.id = "customer-id";
        mocks.reports = [];
        const supplier = { ...customer, is_supplier: true };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "accounts"
                    ? { kind: "success", data: { data: [] } }
                    : { kind: "success", data: { data: supplier } },
        }));
        render(<Edit />);
        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        expect(screen.queryByTestId("fiche-28150")).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() => expect(mocks.navigate).toHaveBeenCalled());
        for (const kind of ["get_fiche", "check_fiche", "save_fiche"]) {
            expect(mocks.dispatch).not.toHaveBeenCalledWith(
                expect.objectContaining({ kind }),
            );
        }
    });

    it("hides the 281.50 data without fiches_28150:update", async () => {
        mocks.id = "customer-id";
        mocks.permissions = ["contacts:update"];
        const supplier = { ...customer, is_supplier: true };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "accounts"
                    ? { kind: "success", data: { data: [] } }
                    : { kind: "success", data: { data: supplier } },
        }));
        render(<Edit />);
        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        expect(screen.queryByTestId("fiche-28150")).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() => expect(mocks.navigate).toHaveBeenCalled());
        for (const kind of ["get_fiche", "check_fiche", "save_fiche"]) {
            expect(mocks.dispatch).not.toHaveBeenCalledWith(
                expect.objectContaining({ kind }),
            );
        }
    });

    it("asks the register number only where a pack asks it", async () => {
        mocks.id = "customer-id";
        const { unmount } = render(<Edit />);
        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        expect(screen.queryByLabelText("Cégjegyzékszám")).toBeNull();
        unmount();

        mocks.companyCountry = "NL";
        render(<Edit />);
        await waitFor(() =>
            expect(screen.getByLabelText("Név")).toHaveValue("Customer"),
        );
        fireEvent.change(screen.getByLabelText("Cégjegyzékszám"), {
            target: { value: "87654321" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Módosítás" }));
        await waitFor(() => expect(mocks.navigate).toHaveBeenCalled());
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "update",
            payload: {
                input: expect.objectContaining({
                    registration_number: "87654321",
                }),
            },
        });
    });

    it("shows a register number the customer already has", async () => {
        mocks.id = "customer-id";
        const known = { ...customer, registration_number: "12345678" };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "accounts"
                    ? { kind: "success", data: { data: [] } }
                    : { kind: "success", data: { data: known } },
        }));
        render(<Edit />);
        await waitFor(() =>
            expect(screen.getByLabelText("Cégjegyzékszám")).toHaveValue(
                "12345678",
            ),
        );
    });
});
