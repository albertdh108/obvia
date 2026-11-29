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
import {
    computeTotals,
    emptyLine,
    isBlank,
    lineFromEntry,
    toInputLines,
    type LineForm,
} from "./lines";

function line(values: Partial<LineForm>): LineForm {
    return { ...emptyLine(), ...values };
}

describe("entry lines", () => {
    it("total debit and credit and know when they balance", () => {
        const totals = computeTotals([
            line({ account_id: "a", debit: "100" }),
            line({ account_id: "b", credit: "79,00" }),
            line({ account_id: "c", credit: "21.00" }),
        ]);
        expect(totals).toMatchObject({
            debit: 10000,
            credit: 10000,
            difference: 0,
            balanced: true,
            canPost: true,
        });
    });

    it("show the difference while unbalanced", () => {
        const totals = computeTotals([
            line({ account_id: "a", debit: "121" }),
            line({ account_id: "b", credit: "100" }),
        ]);
        expect(totals).toMatchObject({
            difference: 2100,
            balanced: false,
            canPost: false,
        });
    });

    it("do not allow posting with an incomplete or invalid line", () => {
        expect(
            computeTotals([
                line({ debit: "10" }),
                line({ account_id: "b", credit: "10" }),
            ]).canPost,
        ).toBe(false);
        expect(
            computeTotals([line({ account_id: "a", debit: "10" })]).canPost,
        ).toBe(false);
        const invalid = computeTotals([
            line({ account_id: "a", debit: "10" }),
            line({ account_id: "b", credit: "1x" }),
        ]);
        expect(invalid.hasInvalidAmount).toBe(true);
        expect(invalid.canPost).toBe(false);
        expect(computeTotals([line({}), line({})]).canPost).toBe(false);
    });

    it("leave untouched lines out and send amounts as the API expects", () => {
        const lines = [
            line({
                account_id: "a",
                debit: "1.234,5",
                description: " Sale ",
                customer_id: "c-1",
            }),
            line({}),
            line({ account_id: "b", credit: "1234.50" }),
        ];
        expect(isBlank(lines[1])).toBe(true);
        expect(toInputLines(lines)).toEqual([
            {
                account_id: "a",
                description: "Sale",
                debit: "1234.50",
                credit: "0.00",
                customer_id: "c-1",
            },
            {
                account_id: "b",
                description: "",
                debit: "0.00",
                credit: "1234.50",
                customer_id: null,
            },
        ]);
    });

    it("read a saved line back into the form", () => {
        const form = lineFromEntry({
            id: "l",
            line_no: 1,
            account_id: "a",
            account_code: "400000",
            account_name: "Clients",
            description: "x",
            debit: "121.00",
            credit: "0.00",
            customer_id: null,
            customer_name: null,
        });
        expect(form).toMatchObject({
            account_id: "a",
            description: "x",
            debit: "121,00",
            credit: "",
            customer_id: "",
        });
    });

    it("give every new line its own key", () => {
        expect(emptyLine().key).not.toBe(emptyLine().key);
    });
});
