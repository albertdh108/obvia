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
    editableCodes,
    fieldLabel,
    GRID_SECTIONS,
    gridAmount,
    hasLines,
    isAbolishedGrid,
    isTypedIn,
    manualField,
} from "./grids";
import { documentLink, manualToApi, previousQuarter } from "./helpers";

describe("grids", () => {
    it("follow the official form, every grid once", () => {
        const codes = GRID_SECTIONS.flatMap((section) => [...section.grids]);
        expect(new Set(codes).size).toBe(codes.length);
        expect(codes).toHaveLength(30);
        expect(GRID_SECTIONS.map((section) => section.key)).toEqual([
            "outgoing",
            "incoming",
            "due",
            "deductible",
            "balance",
            "advance",
        ]);
    });

    // The typed-in grids come from the server's field definition.
    const current = {
        manual_fields: [
            { code: "61", editable: true, label: { nl: "Regularisaties" } },
            { code: "62", editable: true },
        ],
        manual_grids: {},
    };
    const older = {
        manual_fields: [
            ...current.manual_fields,
            { code: "91", editable: false },
        ],
        manual_grids: { "91": "99.00" },
    };

    it("have lines except the typed-in and balance grids", () => {
        expect(hasLines(current, "03")).toBe(true);
        expect(hasLines(current, "61")).toBe(false);
        expect(hasLines(current, "71")).toBe(false);
        // Grid 91 is abolished: never editable, no lines.
        expect(isAbolishedGrid("91")).toBe(true);
        expect(hasLines(current, "91")).toBe(false);
        expect(isTypedIn(current, "59")).toBe(false);
        // A grid typed in by another pack's form, by its definition.
        expect(
            hasLines({ manual_fields: [{ code: "1d", editable: true }] }, "1d"),
        ).toBe(false);
    });

    it("follow the server's field definition per return", () => {
        expect(editableCodes(current)).toEqual(["61", "62"]);
        expect(editableCodes(older)).toEqual(["61", "62"]);
        expect(manualField(older, "91")?.editable).toBe(false);
        expect(editableCodes({ manual_fields: null })).toEqual([]);
        expect(fieldLabel(manualField(current, "61"), "nl-BE")).toBe(
            "Regularisaties",
        );
        expect(fieldLabel(manualField(current, "61"), "fr")).toBeUndefined();
        expect(fieldLabel(manualField(current, "62"), "nl")).toBeUndefined();
    });

    it("read amounts from grids, manual grids and totals", () => {
        const data = {
            grids: { "03": "1000.00", "54": 210, "61": "5.00" },
            manual_grids: { "61": "12.50" },
            manual_fields: current.manual_fields,
            total_due: "222.50",
            total_refund: null,
        };
        expect(gridAmount(data, "03")).toBe("1000.00");
        expect(gridAmount(data, "54")).toBe("210");
        expect(gridAmount(data, "61")).toBe("12.50");
        expect(gridAmount(data, "71")).toBe("222.50");
        expect(gridAmount(data, "72")).toBe("");
        expect(gridAmount(data, "00")).toBe("");
    });
});

describe("helpers", () => {
    it("send a typed amount as text", () => {
        expect(manualToApi("")).toBe("");
        expect(manualToApi("1.234,5")).toBe("1234.50");
        expect(manualToApi("-12,30")).toBe("-12.30");
        expect(manualToApi("abc")).toBe("abc");
    });

    it("find the quarter before today", () => {
        expect(previousQuarter(new Date(2027, 4, 10))).toEqual([
            "2027-01-01",
            "2027-03-31",
        ]);
        expect(previousQuarter(new Date(2027, 1, 1))).toEqual([
            "2026-10-01",
            "2026-12-31",
        ]);
    });

    it("link a line to its document", () => {
        expect(
            documentLink({ document_kind: "invoice", document_id: "i-1" }),
        ).toBe("/szamla/reszletek/i-1");
        expect(
            documentLink({
                document_kind: "purchase_invoice",
                document_id: "p-1",
            }),
        ).toBe("/bejovo-szamla/reszletek/p-1");
        // Grid 57/59 of an import: the customs declaration.
        expect(
            documentLink({
                document_kind: "import_declaration",
                document_id: "d-1",
            }),
        ).toBe("/vamaru-nyilatkozat/reszletek/d-1");
        expect(documentLink({ document_kind: "bank", document_id: "b" })).toBe(
            null,
        );
        expect(documentLink({ document_kind: "invoice" })).toBe(null);
    });
});
