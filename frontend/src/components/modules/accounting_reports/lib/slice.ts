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

export const trial_balance = createApiThunk(
    "accounting_reports/trial_balance",
    (args: { fiscal_year_id: string; date_to: string | null }, token, signal) =>
        api.trial_balance(args.fiscal_year_id, args.date_to, token, signal),
);
export const general_ledger = createApiThunk(
    "accounting_reports/general_ledger",
    (args: { account_id: string; fiscal_year_id: string }, token, signal) =>
        api.general_ledger(args.account_id, args.fiscal_year_id, token, signal),
);
