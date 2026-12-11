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

export const getCompany = createApiThunk(
    "annual_accounts/get_company",
    (_args: object, token, signal) => api.getCompany(token, signal),
);
export const saveCompany = createApiThunk(
    "annual_accounts/save_company",
    (args: { input: api.CompanyInput }, token, signal) =>
        api.saveCompany(args.input, token, signal),
);
export const getAccount = createApiThunk(
    "annual_accounts/get",
    (args: { fiscal_year_id: string; model?: string }, token, signal) =>
        api.getAccount(args.fiscal_year_id, args.model, token, signal),
);
export const saveAccount = createApiThunk(
    "annual_accounts/save",
    (args: { input: api.SaveInput }, token, signal) =>
        api.saveAccount(args.input, token, signal),
);
export const uploadPreviousFiling = createApiThunk(
    "annual_accounts/upload_previous_filing",
    (args: { input: api.PreviousFilingInput }, token, signal) =>
        api.uploadPreviousFiling(args.input, token, signal),
);
export const removePreviousFiling = createApiThunk(
    "annual_accounts/remove_previous_filing",
    (args: { fiscal_year_id: string }, token, signal) =>
        api.removePreviousFiling(args.fiscal_year_id, token, signal),
);
export const downloadFile = createApiThunk(
    "annual_accounts/download_file",
    (args: { path: string }, token, signal) =>
        api.downloadFile(args.path, token, signal),
);
