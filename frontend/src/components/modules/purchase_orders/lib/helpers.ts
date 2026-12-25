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
    decode_url_encoded_get_query,
    encode_url_encoded_get_query,
} from "@/lib/get_query";

/** The list pages of purchases: the Odoo menus. */
export type OrderMenu = "rfq" | "order" | "to_bill";

export const ORDER_ROUTE = "/beszerzesi-rendeles";
export const RFQ_ROUTE = "/ajanlatkeres";
export const TO_BILL_ROUTE = "/szamlazando-beszerzes";
export const RECEIPT_ROUTE = "/bevetelezes";

/**
 * The query of a list menu: Requests for Quotation (stage rfq), Purchase
 * Orders (stage order) or To Bill (billing status to_bill), unless the
 * user filters on something else.
 */
export function menuQuery(menu: OrderMenu, rawQuery: string | null): string {
    const query = decode_url_encoded_get_query(rawQuery);
    if (query.filtering?.filter_by) return encode_url_encoded_get_query(query);
    const filtering =
        menu === "to_bill"
            ? { filter_by: "billing_status", value: "to_bill" }
            : { filter_by: "stage", value: menu };
    return encode_url_encoded_get_query({ ...query, filtering });
}

/** Where an order opens: the RFQ form while it can change, else its view. */
export function orderLink(id: string): string {
    return `${ORDER_ROUTE}/reszletek/${id}`;
}

/** The order can still be changed (Odoo: draft and sent RFQs). */
export function isEditable(status: string): boolean {
    return status === "draft" || status === "sent";
}

/** The buttons of an order in each status (Odoo 18 purchase.order form). */
export function orderActions(status: string, approvalNeeded: boolean) {
    const rfq = status === "draft" || status === "sent";
    return {
        send: rfq || status === "purchase",
        confirm: rfq,
        approve: status === "to_approve",
        cancel: ["draft", "sent", "to_approve", "purchase"].includes(status),
        draft: status === "cancel",
        lock: status === "purchase",
        unlock: status === "done",
        receive: status === "purchase" || status === "done",
        bill: status === "purchase" || status === "done",
        remove: status === "cancel",
        waitsApproval: rfq && approvalNeeded,
    };
}

/** A decimal typed with a comma, for the server. */
export function decimalToApi(value: string): string {
    return value.trim().replace(",", ".");
}

/** The net amount of a line: quantity x price less the discount. */
export function lineNet(
    quantity: string,
    price: string,
    discount: string,
): number {
    const q = Number(decimalToApi(quantity) || "0");
    const p = Number(decimalToApi(price) || "0");
    const d = Number(decimalToApi(discount) || "0");
    if (![q, p, d].every(Number.isFinite)) return 0;
    // As the server: the unit price after discount in four decimals, then
    // times the quantity in cents (the rounding of the bill line).
    const unit = Math.round(p * (100 - d) * 100) / 10000;
    return Math.round(q * unit * 100) / 100;
}

/** A bill line priced outside the tolerance (percent) of the order price. */
export function priceOff(
    ordered: number,
    billed: number,
    tolerance: number,
): boolean {
    if (ordered === 0) return billed !== 0;
    return (Math.abs(billed - ordered) / Math.abs(ordered)) * 100 > tolerance;
}

const DOCUMENTS = {
    receipt: "purchase_orders.document.receipt",
    return: "purchase_orders.document.return",
    invoice: "purchase_orders.document.invoice",
    credit_note: "purchase_orders.document.credit_note",
} as const;

/** The name of a receipt, return, bill or credit note. */
export function documentLabel(kind: string) {
    return kind in DOCUMENTS
        ? DOCUMENTS[kind as keyof typeof DOCUMENTS]
        : DOCUMENTS.receipt;
}

/** The bill control of a line: on received or on ordered quantities. */
export function policyLabel(policy: string) {
    return policy === "ordered"
        ? "purchase_orders.policy.ordered"
        : "purchase_orders.policy.received";
}

/** A receipt ready (to validate) or done. */
export function receiptStateLabel(status: string) {
    return status === "ready"
        ? "purchase_orders.receipt_state.ready"
        : "purchase_orders.receipt_state.done";
}
