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
import { ownerProfileErrorsSchema } from "@/components/modules/settings/owner_profile/lib/schemas";

/** The reports a country pack can have (`GET /api/countries/company`). */
export const PACK_REPORTS = [
    "vat_returns",
    "vat_listings",
    "fiches_28150",
    "annual_accounts",
    "icp",
    "xaf",
    "kvk_filing",
] as const;
export type PackReport = (typeof PACK_REPORTS)[number];

/** What the pack of the active company offers. */
export const companyPackSchema = z.looseObject({
    country: z.string().nullish(),
    pack: z.string(),
    reports: z.array(z.string()),
    bank_formats: z.array(z.string()),
    chart_templates: z.array(z.string()),
    account_reference_scheme: z.string().nullish(),
    currency: z.string().nullish(),
    languages: z.array(z.string()).nullish(),
    /** The yearly limit of the small business exemption (NL: KOR); `null`: none. */
    small_business_limit: z.string().nullish(),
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
    /** The column of the house number addition (NL: building). */
    house_number_addition: z.string().nullish(),
});
export type AddressFormat = z.infer<typeof addressFormatSchema>;

/** A national VAT category of a pack (Hungary). */
export const nationalTaxCategorySchema = z.looseObject({
    code: z.string(),
    group: z.string(),
});
export type NationalTaxCategory = z.infer<typeof nationalTaxCategorySchema>;

/** What onboarding installs and asks (`countries/<cc>/setup.json`). */
export const setupSchema = z.looseObject({
    currency: z.string(),
    languages: z.array(z.string()),
    chart_template: z.string().nullish(),
    identifiers: z.array(z.string()),
});
export type Setup = z.infer<typeof setupSchema>;

export const countryViewSchema = z.looseObject({
    country: z.string(),
    name: z.string(),
    complete: z.boolean(),
    selectable: z.boolean(),
    address_format: addressFormatSchema.nullish(),
    tax_categories: z.array(nationalTaxCategorySchema).nullish(),
    setup: setupSchema.nullish(),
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

/** `GET /api/onboarding`: whether the company still chooses its country. */
export const onboardingStatusSchema = z.looseObject({
    state: z.enum(["needed", "confirm", "done", "legacy"]),
    country: z.string().nullish(),
});
export type OnboardingStatus = z.infer<typeof onboardingStatusSchema>;
export const isOnboardingStatusResponse = schemaGuard(
    successResponseSchema(onboardingStatusSchema),
);

/** `POST /api/onboarding`: what was installed. */
export const installOutcomeSchema = z.looseObject({
    outcome: z.enum(["installed", "already_done", "has_country", "has_data"]),
});
export const isInstallOutcomeResponse = schemaGuard(
    successResponseSchema(installOutcomeSchema),
);

/** The field errors of onboarding: its own and those of the company. */
export const onboardingErrorsSchema = z.looseObject({
    country: z.string().nullish(),
    language: z.string().nullish(),
    iban: z.string().nullish(),
    owner_profile: ownerProfileErrorsSchema.nullish(),
});
export type OnboardingErrors = z.infer<typeof onboardingErrorsSchema>;
export const isOnboardingErrors = schemaGuard(onboardingErrorsSchema);

/** The small business exemption of the company (NL: KOR). */
export const smallBusinessSchema = z.looseObject({
    available: z.boolean(),
    enabled: z.boolean(),
    start_date: z.string().nullish(),
    end_date: z.string().nullish(),
    /** The periods the scheme applied, oldest first (open: no end). */
    periods: z
        .array(
            z.looseObject({
                start_date: z.string(),
                end_date: z.string().nullish(),
            }),
        )
        .nullish(),
    year: z.number(),
    limit: z.string().nullish(),
    turnover: z.string(),
    remaining: z.string().nullish(),
    limit_reached: z.boolean(),
    /**
     * What the books in Obvia cover (from: the first day they are
     * complete) and the owner's turnover per year they do not cover.
     */
    books: z
        .looseObject({
            from: z.string().nullish(),
            entered: z
                .array(
                    z.looseObject({
                        year: z.number(),
                        /** "year" (the whole year) or "before_books". */
                        part: z.string(),
                        amount: z.string(),
                        entered_at: z.string(),
                    }),
                )
                .nullish(),
        })
        .nullish(),
});
export type SmallBusiness = z.infer<typeof smallBusinessSchema>;
export const isSmallBusinessResponse = schemaGuard(
    successResponseSchema(smallBusinessSchema),
);
export const smallBusinessErrorsSchema = z.looseObject({
    start_date: z.string().nullish(),
    end_date: z.string().nullish(),
    previous_year_turnover: z.string().nullish(),
    before_books_turnover: z.string().nullish(),
});
export type SmallBusinessErrors = z.infer<typeof smallBusinessErrorsSchema>;
export const isSmallBusinessErrors = schemaGuard(smallBusinessErrorsSchema);
