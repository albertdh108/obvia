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

import { describe, expect, it } from "vitest";
import { decode_url_encoded_get_query } from "@/lib/get_query";
import { orderListQuery, orderWork } from "./orders";
import type { Order } from "./schemas";

const line = (overrides: object) => ({
    id: "l",
    line_no: 1,
    description: "Oliefilter",
    quantity: "5",
    unit_price: "10",
    discount_type: "none",
    discount_value: "0",
    tax_id: "t21",
    net: "50.00",
    is_goods: true,
    delivered: "0",
    invoiced: "0",
    to_deliver: "5",
    to_invoice: "0",
    ...overrides,
});

const order = (overrides: object): Order =>
    ({
        id: "o1",
        customer_id: "c1",
        language: "nl",
        status: "confirmed",
        order_date: "2027-03-01",
        delivery_date: "2027-03-05",
        delivery_status: "to_deliver",
        invoice_status: "nothing",
        total_net: "50.00",
        total_vat: "10.50",
        total: "60.50",
        created_at: "2027-03-01T10:00:00Z",
        updated_at: "v1",
        lines: [line({})],
        delivery_notes: [],
        invoices: [],
        ...overrides,
    }) as Order;

describe("the orders", () => {
    it("to invoice are always filtered on what is left to invoice", () => {
        expect(orderListQuery(null, false)).toBeNull();
        const query = decode_url_encoded_get_query(
            orderListQuery("paging:2-25", true),
        );
        expect(query.filtering).toEqual({
            filter_by: "invoice_status",
            value: "to_invoice",
        });
        expect(query.paging).toEqual({ page: 2, limit: 25 });
    });

    it("offer a delivery note only without a draft one", () => {
        expect(orderWork(order({})).toDeliver).toBe(true);
        const draft = {
            id: "n1",
            kind: "delivery_note",
            status: "draft",
            date: "2027-03-05",
        };
        expect(orderWork(order({ delivery_notes: [draft] })).toDeliver).toBe(
            false,
        );
        expect(orderWork(order({ status: "draft" })).toDeliver).toBe(false);
    });

    it("offer an invoice while a line has something to invoice", () => {
        expect(orderWork(order({})).toInvoice).toBe(false);
        const service = line({
            is_goods: false,
            to_deliver: "0",
            to_invoice: "2",
        });
        expect(orderWork(order({ lines: [service] })).toInvoice).toBe(true);
        expect(
            orderWork(order({ lines: [service], status: "cancelled" }))
                .toInvoice,
        ).toBe(false);
    });
});
