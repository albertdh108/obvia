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
import type { TFunction } from "i18next";
import {
    formatStructuredReference,
    lineRest,
    statementNumber,
} from "./helpers";
import type { StatementLine } from "./schemas";

const line = (overrides: Partial<StatementLine>): StatementLine => ({
    id: "l-1",
    line_no: 1,
    entry_date: "2027-01-20",
    amount: "-181.50",
    ...overrides,
});

describe("bank statement helpers", () => {
    it("prints a structured reference with plus signs and slashes", () => {
        expect(formatStructuredReference("123456789002")).toBe(
            "+++123/4567/89002+++",
        );
        expect(formatStructuredReference("+++123/4567/89002+++")).toBe(
            "+++123/4567/89002+++",
        );
        expect(formatStructuredReference("vrije tekst")).toBe("vrije tekst");
        // An RF reference keeps its letters, in groups of four.
        expect(formatStructuredReference("RF892027000001")).toBe(
            "RF89 2027 0000 01",
        );
    });

    it("takes the rest of a line from the server, else from its allocations", () => {
        expect(lineRest(line({ open_amount: "-31.50" }))).toBe(-3150);
        expect(
            lineRest(
                line({
                    open_amount: null,
                    allocations: [
                        {
                            id: "a-1",
                            target: "account",
                            amount: "-150.00",
                        },
                    ],
                }),
            ),
        ).toBe(-3150);
        expect(lineRest(line({ open_amount: "0.00" }))).toBe(0);
    });

    it("shows the number of the server, else journal/year/sequence", () => {
        const t = ((key: string) => key) as unknown as TFunction;
        expect(statementNumber(t, { display_number: "BNK/2027/007" })).toBe(
            "BNK/2027/007",
        );
        expect(
            statementNumber(t, {
                journal_code: "BNK",
                year: 2027,
                sequence: 7,
            }),
        ).toBe("BNK/2027/007");
        expect(statementNumber(t, {})).toBe("bank.statement");
    });
});
