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
    decode_url_encoded_get_query,
    encode_url_encoded_get_query,
} from "@/lib/get_query";
import { agendaOf, deliveryListQuery } from "./agenda";

const filtered = (filter_by: string, value: string) =>
    encode_url_encoded_get_query({ filtering: { filter_by, value } });

describe("the agenda of deliveries", () => {
    it("shows the open notes by default", () => {
        expect(agendaOf(null)).toBe("open");
        expect(
            decode_url_encoded_get_query(deliveryListQuery(null)).filtering,
        ).toEqual({ filter_by: "agenda", value: "open" });
    });

    it("keeps the chosen day or week", () => {
        expect(agendaOf(filtered("agenda", "today"))).toBe("today");
        expect(agendaOf(filtered("agenda", "week"))).toBe("week");
        expect(agendaOf(filtered("agenda", "all"))).toBe("all");
        expect(
            decode_url_encoded_get_query(
                deliveryListQuery(filtered("agenda", "week")),
            ).filtering,
        ).toEqual({ filter_by: "agenda", value: "week" });
    });

    it("shows every note with another filter", () => {
        expect(agendaOf(filtered("status", "validated"))).toBe("all");
        expect(
            decode_url_encoded_get_query(
                deliveryListQuery(filtered("status", "validated")),
            ).filtering,
        ).toEqual({ filter_by: "status", value: "validated" });
    });
});
