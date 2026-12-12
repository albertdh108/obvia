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

import { COUNTRIES } from "@/test/countries";
import type { Countries } from "./lib/schemas";

// A Dutch pack that can be chosen, with the setup of countries/nl/setup.json.
const WITH_NL: Countries = {
    ...COUNTRIES,
    countries: COUNTRIES.countries.map((c) =>
        c.country === "NL"
            ? {
                  ...c,
                  complete: true,
                  selectable: true,
                  setup: {
                      currency: "EUR",
                      languages: ["nl", "en"],
                      chart_template: "nl_rgs",
                      identifiers: [
                          "vat_number",
                          "registration_number",
                          "iban",
                      ],
                  },
              }
            : c,
    ),
};
vi.mock("./lib/use_countries", async () => {
    const actual = await vi.importActual<typeof import("./lib/use_countries")>(
        "./lib/use_countries",
    );
    return { ...actual, useCountries: () => WITH_NL };
});

function choose(label: string, option: string | RegExp) {
    fireEvent.keyDown(screen.getByRole("combobox", { name: label }), {
        key: "ArrowDown",
    });
    fireEvent.click(screen.getByRole("option", { name: option }));
}

describe("onboarding with a register number", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => mocks.result,
        }));
    });
    afterEach(cleanup);

    it("asks the KvK-nummer when the pack wants it and sends it", async () => {
        render(<Onboarding />);
        choose("A cég országa", /^Hollandia|^Netherlands/);
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        fireEvent.change(screen.getByLabelText("Cégjegyzékszám"), {
            target: { value: "12345678" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Cég beállítása" }));
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(1));
        expect(mocks.dispatch).toHaveBeenCalledWith({
            kind: "install",
            payload: {
                input: expect.objectContaining({
                    country: "NL",
                    registrationNumber: "12345678",
                }),
            },
        });
    });

    it("does not ask it for Belgium", () => {
        render(<Onboarding />);
        choose("A cég országa", /^Belgi/);
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        fireEvent.click(screen.getByRole("button", { name: "Tovább" }));
        expect(screen.queryByLabelText("Cégjegyzékszám")).toBeNull();
    });
});
