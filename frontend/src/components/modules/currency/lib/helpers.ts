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

import type { CompanyCurrency } from "./schemas";

export interface DocumentCurrencyValue {
    /** ISO 4217; empty: the company currency (or unchanged on a draft). */
    currency_code: string;
    /** A rate agreed with the partner; empty: the rate of the table. */
    currency_rate: string;
}

/** The currencies a document may be in: the company one and the active ones. */
export function documentCurrencies(
    all: CompanyCurrency[],
    current: string,
): CompanyCurrency[] {
    // Only currencies with two decimals for now (docs/currency.md).
    return all.filter(
        (c) =>
            c.company ||
            (c.active && c.decimals === 2) ||
            (current !== "" && c.code === current),
    );
}

/** The currency fields a document answers with (docs/currency.md). */
export interface CurrencyOfDocument {
    currency_code?: string;
    currency_rate?: string | null;
    currency_rate_date?: string | null;
    currency_rate_manual?: boolean;
    company_currency?: string;
    total_net_company?: string | null;
    total_vat_company?: string | null;
    total_company?: string | null;
}

/** Whether the document is in another currency than the company's. */
export function inForeignCurrency(document: CurrencyOfDocument): boolean {
    return (
        !!document.currency_code &&
        !!document.company_currency &&
        document.currency_code !== document.company_currency
    );
}
