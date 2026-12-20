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

import {
    decode_url_encoded_get_query,
    encode_url_encoded_get_query,
} from "@/lib/get_query";

/**
 * The agenda of the warehouse: the open delivery notes planned today (or
 * late), this week (or late), all open ones, or every note.
 */
export const AGENDA = ["today", "week", "open", "all"] as const;
export type Agenda = (typeof AGENDA)[number];

export function isAgenda(value: string): value is Agenda {
    return (AGENDA as readonly string[]).includes(value);
}

/** The agenda chosen in the list query; the open notes by default. */
export function agendaOf(rawQuery: string | null): Agenda {
    const filtering = decode_url_encoded_get_query(rawQuery).filtering;
    if (filtering?.filter_by === "agenda" && filtering.value) {
        return isAgenda(filtering.value) ? filtering.value : "open";
    }
    return filtering?.filter_by ? "all" : "open";
}

/**
 * The query sent: the chosen one, filtered on the open notes by default.
 * "all" is a filter too (every note has it), so that the default does not
 * come back.
 */
export function deliveryListQuery(rawQuery: string | null): string {
    const query = decode_url_encoded_get_query(rawQuery);
    if (query.filtering?.filter_by) return encode_url_encoded_get_query(query);
    return encode_url_encoded_get_query({
        ...query,
        filtering: { filter_by: "agenda", value: "open" },
    });
}

/** Still open on the order line before this note. */
export function openQuantity(line: {
    ordered: string;
    delivered_before: string;
}): number {
    return Math.max(0, Number(line.ordered) - Number(line.delivered_before));
}
