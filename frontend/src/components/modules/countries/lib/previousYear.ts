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

import type { SmallBusiness } from "./schemas";

/**
 * The calendar year before `start` when the books in Obvia do not cover
 * all of it: then the owner gives its turnover (Wet OB art. 25a lid 1).
 */
export function previousYearToAsk(
    start: string,
    books: SmallBusiness["books"],
): number | null {
    const year = Number(start.slice(0, 4));
    if (!start || !Number.isFinite(year)) return null;
    const previous = year - 1;
    const from = books?.from;
    return from && from <= `${previous}-01-01` ? null : previous;
}

/**
 * The year of `start` when the books in Obvia start after its 1 January:
 * then the owner gives the turnover of that year before the books.
 */
export function beforeBooksYearToAsk(
    start: string,
    books: SmallBusiness["books"],
): number | null {
    const year = Number(start.slice(0, 4));
    if (!start || !Number.isFinite(year)) return null;
    const from = books?.from;
    return from && from <= `${year}-01-01` ? null : year;
}
