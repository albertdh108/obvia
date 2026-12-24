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
import { agedReportSchema, reportQuery, sameTotals } from "./partner";

describe("partner reports", () => {
    it("leaves empty values out of the query", () => {
        expect(reportQuery({ side: "receivable", as_of: "2026-12-23" })).toBe(
            "side=receivable&as_of=2026-12-23",
        );
        expect(
            reportQuery({
                side: "payable",
                date_from: "2026-01-01",
                date_to: "",
                partner_id: "x",
            }),
        ).toBe("side=payable&date_from=2026-01-01&partner_id=x");
    });

    it("reads the aged balance and checks it against the ledger", () => {
        const report = agedReportSchema.parse({
            side: "receivable",
            as_of: "2026-12-23",
            partners: [
                {
                    customer_id: null,
                    name: "Partner nélkül",
                    buckets: ["5.00", "0.00", "0.00", "0.00", "0.00", "0.00"],
                    total: "5.00",
                    items: [
                        {
                            kind: "other",
                            id: null,
                            number: "",
                            date: "2026-12-23",
                            due_date: "2026-12-23",
                            days: 0,
                            bucket: 0,
                            amount: "5.00",
                            unexplained: true,
                        },
                    ],
                },
            ],
            buckets: ["5.00", "0.00", "0.00", "0.00", "0.00", "0.00"],
            total: "5.00",
            ledger_total: "5.00",
            other_total: "5.00",
            unexplained: 1,
        });
        expect(sameTotals(report)).toBe(true);
        expect(sameTotals({ ...report, ledger_total: "6.00" })).toBe(false);
    });
});
