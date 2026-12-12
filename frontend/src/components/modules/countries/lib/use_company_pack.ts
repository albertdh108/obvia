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

import { useEffect, useState } from "react";
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch } from "@/store/hooks";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { companyPack } from "./slice";
import type { CompanyPack } from "./schemas";

/**
 * The pack of the active company, `null` while unknown (no company, still
 * loading or the request failed). Read again when the company changes.
 */
export function useCompanyPack(): CompanyPack | null {
    const dispatch = useAppDispatch();
    const { isLoggedIn, hasActiveDatabase, claims } = useAuth();
    const tenant = claims?.active_tenant ?? null;
    const ready = isLoggedIn && hasActiveDatabase && tenant !== null;
    const [found, setFound] = useState<{
        tenant: string;
        pack: CompanyPack;
    } | null>(null);

    useEffect(() => {
        if (!ready || tenant === null) return;
        let active = true;
        dispatch(companyPack({ silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setFound({ tenant, pack: data });
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch, ready, tenant]);

    return ready && found?.tenant === tenant ? found.pack : null;
}
