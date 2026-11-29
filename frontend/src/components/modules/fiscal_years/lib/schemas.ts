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
import {
    anySuccessResponseSchema,
    paginatedSuccessResponseSchema,
    schemaGuard,
    selectOptionListResponseSchema,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullish();

export const fiscalYearUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    name: z.string(),
    start_date: z.string(),
    end_date: z.string(),
});

export const fiscalYearErrorSchema = z.looseObject({
    id: nullableString,
    name: nullableString,
    start_date: nullableString,
    end_date: nullableString,
});

export const fiscalYearSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    start_date: z.string(),
    end_date: z.string(),
    status: z.string(),
    closed_at: nullableString,
    closed_by: nullableString,
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
});

export const fiscalYearResponseSchema = successResponseSchema(fiscalYearSchema);
export const fiscalYearListResponseSchema = paginatedSuccessResponseSchema(
    z.array(fiscalYearSchema),
);

export const isFiscalYearError = schemaGuard(fiscalYearErrorSchema);
export const isFiscalYearResponse = schemaGuard(fiscalYearResponseSchema);
export const isFiscalYearListResponse = schemaGuard(
    fiscalYearListResponseSchema,
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);
export const isSelectListResponse = schemaGuard(selectOptionListResponseSchema);

export type FiscalYearUserInput = z.infer<typeof fiscalYearUserInputSchema>;
export type FiscalYearError = z.infer<typeof fiscalYearErrorSchema>;
export type FiscalYear = z.infer<typeof fiscalYearSchema>;
