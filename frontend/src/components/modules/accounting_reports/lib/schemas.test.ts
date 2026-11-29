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
import { toGeneralLedger, toTrialBalance } from "./schemas";

const row = (
    code: string,
    debit: string,
    credit: string,
    balanceDebit: string,
    balanceCredit: string,
) => ({
    account_id: code,
    account_code: code,
    account_name: code,
    debit,
    credit,
    balance_debit: balanceDebit,
    balance_credit: balanceCredit,
});

describe("accounting reports", () => {
    it("total the trial balance, whether the rows come alone or in an object", () => {
        const rows = [
            row("400000", "121.00", "0.00", "121.00", "0.00"),
            row("700000", "0.00", "100.00", "0.00", "100.00"),
        ];
        const expected = {
            debit: 12100,
            credit: 10000,
            balance_debit: 12100,
            balance_credit: 10000,
        };
        expect(toTrialBalance(rows).totals).toEqual(expected);
        expect(toTrialBalance({ rows, total_debit: "121.00" }).totals).toEqual(
            expected,
        );
    });

    it("take the general ledger balances from the server or from the lines", () => {
        const lines = [
            {
                entry_id: "e1",
                entry_date: "2027-01-15",
                description: "",
                debit: "121.00",
                credit: "0.00",
                running_balance: "121.00",
            },
            {
                entry_id: "e2",
                entry_date: "2027-02-01",
                description: "",
                debit: "0.00",
                credit: "21.00",
                running_balance: "100.00",
            },
        ];
        expect(toGeneralLedger(lines)).toMatchObject({
            opening: 0,
            closing: 10000,
            debit: 12100,
            credit: 2100,
        });
        expect(
            toGeneralLedger({
                lines,
                opening_balance: "50.00",
                closing_balance: "150.00",
            }),
        ).toMatchObject({ opening: 5000, closing: 15000 });
        expect(toGeneralLedger([])).toMatchObject({ opening: 0, closing: 0 });
    });
});
