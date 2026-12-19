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

import { createApiThunk } from "@/lib/api/api_thunk";
import * as api from "./service";

export const companyPack = createApiThunk(
    "countries/companyPack",
    (_args: object, token, signal) => api.companyPack(token, signal),
);
export const countries = createApiThunk(
    "countries/countries",
    (_args: object, token, signal) => api.countries(token, signal),
);
export const legalMentions = createApiThunk(
    "countries/legalMentions",
    (args: { country: string; date: string }, token, signal) =>
        api.legalMentions(args.country, args.date, token, signal),
);
export const onboardingStatus = createApiThunk(
    "countries/onboardingStatus",
    (_args: object, token, signal) => api.onboardingStatus(token, signal),
);
export const onboardingInstall = createApiThunk(
    "countries/onboardingInstall",
    (args: { input: api.OnboardingInput }, token, signal) =>
        api.onboardingInstall(args.input, token, signal),
);
export const onboardingConfirm = createApiThunk(
    "countries/onboardingConfirm",
    (_args: object, token, signal) => api.onboardingConfirm(token, signal),
);
export const smallBusiness = createApiThunk(
    "countries/smallBusiness",
    (_args: object, token, signal) => api.smallBusiness(token, signal),
);
export const saveSmallBusiness = createApiThunk(
    "countries/saveSmallBusiness",
    (
        args: {
            setting: {
                enabled: boolean;
                start_date: string | null;
                end_date?: string | null;
                previous_year_turnover?: string | null;
                before_books_turnover?: string | null;
                limit_crossed?: boolean;
            };
        },
        token,
        signal,
    ) => api.saveSmallBusiness(args.setting, token, signal),
);
