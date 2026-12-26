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
import {
    MAX_TODO,
    type VatReturnPeriod,
    draftQuery,
    nextVatReturn,
    todoLines,
} from "./todo";

const period = (
    id: string,
    period_start: string,
    period_end: string,
    status: string,
): VatReturnPeriod => ({ id, period_start, period_end, status });

describe("the drafts", () => {
    it("are counted on a one-row page of the list filtered on draft", () => {
        expect(decode_url_encoded_get_query(draftQuery(1))).toMatchObject({
            paging: { page: 1, limit: 1 },
            filtering: { filter_by: "status", value: "draft" },
        });
        expect(decode_url_encoded_get_query(draftQuery()).paging).toEqual({
            page: null,
            limit: null,
        });
    });
});

describe("the next VAT return", () => {
    const q3 = period("q3", "2026-07-01", "2026-09-30", "closed");
    const q4 = period("q4", "2026-10-01", "2026-12-31", "draft");

    it("is the oldest draft, due the given days after its end", () => {
        expect(nextVatReturn([q4, q3], 20, "2026-12-19")).toEqual({
            from: "2026-10-01",
            to: "2026-12-31",
            due: "2027-01-20",
            overdue: false,
            id: "q4",
        });
    });

    it("else the period after the last closed one, as long as that one", () => {
        expect(nextVatReturn([q3], 20, "2026-12-19")).toMatchObject({
            from: "2026-10-01",
            to: "2026-12-31",
            id: null,
        });
        const february = period("f", "2027-02-01", "2027-02-28", "closed");
        expect(nextVatReturn([february], 20, "2027-03-02")).toMatchObject({
            from: "2027-03-01",
            to: "2027-03-31",
            due: "2027-04-20",
        });
    });

    it("is late after its due date", () => {
        expect(nextVatReturn([q3], 20, "2027-01-21")?.overdue).toBe(true);
        expect(nextVatReturn([q3], 20, "2027-01-20")?.overdue).toBe(false);
    });

    it("is not shown without a rule of the pack or a first return", () => {
        expect(nextVatReturn([q3], null, "2026-12-19")).toBeNull();
        expect(nextVatReturn([], 20, "2026-12-19")).toBeNull();
    });
});

