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

import React, { useEffect } from "react";
import type { ApiResult } from "@/lib/api/types";
import type { SelectOptionList } from "@/lib/interface";
import { handleApiResult } from "@/lib/api/handleApiResult";

type Loader = () => Promise<
    ApiResult<{ data: SelectOptionList } & Record<string, unknown>>
>;

/** Loads a select list once; `load` must be stable (useCallback). */
export function useSelectOptions(load: Loader): SelectOptionList {
    const [options, setOptions] = React.useState<SelectOptionList>([]);
    useEffect(() => {
        let active = true;
        load()
            .then((result) => {
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setOptions(data ?? []);
                    },
                });
            })
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [load]);
    return options;
}
