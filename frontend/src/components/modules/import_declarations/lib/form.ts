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

/** The amounts typed in that make up the base of the import. */
export interface AmountFields {
    customs_value: string;
    duties: string;
    other_costs: string;
}

/** An amount field as the API reads it; a wrong one goes as typed. */
export function amountToApi(input: string): string {
    const cents = parseAmount(input);
    if (input.trim() === "") return "";
    return cents === null ? input.trim() : centsToApi(cents);
}

/** The base of the import when none is typed: art. 34-36 WBTW. */
export function defaultBase(form: AmountFields): number | null {
    const parts = [form.customs_value, form.duties, form.other_costs].map(
        parseAmount,
    );
    if (parts.some((p) => p === null)) return null;
    return parts.reduce<number>((sum, p) => sum + (p ?? 0), 0);
}

/**
 * A cheap check for the forwarder risk: the forwarder re-invoices the
 * import VAT it paid, and that line booked as deductible VAT next to the
 * declaration deducts the VAT twice. True when a deductible VAT amount of
 * the purchase invoice equals the VAT of one of its declarations.
 */
export function looksDeductedTwice(
    declarationVat: readonly string[],
    deductibleVat: readonly (string | null | undefined)[],
): boolean {
    const declared = new Set(
        declarationVat.map((v) => apiToCents(v)).filter((c) => c !== 0),
    );
    return deductibleVat.some((v) => declared.has(apiToCents(v)));
}
