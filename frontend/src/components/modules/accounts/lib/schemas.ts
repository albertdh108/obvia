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

export const accountUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    code: z.string(),
    name: z.string(),
    allows_posting: z.boolean(),
    is_active: z.boolean(),
});

export const accountErrorSchema = z.looseObject({
    id: nullableString,
    code: nullableString,
    name: nullableString,
    allows_posting: nullableString,
    is_active: nullableString,
});

export const accountSchema = z.looseObject({
    id: z.string(),
    code: z.string(),
    name: z.string(),
    allows_posting: z.boolean(),
    is_active: z.boolean(),
    created_by_id: nullableString,
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
});

export const accountResponseSchema = successResponseSchema(accountSchema);
export const accountListResponseSchema = paginatedSuccessResponseSchema(
    z.array(accountSchema),
);
export const loadTemplateResponseSchema = successResponseSchema(
    z.looseObject({ added: z.number() }),
);

export const isAccountError = schemaGuard(accountErrorSchema);
export const isAccountResponse = schemaGuard(accountResponseSchema);
export const isAccountListResponse = schemaGuard(accountListResponseSchema);
export const isLoadTemplateResponse = schemaGuard(loadTemplateResponseSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);
export const isSelectListResponse = schemaGuard(selectOptionListResponseSchema);

export type AccountUserInput = z.infer<typeof accountUserInputSchema>;
export type AccountError = z.infer<typeof accountErrorSchema>;
export type Account = z.infer<typeof accountSchema>;
