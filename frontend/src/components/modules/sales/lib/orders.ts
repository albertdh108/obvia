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
import type { Order } from "./schemas";

/** The route of a delivery note. */
export const DELIVERY_ROUTE = "/szallitolevel";

/**
 * The query of the list: as chosen, or for "to invoice" always filtered on
 * the confirmed orders with something to invoice.
 */
export function orderListQuery(
    rawQuery: string | null,
    toInvoice: boolean,
): string | null {
    if (!toInvoice) return rawQuery;
    return encode_url_encoded_get_query({
        ...decode_url_encoded_get_query(rawQuery),
        filtering: { filter_by: "invoice_status", value: "to_invoice" },
    });
}

/** What the order still waits for: goods to deliver, lines to invoice. */
export function orderWork(order: Order): {
    toDeliver: boolean;
    toInvoice: boolean;
} {
    const confirmed = order.status === "confirmed";
    return {
        // The open goods are on a draft note already (made at the
        // confirmation or as backorder); a new one only without such draft.
        toDeliver:
            confirmed &&
            !order.delivery_notes.some((note) => note.status === "draft") &&
            order.lines.some(
                (line) => line.is_goods && Number(line.to_deliver) > 0,
            ),
        toInvoice:
            confirmed &&
            order.lines.some((line) => Number(line.to_invoice) > 0),
    };
}
