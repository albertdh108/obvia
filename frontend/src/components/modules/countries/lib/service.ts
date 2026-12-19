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

import { apiRequest } from "@/lib/api/request";
import type { ApiResult } from "@/lib/api/types";
import type { Address } from "@/components/modules/address/lib/interface";
import {
    isInstallOutcomeResponse,
    isOnboardingErrors,
    isOnboardingStatusResponse,
    type OnboardingErrors,
    isCompanyPackResponse,
    isCountriesResponse,
    isLegalMentionsResponse,
    isSmallBusinessErrors,
    isSmallBusinessResponse,
} from "./schemas";

/** The pack of the active company: its reports and formats. */
export function companyPack(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/countries/company", {
        method: "GET",
        token,
        signal,
        guard: isCompanyPackResponse,
    });
}

/** The countries with a pack, their address formats and the EU list. */
export function countries(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/countries", {
        method: "GET",
        token,
        signal,
        guard: isCountriesResponse,
    });
}

/** The legal mentions of a country on a date (YYYY-MM-DD). */
export function legalMentions(
    country: string,
    date: string,
    token: string | null,
    signal?: AbortSignal,
) {
    const q = encodeURIComponent;
    return apiRequest(
        `/api/countries/legal_mentions?country=${q(country)}&date=${q(date)}`,
        { method: "GET", token, signal, guard: isLegalMentionsResponse },
    );
}

/** Whether the active company still has to choose or confirm its country. */
export function onboardingStatus(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/onboarding", {
        method: "GET",
        token,
        signal,
        guard: isOnboardingStatusResponse,
    });
}

/** The company data asked during onboarding. */
export interface OnboardingInput {
    country: string;
    language: string;
    iban: string;
    name: string;
    contactName: string;
    email: string;
    vatNumber: string;
    /** The company register number (NL: KvK-nummer), when the pack asks it. */
    registrationNumber?: string;
    ownerProfileType: string;
    billingAddress: Address;
}

/** Set up the company: one request, one transaction on the server. */
export function onboardingInstall(
    input: OnboardingInput,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<{ data: { outcome: string } }, OnboardingErrors>> {
    return apiRequest("/api/onboarding", {
        method: "POST",
        token,
        signal,
        guard: isInstallOutcomeResponse,
        formErrorGuard: isOnboardingErrors,
        body: {
            country: input.country,
            language: input.language,
            iban: input.iban,
            owner_profile: {
                id: null,
                name: input.name,
                contact_name: input.contactName,
                email: input.email,
                website: "",
                document_prefix: "",
                phone_number: "",
                vat_number: input.vatNumber,
                registration_number: input.registrationNumber ?? "",
                owner_profile_type: input.ownerProfileType,
                billing_address: input.billingAddress,
                mailing_address: null,
            },
        },
    });
}

/** Confirm the country the migration derived. */
export function onboardingConfirm(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/onboarding/confirm", {
        method: "POST",
        token,
        signal,
        guard: isOnboardingStatusResponse,
        body: {},
    });
}

/** The small business exemption (NL: KOR) and the turnover of this year. */
export function smallBusiness(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/countries/small_business", {
        method: "GET",
        token,
        signal,
        guard: isSmallBusinessResponse,
    });
}

/** Turn the small business exemption on (from a date) or off. */
export function saveSmallBusiness(
    setting: {
        enabled: boolean;
        start_date: string | null;
        end_date?: string | null;
        previous_year_turnover?: string | null;
        before_books_turnover?: string | null;
        limit_crossed?: boolean;
    },
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest("/api/countries/small_business", {
        method: "PUT",
        token,
        signal,
        guard: isSmallBusinessResponse,
        formErrorGuard: isSmallBusinessErrors,
        body: setting,
    });
}
