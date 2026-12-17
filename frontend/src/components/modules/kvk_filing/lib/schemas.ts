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

import { z } from "zod";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

const text = z.string().nullish();

const limitsSchema = z.looseObject({
    assets: z.string(),
    turnover: z.string(),
    employees_below: z.number(),
});

const sizeYearSchema = z.looseObject({
    balance_date: z.string(),
    assets: z.string(),
    turnover: text,
    employees: z.number().nullish(),
    micro: z.boolean().nullish(),
    small: z.boolean().nullish(),
    micro_limits: limitsSchema,
    small_limits: limitsSchema,
});

const sourceSchema = z.looseObject({
    law: z.string(),
    url: text,
    note: text,
});

export const kvkFilingSchema = z.looseObject({
    fiscal_year_id: z.string(),
    fiscal_year: z.string(),
    balance_date: z.string(),
    previous_date: text,
    provisional: z.boolean(),
    company: z.string(),
    kvk_number: text,
    model: z.string(),
    law: z.string(),
    source: sourceSchema,
    lines: z.array(
        z.looseObject({
            id: z.string(),
            kind: z.string(),
            level: z.number(),
            label: z.string(),
            official: z.string(),
            current: text,
            previous: text,
        }),
    ),
    balanced: z.boolean(),
    difference: z.string(),
    previous_balanced: z.boolean().nullish(),
    unmapped: z.array(
        z.looseObject({
            code: z.string(),
            name: z.string(),
            amount: z.string(),
        }),
    ),
    size: z.looseObject({
        class: text,
        reason: z.string(),
        confirm: z.boolean(),
        years: z.array(sizeYearSchema),
        sources: z.array(sourceSchema),
    }),
});

export const isKvkFilingResponse = schemaGuard(
    successResponseSchema(kvkFilingSchema),
);

export type KvkFiling = z.infer<typeof kvkFilingSchema>;
export type SizeYear = z.infer<typeof sizeYearSchema>;
