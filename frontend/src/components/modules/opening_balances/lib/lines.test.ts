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
    codeOfTitle,
    emptyLine,
    isBlank,
    lineProblems,
    linesToApi,
    toLineForm,
    totals,
} from "./lines";

const line = (patch: object) => ({ ...emptyLine(), ...patch });

describe("opening balance lines", () => {
    it("adds up debit and credit with the difference", () => {
        const lines = [
            line({ account_id: "a", debit: "1.210,00" }),
            line({ account_id: "b", credit: "1000" }),
            line({ account_id: "c", credit: "abc" }),
        ];
        expect(totals(lines)).toEqual({
            debit: 121000,
            credit: 100000,
            difference: 21000,
        });
    });

    it("finds the problems of a line before it is sent", () => {
        expect(lineProblems(line({ debit: "10" }))).toEqual([
            "opening_balance.problem_account",
        ]);
        expect(lineProblems(line({ account_id: "a" }))).toEqual([
            "opening_balance.problem_debit_or_credit",
        ]);
        expect(
            lineProblems(line({ account_id: "a", debit: "1", credit: "1" })),
        ).toEqual(["opening_balance.problem_debit_or_credit"]);
        expect(lineProblems(line({ account_id: "a", debit: "x" }))).toEqual([
            "opening_balance.problem_amount",
        ]);
        expect(lineProblems(line({ account_code: "400", debit: "5" }))).toEqual(
            [],
        );
        expect(lineProblems(line({ account_code: "604", debit: "5" }))).toEqual(
            ["opening_balance.problem_balance_sheet"],
        );
        expect(
            lineProblems(
                line({
                    account_code: "550",
                    debit: "5",
                    document_number: "F1",
                }),
            ),
        ).toEqual(["opening_balance.problem_document_account"]);
        expect(
            lineProblems(
                line({
                    account_code: "4400",
                    credit: "5",
                    document_number: "L1",
                }),
            ),
        ).toEqual([]);
    });

    it("sends the filled lines as text and skips empty ones", () => {
        const lines = [
            line({
                account_id: "a-400",
                account_code: "400",
                contact_id: "c-1",
                debit: "121,5",
                document_number: " 2026/0042 ",
                document_date: "2026-12-01",
                due_date: "2026-12-31",
                payment_reference: "+++090/9337/55493+++",
            }),
            emptyLine(),
        ];
        expect(isBlank(lines[1])).toBe(true);
        expect(linesToApi(lines)).toEqual([
            {
                account_id: "a-400",
                account_code: "400",
                contact_id: "c-1",
                debit: "121.50",
                credit: "0.00",
                document_number: "2026/0042",
                document_date: "2026-12-01",
                due_date: "2026-12-31",
                payment_reference: "+++090/9337/55493+++",
            },
        ]);
    });

    it("reads a line from the server and the code of an account title", () => {
        const form = toLineForm({
            account_id: "a-440",
            account_code: "440",
            debit: "0.00",
            credit: "250.00",
            contact_id: null,
            document_number: null,
        });
        expect(form).toMatchObject({
            account_id: "a-440",
            account_code: "440",
            debit: "",
            contact_id: "",
            document_number: "",
        });
        expect(form.credit).toMatch(/^250[.,]00$/);
        expect(codeOfTitle("400 Handelsdebiteuren")).toBe("400");
        expect(codeOfTitle("")).toBe("");
    });
});
