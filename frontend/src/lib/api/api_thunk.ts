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

import { createAsyncThunk } from "@reduxjs/toolkit";
import type { RootState } from "@/store";
import {
    isLogoutInProgress,
    refreshAccessToken,
} from "@/components/modules/auth/lib/slice.ts";
import type { ApiResult } from "@/lib/api/types";
import { notifyApiError } from "@/lib/api/notifyApiErrors";

type Call<A, T, E> = (
    args: A,
    token: string | null,
    signal: AbortSignal,
) => Promise<ApiResult<T, E>>;

/**
 * A thunk that refreshes the access token, calls the API with it and shows
 * an error message unless `silent` is set: the same steps as the existing
 * module slices, written once.
 */
export function createApiThunk<A extends object, T, E = never>(
    type: string,
    call: Call<A, T, E>,
) {
    return createAsyncThunk<
        ApiResult<T, E>,
        A & { silent?: boolean },
        { state: RootState }
    >(type, async (args, { getState, dispatch, signal }) => {
        const silent = args.silent ?? false;
        const refresh = await dispatch(refreshAccessToken({ silent }));
        if (!refreshAccessToken.fulfilled.match(refresh))
            return { kind: "aborted" };
        if (refresh.payload.kind !== "success") return refresh.payload;
        if (!getState().auth.login.token || isLogoutInProgress())
            return { kind: "aborted" };
        const result = await call(args, getState().auth.login.token, signal);
        if (!silent) notifyApiError(result);
        return result;
    });
}
