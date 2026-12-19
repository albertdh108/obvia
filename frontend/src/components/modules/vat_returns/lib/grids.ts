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

/**
 * The grids of the Belgian periodic VAT return, in the order and the parts
 * of the official form (part I, the regime, is not a grid).
 */
export const GRID_SECTIONS = [
    {
        key: "outgoing",
        grids: ["00", "01", "02", "03", "44", "45", "46", "47", "48", "49"],
    },
    {
        key: "incoming",
        grids: ["81", "82", "83", "84", "85", "86", "87", "88"],
    },
    { key: "due", grids: ["54", "55", "56", "57", "61", "63"] },
    { key: "deductible", grids: ["59", "62", "64"] },
    { key: "balance", grids: ["71", "72"] },
    { key: "advance", grids: ["91"] },
] as const;

/**
 * Abolished grids: shown read-only only on a return that has an amount in
 * them (grid 91, the December advance): in `grids` for the periods up to
 * September 2021, else only stored in `manual_grids`. Never counted in the
 * balance.
 */
export const ABOLISHED_GRIDS = ["91"] as const;

export function isAbolishedGrid(code: string): boolean {
    return (ABOLISHED_GRIDS as readonly string[]).includes(code);
}

export type GridSection = (typeof GRID_SECTIONS)[number]["key"];
export type GridCode = (typeof GRID_SECTIONS)[number]["grids"][number];

/** Entered by hand while the return is draft; they have no lines. */
export const MANUAL_GRIDS = ["61", "62"] as const;
export type ManualGrid = (typeof MANUAL_GRIDS)[number];

export function isManualGrid(code: string): code is ManualGrid {
    return (MANUAL_GRIDS as readonly string[]).includes(code);
}

/** The balance grids are computed from the others and have no lines. */
export function hasLines(code: GridCode): boolean {
    return (
        !isManualGrid(code) &&
        !isAbolishedGrid(code) &&
        code !== "71" &&
        code !== "72"
    );
}

type GridValue = string | number | null | undefined;
type GridMap = Record<string, GridValue> | null | undefined;

/** A grid amount as text, "" when the return has none. */
export function gridText(map: GridMap, code: string): string {
    const value = map?.[code];
    return value === null || value === undefined ? "" : String(value);
}

/** The amount of a grid: manual grids from `manual_grids`, 71/72 from the totals. */
export function gridAmount(
    data: {
        grids?: GridMap;
        manual_grids?: GridMap;
        total_due?: GridValue;
        total_refund?: GridValue;
    },
    code: GridCode,
): string {
    if (isAbolishedGrid(code)) {
        const computed = gridText(data.grids, code);
        return computed !== "" ? computed : gridText(data.manual_grids, code);
    }
    if (isManualGrid(code)) {
        const manual = gridText(data.manual_grids, code);
        return manual !== "" ? manual : gridText(data.grids, code);
    }
    if (code === "71" && data.total_due != null) return String(data.total_due);
    if (code === "72" && data.total_refund != null)
        return String(data.total_refund);
    return gridText(data.grids, code);
}