describe("the lines of to do", () => {
    const vat = {
        from: "2026-10-01",
        to: "2026-12-31",
        due: "2027-01-20",
        overdue: true,
        id: "q4",
    };

    it("show only what is known and not zero, each with its link", () => {
        const lines = todoLines(
            {
                drafts: { sales: 3, purchases: 0 },
                vat: null,
                transitional: 0,
            },
            (date) => date,
        );
        expect(lines.map((line) => line.key)).toEqual(["sales"]);
        expect(lines[0].values).toEqual({ count: 3 });
        expect(lines[0].to).toBe(`/szamla/lista?q=${draftQuery()}`);
    });

    it("link the VAT return and mark it when late", () => {
        const [line] = todoLines(
            { drafts: {}, vat, transitional: 0 },
            (date) => `d${date}`,
        );
        expect(line).toMatchObject({
            to: "/afa-bevallas/reszletek/q4",
            text: "todo.vat_overdue",
            urgent: true,
            values: { from: "d2026-10-01", date: "d2027-01-20" },
        });
        const [open] = todoLines(
            {
                drafts: {},
                vat: { ...vat, id: null, overdue: false },
                transitional: 0,
            },
            (date) => date,
        );
        expect(open).toMatchObject({
            to: "/afa-bevallas/lista",
            text: "todo.vat_due",
        });
    });

    it("are at most five, a late VAT return first", () => {
        const lines = todoLines(
            {
                drafts: { sales: 1, purchases: 2, bank: 3 },
                vat,
                transitional: 4,
            },
            (date) => date,
        );
        expect(MAX_TODO).toBe(5);
        expect(lines.map((line) => line.key)).toEqual([
            "vat",
            "sales",
            "purchases",
            "bank",
            "transition",
        ]);
        const many = todoLines(
            {
                drafts: {
                    sales: 1,
                    orders: 2,
                    deliveries: 3,
                    purchases: 4,
                    bank: 5,
                },
                vat,
                transitional: 6,
            },
            (date) => date,
        );
        expect(many.map((line) => line.key)).toEqual([
            "vat",
            "sales",
            "orders",
            "deliveries",
            "purchases",
        ]);
    });

    it("count the orders to invoice and the deliveries ready to ship", () => {
        const lines = todoLines(
            {
                drafts: { orders: 2, deliveries: 0 },
                vat: null,
                transitional: 0,
            },
            (date) => date,
        );
        expect(lines.map((line) => line.key)).toEqual(["orders"]);
        expect(lines[0]).toMatchObject({
            to: "/szamlazando-rendeles",
            text: "todo.orders_to_invoice",
            values: { count: 2 },
        });
        expect(
            decode_url_encoded_get_query(draftQuery(1, "orders")).filtering,
        ).toEqual({ filter_by: "invoice_status", value: "to_invoice" });
        const [delivery] = todoLines(
            { drafts: { deliveries: 3 }, vat: null, transitional: 0 },
            (date) => date,
        );
        expect(delivery.to).toBe(
            `/szallitolevel/lista?q=${draftQuery(undefined, "deliveries")}`,
        );
        expect(
            decode_url_encoded_get_query(draftQuery(1, "deliveries")).filtering,
        ).toEqual({ filter_by: "agenda", value: "open" });
    });

    it("shows the batch payments waiting for approval", () => {
        const lines = todoLines(
            { drafts: {}, vat: null, transitional: 0, batchesToApprove: 2 },
            (date) => date,
        );
        expect(lines).toEqual([
            {
                key: "batches",
                to: "/kifizetes-koteg/lista",
                text: "todo.batches_to_approve",
                values: { count: 2 },
            },
        ]);
        expect(
            todoLines(
                { drafts: {}, vat: null, transitional: 0, batchesToApprove: 0 },
                (date) => date,
            ),
        ).toEqual([]);
    });

    it("shows the requests of integrations waiting for approval", () => {
        expect(
            todoLines(
                { drafts: {}, vat: null, transitional: 0, approvalsPending: 3 },
                (date) => date,
            ),
        ).toEqual([
            {
                key: "approvals",
                to: "/jovahagyas/lista",
                text: "approvals.todo_pending",
                values: { count: 3 },
            },
        ]);
        expect(
            todoLines(
                { drafts: {}, vat: null, transitional: 0, approvalsPending: 0 },
                (date) => date,
            ),
        ).toEqual([]);
    });

    it("shows the follow-ups to send", () => {
        const lines = todoLines(
            { drafts: {}, vat: null, transitional: 0, followupDue: 3 },
            (date) => date,
        );
        expect(lines).toEqual([
            {
                key: "followup",
                to: "/fizetesi-felszolitas/lista",
                text: "todo.followup_due",
                values: { count: 3 },
            },
        ]);
        expect(
            todoLines(
                { drafts: {}, vat: null, transitional: 0, followupDue: 0 },
                (date) => date,
            ),
        ).toEqual([]);
    });

    it("shows the assets to confirm, the depreciation due and the stock waiting", () => {
        const lines = todoLines(
            {
                drafts: {},
                vat: null,
                transitional: 0,
                assets: { toConfirm: 2, dueLines: 5 },
                stockValuation: { pending: 1, waiting: 2, failed: 4 },
            },
            (date) => date,
        );
        expect(lines.map((line) => [line.key, line.to, line.values])).toEqual([
            ["assets_to_confirm", "/targyi-eszkoz/lista", { count: 2 }],
            ["depreciation_due", "/targyi-eszkoz/lista", { count: 5 }],
            ["stock_valuation", "/keszletertekeles", { count: 3 }],
            ["stock_valuation_failed", "/keszletertekeles", { count: 4 }],
        ]);
        expect(
            todoLines(
                {
                    drafts: {},
                    vat: null,
                    transitional: 0,
                    assets: { toConfirm: 0, dueLines: 0 },
                    stockValuation: { pending: 0, waiting: 0, failed: 0 },
                },
                (date) => date,
            ),
        ).toEqual([]);
    });
});
