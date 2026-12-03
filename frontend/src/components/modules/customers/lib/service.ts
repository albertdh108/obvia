/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import {
    type CreateCustomerResponse,
    type CustomerErrors,
    type CustomerFullResponse,
    type CustomerResponse,
    type CustomerUserInput,
    type DeleteCustomerResponse,
    type PaginatedCustomerResolvedListResponse,
    type UpdateCustomerResponse,
} from "@/components/modules/customers/lib/interface.ts";
import {
    isCreateCustomerResponse,
    isCustomerErrors,
    isCustomerFullResponse,
    isCustomerResponse,
    isDeleteCustomerResponse,
    isPaginatedCustomerResolvedListResponse,
    isUpdateCustomerResponse,
} from "@/components/modules/customers/lib/guards.ts";
import { apiRequest } from "@/lib/api/request";
import type { ApiResult } from "@/lib/api/types";
import { schemaGuard, selectOptionListResponseSchema } from "@/lib/api/schemas";

const isSelectListResponse = schemaGuard(selectOptionListResponseSchema);

export async function create(
    input: CustomerUserInput,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<CreateCustomerResponse, CustomerErrors>> {
    return apiRequest(`/api/customers/create`, {
        method: "POST",
        token,
        signal,
        guard: isCreateCustomerResponse,
        formErrorGuard: isCustomerErrors,
        body: withTextFields(input),
    });
}

export async function update(
    input: CustomerUserInput,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<UpdateCustomerResponse, CustomerErrors>> {
    return apiRequest(`/api/customers/update`, {
        method: "PUT",
        token,
        signal,
        guard: isUpdateCustomerResponse,
        formErrorGuard: isCustomerErrors,
        body: withTextFields(input),
    });
}

export async function list(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
    role?: "customer" | "supplier",
): Promise<ApiResult<PaginatedCustomerResolvedListResponse>> {
    const params = [
        ...(query === null ? [] : [`q=${query}`]),
        ...(role ? [`role=${role}`] : []),
    ];
    const uri =
        params.length === 0
            ? `/api/customers/list`
            : `/api/customers/list?${params.join("&")}`;
    return apiRequest(uri, {
        method: "GET",
        token,
        signal,
        guard: isPaginatedCustomerResolvedListResponse,
    });
}

export async function get_full(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<CustomerFullResponse>> {
    return apiRequest(`/api/customers/get_full?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isCustomerFullResponse,
    });
}

export async function get(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<CustomerResponse>> {
    return apiRequest(`/api/customers/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isCustomerResponse,
    });
}

export async function deleteItem(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<DeleteCustomerResponse>> {
    return apiRequest(`/api/customers/delete?uuid=${uuid}`, {
        method: "DELETE",
        token,
        signal,
        guard: isDeleteCustomerResponse,
    });
}

export async function print(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Uint8Array<ArrayBuffer> | null>> {
    return apiRequest(`/api/customers/print?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: (data): data is Uint8Array<ArrayBuffer> =>
            data instanceof Uint8Array,
    });
}

/** Active contacts, for selection lists; `role` limits them to customers or suppliers. */
export async function select_list(
    token: string | null,
    signal?: AbortSignal,
    role?: "customer" | "supplier",
) {
    const query = role ? `?role=${role}` : "";
    return apiRequest(`/api/customers/select_list${query}`, {
        method: "GET",
        token,
        signal,
        guard: isSelectListResponse,
    });
}

// The server reads every field as text: the payment term is a number here,
// the flags are booleans and an empty language or expense account is null;
// they are sent as text ("true"/"false", "" = none).
function withTextFields<
    T extends {
        payment_days?: number | null;
        language?: string | null;
        expense_account_id?: string | null;
        is_customer?: boolean;
        is_supplier?: boolean;
    },
>(input: T) {
    return {
        ...input,
        ...(input.is_customer === undefined
            ? {}
            : { is_customer: String(input.is_customer) }),
        ...(input.is_supplier === undefined
            ? {}
            : { is_supplier: String(input.is_supplier) }),
        ...(input.expense_account_id === undefined
            ? {}
            : { expense_account_id: input.expense_account_id ?? "" }),
        ...(input.payment_days === undefined
            ? {}
            : {
                  payment_days:
                      input.payment_days === null
                          ? ""
                          : String(input.payment_days),
              }),
        ...(input.language === undefined
            ? {}
            : { language: input.language ?? "" }),
    };
}
