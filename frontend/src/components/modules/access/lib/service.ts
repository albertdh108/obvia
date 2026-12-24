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
import { apiRequest } from "@/lib/api/request";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/** `GET /api/access`: the user's permissions in the active company. */
export const accessSchema = z.looseObject({
    tenant: z.string().nullable(),
    all: z.boolean(),
    permissions: z.array(z.string()),
    roles: z.array(z.string()),
    instance_admin: z.boolean(),
    can_create_company: z.boolean(),
    /** The second factor (R4c); `needed`: `setup`, `login` or null. */
    two_factor: z
        .looseObject({
            on: z.boolean(),
            passed: z.boolean(),
            needed: z.string().nullable(),
        })
        .optional(),
    /** The modules (apps) not active for the company (ADR 0017). */
    inactive_modules: z.array(z.string()).optional(),
    /** The access modules whose permissions are off with them. */
    hidden_modules: z.array(z.string()).optional(),
});

export type AccessData = z.infer<typeof accessSchema>;

const isAccessResponse = schemaGuard(successResponseSchema(accessSchema));

export function getAccess(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/access", {
        method: "GET",
        token,
        signal,
        guard: isAccessResponse,
    });
}
