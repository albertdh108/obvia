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

import { apiRequest } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import * as s from "./schemas";

type Guard<T> = (data: unknown) => data is T;

const B = "/api/currencies";
const q = (value: string) => encodeURIComponent(value);

function get<T>(
    path: string,
    guard: Guard<T>,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${B}/${path}`, { token, signal, guard });
}

function send<T>(
    method: "POST" | "PUT",
    path: string,
    body: unknown,
    guard: Guard<T>,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${B}/${path}`, {
        method,
        token,
        signal,
        body,
        guard,
        formErrorGuard: s.isFieldErrors,
    });
}

export const list = createApiThunk(
    "currency/list",
    (_a: object, token, signal) => get("list", s.isCurrencies, token, signal),
);
export const activate = createApiThunk(
    "currency/activate",
    (a: { currency_code: string }, token, signal) =>
        send("POST", "activate", a, s.isCurrencies, token, signal),
);
export const deactivate = createApiThunk(
    "currency/deactivate",
    (a: { currency_code: string }, token, signal) =>
        send("POST", "deactivate", a, s.isCurrencies, token, signal),
);
export const rates = createApiThunk(
    "currency/rates",
    (a: { currency_code: string | null; limit?: number }, token, signal) => {
        const params = [
            a.currency_code ? `currency_code=${q(a.currency_code)}` : "",
            a.limit ? `limit=${a.limit}` : "",
        ].filter((part) => part !== "");
        const query = params.length > 0 ? `?${params.join("&")}` : "";
        return get(`rates${query}`, s.isRates, token, signal);
    },
);
export const saveRate = createApiThunk(
    "currency/saveRate",
    (
        a: { currency_code: string; rate_date: string; rate: string },
        token,
        signal,
    ) => send("POST", "rates", a, s.isRate, token, signal),
);
export const deleteRate = createApiThunk(
    "currency/deleteRate",
    (a: { id: string }, token, signal) =>
        send("POST", "rates/delete", a, s.isAny, token, signal),
);
export const rateOn = createApiThunk(
    "currency/rateOn",
    (a: { currency_code: string; date: string }, token, signal) =>
        get(
            `rate?currency_code=${q(a.currency_code)}&date=${q(a.date)}`,
            s.isRateOn,
            token,
            signal,
        ),
);
export const fetchEcb = createApiThunk(
    "currency/fetchEcb",
    (_a: object, token, signal) =>
        send("POST", "fetch", {}, s.isFetchResult, token, signal),
);
export const settings = createApiThunk(
    "currency/settings",
    (_a: object, token, signal) => get("settings", s.isSettings, token, signal),
);
export const saveSettings = createApiThunk(
    "currency/saveSettings",
    (
        a: {
            rate_source: string;
            auto_fetch: boolean;
            gain_account_id: string | null;
            loss_account_id: string | null;
        },
        token,
        signal,
    ) => send("PUT", "settings", a, s.isSettings, token, signal),
);
