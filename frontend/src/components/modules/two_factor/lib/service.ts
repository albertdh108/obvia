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

/** Two-factor login (R4c): `/api/users/two_factor/*`. */

export const statusSchema = z.looseObject({
    on: z.boolean(),
    required: z.boolean(),
    passed: z.boolean(),
    recovery_codes_left: z.number(),
});
export const setupSchema = z.looseObject({
    secret: z.string(),
    uri: z.string(),
});
export const codesSchema = z.looseObject({
    recovery_codes: z.array(z.string()),
});
const messageSchema = z.looseObject({ message: z.string() });

export type TwoFactorStatus = z.infer<typeof statusSchema>;
export type TwoFactorSetup = z.infer<typeof setupSchema>;

const guards = {
    status: schemaGuard(successResponseSchema(statusSchema)),
    setup: schemaGuard(successResponseSchema(setupSchema)),
    codes: schemaGuard(successResponseSchema(codesSchema)),
    message: schemaGuard(successResponseSchema(messageSchema)),
};

type Token = string | null;
const BASE = "/api/users/two_factor";

export const getStatus = (token: Token, signal?: AbortSignal) =>
    apiRequest(`${BASE}/status`, { token, signal, guard: guards.status });

// The setup and its confirmation ask the user's password again.
export const startSetup = (
    password: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest(`${BASE}/setup`, {
        method: "POST",
        token,
        signal,
        body: { password },
        guard: guards.setup,
    });

export const confirmSetup = (
    code: string,
    password: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest(`${BASE}/confirm`, {
        method: "POST",
        token,
        signal,
        body: { code, password },
        guard: guards.codes,
    });

export const renewRecoveryCodes = (
    code: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest(`${BASE}/recovery_codes`, {
        method: "POST",
        token,
        signal,
        body: { code },
        guard: guards.codes,
    });

export const disable = (code: string, token: Token, signal?: AbortSignal) =>
    apiRequest(`${BASE}/disable`, {
        method: "POST",
        token,
        signal,
        body: { code },
        guard: guards.message,
    });
