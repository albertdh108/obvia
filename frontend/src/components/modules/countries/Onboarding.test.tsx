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
import Onboarding from "./Onboarding";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    status: { state: "needed", country: null } as {
        state: string;
        country: string | null;
    },
    changed: vi.fn(),
    result: {
        kind: "success",
        data: { data: { outcome: "installed" } },
    } as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));
vi.mock("./lib/slice", () => ({
    onboardingInstall: (payload: unknown) => ({ kind: "install", payload }),
    onboardingConfirm: () => ({ kind: "confirm" }),
}));
vi.mock("./lib/use_onboarding", () => ({
    useOnboarding: () => mocks.status,
    onboardingChanged: mocks.changed,
}));
// The address form has its own tests; here only its value matters.
vi.mock("@/components/modules/address/Address", () => ({
    default: ({ value }: { value: { country_code: string } }) => (
        <div data-testid="address">{value.country_code}</div>
    ),
}));

function choose(label: string, option: string | RegExp) {
    fireEvent.keyDown(screen.getByRole("combobox", { name: label }), {
        key: "ArrowDown",
    });
    fireEvent.click(screen.getByRole("option", { name: option }));
}

describe("onboarding", () => {
    beforeEach(() => {
        mocks.status = { state: "needed", country: null };
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.changed.mockReset();
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => mocks.result,
        }));
    });
    afterEach(cleanup);

    it("offers only complete packs and shows the message for the others", () => {
        render(<Onboarding />);
        const next = screen.getByRole("button", { name: "Tovább" });
        choose("A cég országa", /még nincs teljes csomag/);
        expect(screen.getByTestId("no-country-pack")).toHaveTextContent(
            "országhoz még nincs országcsomag",
        );
        expect(
            screen.getByRole("link", { name: "Ország hozzáadása" }),
        ).toHaveAttribute(
            "href",
            expect.stringMatching(/countries\/README\.md$/),
        );
        expect(next).toBeDisabled();
        choose("A cég országa", "Más ország");
        expect(screen.getByTestId("no-country-pack")).toBeInTheDocument();
        expect(next).toBeDisabled();
    });

    it("sets up a Belgian company in one request", async () => {
        render(<Onboarding />);
        choose("A cég országa", /^Belgi/);
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        expect(screen.getByTestId("installs")).toHaveTextContent("MAR");
        choose("A számlák és naplók nyelve", "Francia");
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        expect(screen.getByTestId("address")).toHaveTextContent("BE");
        fireEvent.change(screen.getByLabelText("Adószám"), {
            target: { value: "BE0123456749" },
        });
        fireEvent.change(screen.getByLabelText("IBAN (saját bankszámla)"), {
            target: { value: "BE68539007547034" },
        });
        expect(mocks.dispatch).not.toHaveBeenCalled();
        fireEvent.click(screen.getByRole("button", { name: "Cég beállítása" }));
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith("/vezerlopult"),
        );
        expect(mocks.dispatch).toHaveBeenCalledTimes(1);
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "install",
            payload: {
                input: expect.objectContaining({
                    country: "BE",
                    language: "fr",
                    vatNumber: "BE0123456749",
                    iban: "BE68539007547034",
                    billingAddress: expect.objectContaining({
                        country_code: "BE",
                    }),
                }),
            },
        });
        expect(mocks.changed).toHaveBeenCalled();
    });

    it("shows the field errors and stays", async () => {
        mocks.result = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Kérjük ellenőrizze a hibás mezőket!",
                    fields: { iban: "A mező kitöltése kötelező" },
                },
            },
        };
        render(<Onboarding />);
        choose("A cég országa", /^Belgi/);
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        fireEvent.click(screen.getByRole("button", { name: "Cég beállítása" }));
        expect(
            await screen.findByText("A mező kitöltése kötelező"),
        ).toBeInTheDocument();
        expect(mocks.navigate).not.toHaveBeenCalled();
        mocks.result = {
            kind: "success",
            data: { data: { outcome: "installed" } },
        };
    });

    it("cancels without sending anything", () => {
        render(<Onboarding />);
        choose("A cég országa", /^Belgi/);
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        fireEvent.click(screen.getByRole("button", { name: "Mégse" }));
        expect(
            screen.getByRole("combobox", { name: "A cég országa" }),
        ).toBeInTheDocument();
        expect(mocks.dispatch).not.toHaveBeenCalled();
    });

    it("lets an existing company confirm its derived country once", async () => {
        mocks.status = { state: "confirm", country: "BE" };
        render(<Onboarding />);
        expect(screen.getByTestId("confirm-text")).toHaveTextContent(/Belgi/);
        fireEvent.click(
            screen.getByRole("button", { name: "Igen, megerősítem" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith("/vezerlopult"),
        );
        expect(mocks.dispatch).toHaveBeenCalledWith({ kind: "confirm" });
    });
});
