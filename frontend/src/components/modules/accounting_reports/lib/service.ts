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
import { isGeneralLedgerResponse, isTrialBalanceResponse } from "./schemas";

const BASE = "/api/accounting_reports";

export function trial_balance(
    fiscalYearId: string,
    dateTo: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    const params = new URLSearchParams({ fiscal_year_id: fiscalYearId });
    if (dateTo) params.set("date_to", dateTo);
    return apiRequest(`${BASE}/trial_balance?${params.toString()}`, {
        method: "GET",
        token,
        signal,
        guard: isTrialBalanceResponse,
    });
}

export function general_ledger(
    accountId: string,
    fiscalYearId: string,
    token: string | null,
    signal?: AbortSignal,
) {
    const params = new URLSearchParams({
        account_id: accountId,
        fiscal_year_id: fiscalYearId,
    });
    return apiRequest(`${BASE}/general_ledger?${params.toString()}`, {
        method: "GET",
        token,
        signal,
        guard: isGeneralLedgerResponse,
    });
}
