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

// Test data in the shape of GET /api/countries, as the server sends it from
// countries/*/address.json (a copy for the tests; the screens never hold
// country data).

import type {
    AddressFormat,
    Countries,
} from "@/components/modules/countries/lib/schemas";

const FULL = ["full_address"];

export const BE_ADDRESS: AddressFormat = {
    line_style: "street_first",
    types: ["full_address"],
    postal_code_lookup: false,
    fields: [
        {
            field: "postal_code",
            label: "address.postal_code",
            required: true,
            placeholder: "3400",
        },
        {
            field: "settlement",
            label: "address.city",
            required: true,
            placeholder_key: "address.example_city",
        },
        {
            field: "name_of_public_space",
            label: "address.street",
            required: true,
            types: FULL,
            placeholder_key: "address.example_full_street",
        },
        {
            field: "house_number",
            label: "address.house_number",
            required: true,
            types: FULL,
            placeholder: "20",
        },
        {
            field: "door",
            label: "address.box",
            required: false,
            types: FULL,
            placeholder: "3",
        },
    ],
};

export const HU_ADDRESS: AddressFormat = {
    line_style: "hungarian",
    types: ["full_address", "topographic_number", "mailbox"],
    postal_code_lookup: true,
    fields: [
        {
            field: "postal_code",
            label: "address.postal_code",
            required: true,
            placeholder: "1132",
        },
        {
            field: "settlement",
            label: "address.city",
            required: true,
            placeholder_key: "address.example_city",
        },
        {
            field: "mailbox",
            label: "address.po_box",
            required: true,
            types: ["mailbox"],
            placeholder: "123",
        },
        {
            field: "topographic_number",
            label: "address.land_registry_number",
            required: true,
            types: ["topographic_number"],
            placeholder: "123/A",
        },
        {
            field: "name_of_public_space",
            label: "address.street_name",
            required: true,
            types: FULL,
            placeholder_key: "address.example_street",
        },
        {
            field: "type_of_public_space",
            label: "address.street_type",
            required: true,
            types: FULL,
            placeholder_key: "address.example_street_type",
        },
        {
            field: "house_number",
            label: "address.house_number",
            required: true,
            types: FULL,
            placeholder: "1234",
        },
        {
            field: "building",
            label: "address.building",
            required: false,
            types: FULL,
            placeholder: "A",
        },
        {
            field: "stairway",
            label: "address.stairway",
            required: false,
            types: FULL,
            placeholder: "1",
        },
        {
            field: "floor",
            label: "address.floor",
            required: false,
            types: FULL,
            placeholder: "2",
        },
        {
            field: "door",
            label: "address.door",
            required: false,
            types: FULL,
            placeholder: "3",
        },
    ],
};

export const INTERNATIONAL_ADDRESS: AddressFormat = {
    ...BE_ADDRESS,
    fields: BE_ADDRESS.fields.map(({ placeholder: _placeholder, ...field }) =>
        field.placeholder_key ? field : { ...field },
    ),
};

/** `countries/hu/tax_categories.json`, as the server sends it. */
export const HU_TAX_CATEGORIES = [
    { code: "AK", group: "taxable" },
    { code: "AAM", group: "exempt" },
    { code: "TAM", group: "exempt" },
    { code: "KBAET", group: "exempt" },
    { code: "KBAUK", group: "exempt" },
    { code: "EAM", group: "exempt" },
    { code: "NAM", group: "exempt" },
    { code: "ATK", group: "out_of_scope" },
    { code: "EUFAD37", group: "out_of_scope" },
    { code: "EUFADE", group: "out_of_scope" },
    { code: "EUE", group: "out_of_scope" },
    { code: "HO", group: "out_of_scope" },
    { code: "REFUNDABLE_VAT", group: "free_of_charge" },
    { code: "NONREFUNDABLE_VAT", group: "free_of_charge" },
];

export const COUNTRIES: Countries = {
    countries: [
        {
            country: "BE",
            name: "Belgium",
            complete: true,
            selectable: true,
            address_format: BE_ADDRESS,
            setup: {
                currency: "EUR",
                languages: ["nl", "fr"],
                chart_template: "be_mar",
                identifiers: ["vat_number", "iban"],
            },
        },
        {
            country: "HU",
            name: "Hungary",
            complete: true,
            selectable: true,
            address_format: HU_ADDRESS,
            tax_categories: HU_TAX_CATEGORIES,
            setup: {
                currency: "HUF",
                languages: ["hu"],
                chart_template: null,
                identifiers: ["vat_number"],
            },
        },
        {
            country: "NL",
            name: "Netherlands",
            complete: false,
            selectable: false,
            address_format: null,
        },
    ],
    international_address_format: INTERNATIONAL_ADDRESS,
    eu_member_states: ["AT", "BE", "DE", "FR", "GR", "HU", "NL"],
    date: "2027-01-15",
    how_to_add_a_country: "https://example.org/countries/README.md",
};
