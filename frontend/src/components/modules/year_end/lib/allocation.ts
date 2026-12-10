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

import { apiToCents, centsToApi, parseAmount } from "@/lib/amount";
import type { YearEndAccounts, YearEndCheck } from "./schemas";

/**
 * The amounts of the allocation of the result, as the general meeting
 * decides them. Withdrawals (79) make more available; the other fields
 * (69) use it. The remainder is carried forward (693 or 793).
 */
export const WITHDRAWAL_FIELDS = [
    "contribution_withdrawal",
    "reserves_withdrawal",
    "partners_contribution",
] as const;

export const ADDITION_FIELDS = [
    "contribution_addition",
    "legal_reserve",
    "other_reserves",
    "dividend",
    "directors",
    "employees",
    "other_beneficiaries",
] as const;

export const ALLOCATION_FIELDS = [
    ...WITHDRAWAL_FIELDS,
    ...ADDITION_FIELDS,
] as const;

export type AllocationField = (typeof ALLOCATION_FIELDS)[number];
export type AllocationForm = Record<AllocationField, string>;

/** The MAR account of each allocation field (KB 21 Oct 2018, annex 1). */
export const ALLOCATION_ACCOUNT: Record<AllocationField, string> = {
    contribution_withdrawal: "791",
    reserves_withdrawal: "792",
    partners_contribution: "794",
    contribution_addition: "691",
    legal_reserve: "6920",
    other_reserves: "6921",
    dividend: "694",
    directors: "695",
    employees: "696",
    other_beneficiaries: "697",
};

/** The counter account of a field (code), from the settings. */
export function counterAccount(
    field: AllocationField,
    accounts: YearEndAccounts | null | undefined,
): string | null {
    if (!accounts) return null;
    const key: Record<AllocationField, keyof YearEndAccounts> = {
        contribution_withdrawal: "contribution",
        contribution_addition: "contribution",
        reserves_withdrawal: "other_reserves",
        partners_contribution: "partners_contribution",
        legal_reserve: "legal_reserve",
        other_reserves: "other_reserves",
        dividend: "dividend",
        directors: "directors",
        employees: "employees",
        other_beneficiaries: "other_beneficiaries",
    };
    const account = accounts[key[field]] as
        { code?: string } | null | undefined;
    return account?.code ?? null;
}

export function emptyAllocation(): AllocationForm {
    const form = {} as AllocationForm;
    for (const field of ALLOCATION_FIELDS) form[field] = "";
    return form;
}

/** The fields that are not a valid positive amount. */
export function invalidFields(form: AllocationForm): AllocationField[] {
    return ALLOCATION_FIELDS.filter(
        (field) => parseAmount(form[field]) === null,
    );
}

/** The allocation as the server reads it: every amount as text. */
export function allocationToApi(
    form: AllocationForm,
): Record<AllocationField, string> {
    const out = {} as Record<AllocationField, string>;
    for (const field of ALLOCATION_FIELDS) {
        out[field] = centsToApi(parseAmount(form[field]) ?? 0);
    }
    return out;
}

/**
 * What is left to carry forward, in cents: the result to allocate plus the
 * withdrawals, minus what is added or paid out. Positive is a profit to
 * carry forward (693), negative a loss (793). Invalid fields count as 0.
 */
export function carryForward(
    resultToAllocate: string,
    form: AllocationForm,
): number {
    const cents = (field: AllocationField) => parseAmount(form[field]) ?? 0;
    const withdrawals = WITHDRAWAL_FIELDS.reduce(
        (total, field) => total + cents(field),
        0,
    );
    const additions = ADDITION_FIELDS.reduce(
        (total, field) => total + cents(field),
        0,
    );
    return apiToCents(resultToAllocate) + withdrawals - additions;
}

export function blockingChecks(checks: YearEndCheck[]): YearEndCheck[] {
    return checks.filter((check) => check.level === "error");
}
