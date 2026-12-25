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
import {
    decimalToApi,
    priceToApi,
    quantityToApi,
} from "@/components/modules/sales/lib/calc";
import { apiDecimalToInput } from "@/components/modules/sales/lib/lines";
import type { PurchaseLine, PurchaseLineInput } from "./schemas";

export interface PurchaseLineForm {
    key: string;
    description: string;
    quantity: string;
    unit_price: string;
    tax_id: string;
    deductible_percent: string;
    expense_account_id: string;
    /** The purchase order line the line bills, kept when saved again. */
    purchase_order_line_id: string | null;
}

let nextKey = 0;
const newKey = () => `purchase-line-${++nextKey}`;

export function emptyPurchaseLine(
    taxId = "",
    expenseAccountId = "",
): PurchaseLineForm {
    return {
        key: newKey(),
        description: "",
        quantity: "1",
        unit_price: "",
        tax_id: taxId,
        deductible_percent: "100",
        expense_account_id: expenseAccountId,
        purchase_order_line_id: null,
    };
}

/** A line the user did not fill in: no text and no price. */
export function isBlankPurchaseLine(line: PurchaseLineForm): boolean {
    return line.description.trim() === "" && line.unit_price.trim() === "";
}

export function purchaseLineFromInvoice(line: PurchaseLine): PurchaseLineForm {
    return {
        key: newKey(),
        description: line.description,
        quantity: apiDecimalToInput(line.quantity),
        unit_price: apiDecimalToInput(line.unit_price),
        tax_id: line.tax_id,
        deductible_percent: apiDecimalToInput(line.deductible_percent) || "0",
        expense_account_id: line.expense_account_id,
        purchase_order_line_id: line.purchase_order_line_id ?? null,
    };
}

/** The filled-in lines as the API expects them (numbers as text). */
export function toPurchaseInputLines(
    lines: PurchaseLineForm[],
): PurchaseLineInput[] {
    return lines
        .filter((line) => !isBlankPurchaseLine(line))
        .map((line) => ({
            description: line.description,
            quantity: quantityToApi(line.quantity),
            unit_price: priceToApi(line.unit_price),
            tax_id: line.tax_id,
            deductible_percent: decimalToApi(
                line.deductible_percent.trim() === ""
                    ? "100"
                    : line.deductible_percent,
                2,
            ),
            expense_account_id: line.expense_account_id,
            purchase_order_line_id: line.purchase_order_line_id,
        }));
}

/**
 * Reverse charge is the default for a supplier in another EU member state
 * than the company's (`home`; Belgium while unknown, as the server). The
 * member states come from the server (`GET /api/countries`).
 */
export function reverseChargeByDefault(
    countryCode: string | null | undefined,
    home: string | null | undefined,
    memberStates: readonly string[],
): boolean {
    const country = (countryCode ?? "").trim().toUpperCase();
    return country !== (home ?? "BE") && memberStates.includes(country);
}
