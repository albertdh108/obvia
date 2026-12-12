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

import { z } from "zod";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/** The reports a country pack can have (`GET /api/countries/company`). */
export const PACK_REPORTS = [
    "vat_returns",
    "vat_listings",
    "fiches_28150",
    "annual_accounts",
] as const;
export type PackReport = (typeof PACK_REPORTS)[number];

/** What the pack of the active company offers. */
export const companyPackSchema = z.looseObject({
    country: z.string().nullish(),
    pack: z.string(),
    reports: z.array(z.string()),
    bank_formats: z.array(z.string()),
    chart_templates: z.array(z.string()),
});
export type CompanyPack = z.infer<typeof companyPackSchema>;

export const isCompanyPackResponse = schemaGuard(
    successResponseSchema(companyPackSchema),
);

/** One field of an address form (`countries/<cc>/address.json`). */
export const addressFieldSchema = z.looseObject({
    field: z.string(),
    label: z.string(),
    required: z.boolean(),
    types: z.array(z.string()).nullish(),
    placeholder: z.string().nullish(),
    placeholder_key: z.string().nullish(),
});
export type AddressField = z.infer<typeof addressFieldSchema>;

/** How addresses of a country are entered and written. */
export const addressFormatSchema = z.looseObject({
    line_style: z.enum(["street_first", "hungarian"]),
    types: z.array(z.string()),
    postal_code_lookup: z.boolean(),
    fields: z.array(addressFieldSchema),
});
export type AddressFormat = z.infer<typeof addressFormatSchema>;

/** A national VAT category of a pack (Hungary). */
export const nationalTaxCategorySchema = z.looseObject({
    code: z.string(),
    group: z.string(),
});
export type NationalTaxCategory = z.infer<typeof nationalTaxCategorySchema>;

export const countryViewSchema = z.looseObject({
    country: z.string(),
    name: z.string(),
    complete: z.boolean(),
    selectable: z.boolean(),
    address_format: addressFormatSchema.nullish(),
    tax_categories: z.array(nationalTaxCategorySchema).nullish(),
});

/** `GET /api/countries`: the countries with a pack and shared data. */
export const countriesSchema = z.looseObject({
    countries: z.array(countryViewSchema),
    international_address_format: addressFormatSchema,
    eu_member_states: z.array(z.string()),
    date: z.string(),
    how_to_add_a_country: z.string(),
});
export type Countries = z.infer<typeof countriesSchema>;

export const isCountriesResponse = schemaGuard(
    successResponseSchema(countriesSchema),
);

/** A legal mention per VAT category (`GET /api/countries/legal_mentions`). */
export const legalMentionsSchema = z.looseObject({
    country: z.string(),
    date: z.string(),
    legal_mentions: z.array(
        z.looseObject({
            category: z.string(),
            text: z.record(z.string(), z.string()),
        }),
    ),
});
export type LegalMentions = z.infer<typeof legalMentionsSchema>;

export const isLegalMentionsResponse = schemaGuard(
    successResponseSchema(legalMentionsSchema),
);
