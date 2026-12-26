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

import { currentLocale } from "@/i18n";
import { type DiscountType, priceToApi, quantityToApi } from "./calc";
import type { DocumentLine, DocumentLineInput } from "./schemas";

export type LineSourceKind = "free" | "product" | "service";

export interface LineForm {
    key: string;
    source: LineSourceKind;
    product_id: string;
    service_id: string;
    description: string;
    quantity: string;
    unit_price: string;
    discount_type: DiscountType;
    discount_value: string;
    tax_id: string;
    /** The order line an invoice line invoices (kept when saved again). */
    sales_order_line_id: string | null;
    /** The margin scheme (art. 58 par. 4 WBTW): the purchase price per unit. */
    purchase_price: string;
}

let nextKey = 0;
const newKey = () => `line-${++nextKey}`;

export function emptyLine(taxId = ""): LineForm {
    return {
        key: newKey(),
        source: "free",
        product_id: "",
        service_id: "",
        description: "",
        quantity: "1",
        unit_price: "",
        discount_type: "none",
        discount_value: "",
        tax_id: taxId,
        sales_order_line_id: null,
        purchase_price: "",
    };
}

/** A line the user did not fill in: no text, no price, no product. */
export function isBlank(line: LineForm): boolean {
    return (
        line.description.trim() === "" &&
        line.unit_price.trim() === "" &&
        line.product_id === "" &&
        line.service_id === ""
    );
}

/** An API decimal ("12.5000") for an input field in the interface language. */
export function apiDecimalToInput(value: string | null | undefined): string {
    if (!value) return "";
    const number = Number(value);
    if (!Number.isFinite(number)) return value;
    const decimals = (value.split(".")[1] ?? "").replace(/0+$/, "").length;
    return new Intl.NumberFormat(currentLocale(), {
        minimumFractionDigits: Math.min(decimals, 4),
        maximumFractionDigits: 4,
        useGrouping: false,
    }).format(number);
}

/** "1.084200000000000000" as "1.0842", "100.000" as "100". */
export function withoutTrailingZeros(value: string): string {
    return value.includes(".")
        ? value.replace(/0+$/, "").replace(/\.$/, "")
        : value;
}

function isDiscountType(value: string): value is DiscountType {
    return value === "none" || value === "percent" || value === "amount";
}

export function lineFromDocument(line: DocumentLine): LineForm {
    const discountType = isDiscountType(line.discount_type)
        ? line.discount_type
        : "none";
    return {
        key: newKey(),
        source: line.product_id
            ? "product"
            : line.service_id
              ? "service"
              : "free",
        product_id: line.product_id ?? "",
        service_id: line.service_id ?? "",
        description: line.description,
        quantity: apiDecimalToInput(line.quantity),
        unit_price: apiDecimalToInput(line.unit_price),
        discount_type: discountType,
        discount_value:
            discountType === "none"
                ? ""
                : apiDecimalToInput(line.discount_value),
        tax_id: line.tax_id,
        sales_order_line_id: line.sales_order_line_id ?? null,
        purchase_price: apiDecimalToInput(line.purchase_price),
    };
}

/** The filled-in lines as the API expects them. */
export function toInputLines(lines: LineForm[]): DocumentLineInput[] {
    return lines
        .filter((line) => !isBlank(line))
        .map((line) => ({
            product_id:
                line.source === "product" && line.product_id
                    ? line.product_id
                    : null,
            service_id:
                line.source === "service" && line.service_id
                    ? line.service_id
                    : null,
            description: line.description,
            quantity: quantityToApi(line.quantity),
            unit_price: priceToApi(line.unit_price),
            discount_type: line.discount_type,
            discount_value:
                line.discount_type === "none"
                    ? "0"
                    : priceToApi(line.discount_value),
            tax_id: line.tax_id,
            ...(line.sales_order_line_id
                ? { sales_order_line_id: line.sales_order_line_id }
                : {}),
            ...(line.purchase_price.trim() !== ""
                ? { purchase_price: priceToApi(line.purchase_price) }
                : {}),
        }));
}

/** "2027-01-15" plus a number of days, as "YYYY-MM-DD". */
export function addDays(date: string, days: number): string {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
    if (!match) return date;
    const value = new Date(
        Date.UTC(
            Number(match[1]),
            Number(match[2]) - 1,
            Number(match[3]) + days,
        ),
    );
    return value.toISOString().slice(0, 10);
}
