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

const nullableString = z.string().nullish();

/** A currency of ISO 4217 with its state in the company (docs/currency.md). */
export const companyCurrencySchema = z.looseObject({
    code: z.string(),
    name: z.string(),
    decimals: z.number(),
    cash_rounding: nullableString,
    company: z.boolean(),
    active: z.boolean(),
    last_rate: nullableString,
    last_rate_date: nullableString,
});

/** Units of the currency for one unit of the company currency. */
export const rateSchema = z.looseObject({
    id: z.string(),
    currency_code: z.string(),
    rate_date: z.string(),
    rate: z.string(),
    source: z.string(),
    updated_at: z.string(),
});

/** The rate a document would get on a day: the last one on or before it. */
export const rateOnSchema = z.looseObject({
    currency_code: z.string(),
    date: z.string(),
    rate: nullableString,
    rate_date: nullableString,
    decimals: z.number(),
});

export const RATE_SOURCES = ["ecb", "manual"] as const;

export const currencySettingsSchema = z.looseObject({
    rate_source: z.string(),
    auto_fetch: z.boolean(),
    gain_account_id: nullableString,
    loss_account_id: nullableString,
    last_fetch_at: nullableString,
    last_fetch_ok: z.boolean().nullish(),
    last_fetch_message: z.string(),
    last_rate_date: nullableString,
    company_currency: z.string(),
    suggested_gain_account: nullableString,
    suggested_loss_account: nullableString,
    suggested_rate_source: nullableString,
});

export const fetchResultSchema = z.looseObject({
    written: z.number(),
    rate_date: z.string(),
});

export type CompanyCurrency = z.infer<typeof companyCurrencySchema>;
export type Rate = z.infer<typeof rateSchema>;
export type RateOn = z.infer<typeof rateOnSchema>;
export type CurrencySettings = z.infer<typeof currencySettingsSchema>;
export type FetchResult = z.infer<typeof fetchResultSchema>;

const response = <T extends z.ZodType>(data: T) =>
    schemaGuard(successResponseSchema(data));

export const isCurrencies = response(z.array(companyCurrencySchema));
export const isRates = response(z.array(rateSchema));
export const isRate = response(rateSchema);
export const isRateOn = response(rateOnSchema);
export const isSettings = response(currencySettingsSchema);
export const isFetchResult = response(fetchResultSchema);
export const isAny = response(z.unknown());
export const isFieldErrors = schemaGuard(z.record(z.string(), z.string()));
