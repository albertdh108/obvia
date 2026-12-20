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

import type { AccessModule } from "@/components/modules/access/lib/permissions";
import type { DocumentTax } from "./lib/schemas";
import type { DocumentKind } from "./lib/service";

/** The route base of each kind of document. */
export const DOCUMENT_ROUTE: Record<DocumentKind, string> = {
    quote: "/arajanlat",
    invoice: "/szamla",
    order: "/rendeles",
};

/** The route of the confirmed orders with something to invoice. */
export const TO_INVOICE_ROUTE = "/szamlazando-rendeles";

/** The permission module of each kind of document. */
export const DOCUMENT_MODULE: Record<DocumentKind, AccessModule> = {
    quote: "quotes",
    invoice: "sales_invoices",
    order: "sales_orders",
};

/** The API names of the document date and the second date. */
export const DATE_FIELDS: Record<
    DocumentKind,
    readonly [
        "quote_date" | "invoice_date" | "order_date",
        "valid_until" | "due_date" | "delivery_date",
    ]
> = {
    quote: ["quote_date", "valid_until"],
    invoice: ["invoice_date", "due_date"],
    order: ["order_date", "delivery_date"],
};

/** A VAT rate as an option: "Btw 21 % (21 %)". */
export function taxTitle(tax: DocumentTax): string {
    return tax.rate !== null && tax.rate !== undefined && tax.is_rate_applicable
        ? `${tax.description} (${Number(tax.rate)} %)`
        : tax.description;
}
