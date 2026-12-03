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

import { calculate, parseDecimal } from "@/components/modules/sales/lib/calc";
import type { CalcResult } from "@/components/modules/sales/lib/calc";

export interface PurchaseCalcLine {
    quantity: string;
    unit_price: string;
    tax_id: string;
    deductible_percent: string;
}

export interface PurchaseCalcTax {
    id: string;
    rate: string | null;
}

export interface PurchaseCalcResult extends CalcResult {
    /** Deductible VAT per rate, in cents, same order as `vat`. */
    deductible: bigint[];
    totalDeductible: bigint;
    /** What the supplier is owed: without VAT under reverse charge. */
    payable: bigint;
}

function divideRounded(value: bigint, divisor: bigint): bigint {
    const half = divisor / 2n;
    return value >= 0n
        ? (value + half) / divisor
        : -((-value + half) / divisor);
}

/**
 * Totals of a purchase invoice, like the server: net per line, VAT per rate
 * on the sum of the nets, the deductible part per rate from the nets weighted
 * by each line's deductible percentage. Under reverse charge the supplier is
 * owed the net only.
 */
export function calculatePurchase(
    lines: PurchaseCalcLine[],
    taxes: PurchaseCalcTax[],
    reverseCharge: boolean,
): PurchaseCalcResult {
    const base = calculate(
        lines.map((line) => ({
            quantity: line.quantity,
            unit_price: line.unit_price,
            discount_type: "none",
            discount_value: "0",
            tax_id: line.tax_id,
        })),
        taxes,
    );
    const deductible = base.vat.map((vat) => {
        if (vat.base === 0n) return 0n;
        // deductible share of the base, in cents × 10^4 (percent with 2 decimals)
        let weighted = 0n;
        lines.forEach((line, index) => {
            if (line.tax_id !== vat.tax_id) return;
            const net = base.lines[index].net ?? 0n;
            const percent = parseDecimal(line.deductible_percent || "100", 2);
            weighted += net * (percent ?? 10000n);
        });
        return divideRounded(vat.vat * weighted, vat.base * 10000n);
    });
    const totalDeductible = deductible.reduce((sum, value) => sum + value, 0n);
    return {
        ...base,
        deductible,
        totalDeductible,
        payable: reverseCharge ? base.totalNet : base.total,
    };
}
