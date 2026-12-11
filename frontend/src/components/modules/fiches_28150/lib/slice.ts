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

export const getBeneficiary = createApiThunk(
    "fiches_28150/get_beneficiary",
    (args: { customer_id: string; full?: boolean }, token, signal) =>
        api.getBeneficiary(args.customer_id, args.full ?? false, token, signal),
);
export const checkBeneficiary = createApiThunk(
    "fiches_28150/check_beneficiary",
    (args: { input: api.BeneficiaryInput }, token, signal) =>
        api.checkBeneficiary(args.input, token, signal),
);
export const saveBeneficiary = createApiThunk(
    "fiches_28150/save_beneficiary",
    (args: { input: api.BeneficiaryInput }, token, signal) =>
        api.saveBeneficiary(args.input, token, signal),
);
export const report = createApiThunk(
    "fiches_28150/report",
    (args: { year: string }, token, signal) =>
        api.report(args.year, token, signal),
);
export const downloadJsonl = createApiThunk(
    "fiches_28150/download_jsonl",
    (args: { path: string }, token, signal) =>
        api.downloadJsonl(args.path, token, signal),
);
