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

import { render, screen } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { describe, it, expect, vi } from "vitest";
import type { Countries } from "@/components/modules/countries/lib/schemas";
import { BE_ADDRESS, COUNTRIES } from "@/test/countries";
import AddressView from "./AddressView";

// A format with the house number addition in `building`, as the Dutch
// pack has it (countries/nl/address.json).
const WITH_ADDITION: Countries = {
    ...COUNTRIES,
    countries: [
        ...COUNTRIES.countries.filter((c) => c.country !== "NL"),
        {
            country: "NL",
            name: "Nederland",
            complete: true,
            selectable: true,
            address_format: {
                ...BE_ADDRESS,
                house_number_addition: "building",
            },
        },
    ],
};

vi.mock("@/components/modules/countries/lib/use_countries", async () => {
    const actual = await vi.importActual<
        typeof import("@/components/modules/countries/lib/use_countries")
    >("@/components/modules/countries/lib/use_countries");
    return { ...actual, useCountries: () => WITH_ADDITION };
});

const address = {
    id: "",
    type: "full_address",
    country_code: "NL",
    postal_code: "1012 AB",
    settlement: "Amsterdam",
    mailbox: null,
    topographic_number: null,
    name_of_public_space: "Kerkstraat",
    type_of_public_space: null,
    house_number: "20",
    building: "A",
    stairway: null,
    floor: null,
    door: null,
};

describe("AddressView with a house number addition", () => {
    it("writes the addition after the number", () => {
        render(<AddressView value={address} />);
        expect(
            screen.getByText("Kerkstraat 20 A, NL-1012 AB Amsterdam"),
        ).toBeInTheDocument();
    });

    it("ignores the building column in a format without addition", () => {
        render(
            <AddressView
                value={{
                    ...address,
                    country_code: "BE",
                    postal_code: "3400",
                    settlement: "Landen",
                }}
            />,
        );
        expect(
            screen.getByText("Kerkstraat 20, BE-3400 Landen"),
        ).toBeInTheDocument();
    });
});
