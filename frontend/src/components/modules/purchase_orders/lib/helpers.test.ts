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
import { lineNet, menuQuery, orderActions, priceOff } from "./helpers";

describe("purchase order helpers", () => {
    it("filters each menu, unless the user filters", () => {
        expect(
            decode_url_encoded_get_query(menuQuery("rfq", null)).filtering,
        ).toEqual({ filter_by: "stage", value: "rfq" });
        expect(
            decode_url_encoded_get_query(menuQuery("to_bill", null)).filtering,
        ).toEqual({ filter_by: "billing_status", value: "to_bill" });
    });

    it("offers the Odoo buttons per status", () => {
        const draft = orderActions("draft", false);
        expect(draft.confirm && draft.send && draft.cancel).toBe(true);
        expect(draft.receive || draft.bill || draft.lock).toBe(false);
        expect(orderActions("to_approve", true).approve).toBe(true);
        expect(orderActions("purchase", false).lock).toBe(true);
        expect(orderActions("done", false).unlock).toBe(true);
        expect(orderActions("done", false).cancel).toBe(false);
        expect(orderActions("cancel", false).draft).toBe(true);
    });

    it("computes a line and the price tolerance", () => {
        expect(lineNet("10", "8", "12,5")).toBe(70);
        expect(lineNet("3", "0,333", "0")).toBe(1);
        // The unit price after discount in four decimals, as the bill.
        expect(lineNet("1000", "1,2345", "33")).toBe(827.1);
        expect(priceOff(5, 5.05, 2)).toBe(false);
        expect(priceOff(5, 5.5, 2)).toBe(true);
    });
});
