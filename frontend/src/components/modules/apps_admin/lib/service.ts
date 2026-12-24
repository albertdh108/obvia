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
import { createApiThunk } from "@/lib/api/api_thunk";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/** The Apps screen (ADR 0017): `/api/modules`. */

const namesSchema = z.looseObject({
    nl: z.string(),
    en: z.string(),
    fr: z.string(),
    hu: z.string(),
});

export const moduleSchema = z.looseObject({
    id: z.string(),
    name: namesSchema,
    summary: namesSchema,
    category: z.string(),
    depends: z.array(z.string()),
    country: z.string().nullable(),
    default_active: z.boolean(),
    built: z.boolean(),
    active: z.boolean(),
    available: z.boolean(),
    effective: z.boolean(),
    required_by: z.array(z.string()),
});

export type ModuleInfo = z.infer<typeof moduleSchema>;
export type ModuleNames = z.infer<typeof namesSchema>;

const isModules = schemaGuard(successResponseSchema(z.array(moduleSchema)));

type Token = string | null;

export const listModules = createApiThunk(
    "modules/list",
    (_args: object, token: Token, signal) =>
        apiRequest("/api/modules/list", { token, signal, guard: isModules }),
);

export const activateModule = createApiThunk(
    "modules/activate",
    (args: { id: string }, token: Token, signal) =>
        apiRequest("/api/modules/activate", {
            method: "POST",
            token,
            signal,
            body: { id: args.id },
            guard: isModules,
        }),
);

export const deactivateModule = createApiThunk(
    "modules/deactivate",
    (args: { id: string }, token: Token, signal) =>
        apiRequest("/api/modules/deactivate", {
            method: "POST",
            token,
            signal,
            body: { id: args.id },
            guard: isModules,
        }),
);

/** The name in the user's language (Hungarian when it is not one of four). */
export function nameIn(names: ModuleNames, language: string): string {
    const key = language.slice(0, 2);
    return key === "nl" || key === "en" || key === "fr" ? names[key] : names.hu;
}
